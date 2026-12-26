use std::collections::{BTreeMap, BTreeSet};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::wayland::hands::{BUTTON, ENTER, FOCUSED, Hand, Heard, KEY, LEAVE};
use crate::wayland::locking::{FINISHED, LOCKED};
use crate::wayland::toplevels::{App, events, name};
use crate::wayland::wire::{Wire, bind, desk_over, globals, hears_all, word, words};
use crate::wayland::*;

const UNFOCUSED: u32 = 2;
const SCROLLED: u32 = 4;
const NAMED: u32 = 4;
const COMES: u32 = 0;
const GOES: u32 = 1;
const DISPLAY: u32 = 1;
const ERROR: u32 = 0;
pub(super) const DOWN: u32 = 1;

struct Face {
    face: u32,
    surface: u32,
    size: Option<(u32, u32)>,
    unanswered: Option<u32>,
    drawn: Option<(u32, u32)>,
}

struct Put {
    output: u32,
    port: String,
    gone: bool,
    face: Option<Face>,
}

pub(super) struct Shield {
    hand: Hand,
    registry: u32,
    manager: u32,
    lock: u32,
    puts: BTreeMap<u32, Put>,
    breaks_a_rule: bool,
    pub(super) asked_to_open: bool,
    pub(super) locked: bool,
    pub(super) over: bool,
    pub(super) focus: Option<u32>,
    pub(super) pointed: Option<u32>,
    pub(super) struck: Vec<(u32, u32)>,
    pub(super) down: BTreeSet<u32>,
    pub(super) clicked: Vec<(u32, u32)>,
    pub(super) scrolled: usize,
    pub(super) was_typed_to: bool,
}

pub(super) fn is_cut(socket: &UnixStream) -> bool {
    let mut ready = [PollFd::new(socket, PollFlags::empty())];
    poll(&mut ready, Some(&Timespec::default())).unwrap();
    ready[0].revents().contains(PollFlags::HUP)
}

impl Shield {
    pub(super) fn over(server: &mut Server, stream: UnixStream) -> Option<Shield> {
        hears_all(server);
        if is_cut(&stream) {
            return None;
        }
        let desk = desk_over(server, Wire::over(stream));
        let hand = Hand::of(server, App::on(desk, &name("restless-lock")));
        Some(Shield::of(server, hand))
    }

    pub(super) fn of(server: &mut Server, mut hand: Hand) -> Shield {
        let wire = &mut hand.app.easel.desk.wire;
        wire.socket.set_nonblocking(true).unwrap();
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let heard = wire.read(server);
        let door = globals(&heard, registry)
            .into_iter()
            .find(|(_, interface)| interface == "ext_session_lock_manager_v1");
        let (door, interface) = door.unwrap();
        let manager = wire.id();
        wire.send(registry, 0, &bind(door, &interface, 1, manager));
        let mut shield = Shield {
            hand,
            registry,
            manager,
            lock: 0,
            puts: BTreeMap::new(),
            breaks_a_rule: false,
            asked_to_open: false,
            locked: false,
            over: false,
            focus: None,
            pointed: None,
            struck: Vec::new(),
            down: BTreeSet::new(),
            clicked: Vec::new(),
            scrolled: 0,
            was_typed_to: false,
        };
        shield.takes_in(&events(&heard));
        shield.asks_for_the_lock(server);
        shield
    }

    pub(super) fn asks_for_the_lock(&mut self, server: &mut Server) {
        if self.is_let_go() {
            return;
        }
        self.lays_all_down();
        let wire = &mut self.hand.app.easel.desk.wire;
        self.lock = wire.id();
        wire.send(self.manager, 1, &words(&[self.lock]));
        self.locked = false;
        self.over = false;
        self.hears(server);
    }

    pub(super) fn lays_all_down(&mut self) {
        self.lays_down(|_| true);
    }

    fn lays_down(&mut self, is_meant: impl Fn(&Put) -> bool) {
        if self.is_let_go() {
            return;
        }
        for put in self.puts.values_mut().filter(|put| is_meant(put)) {
            let Some(face) = put.face.take() else {
                continue;
            };
            self.hand.app.easel.destroy(face.face);
            self.hand.app.easel.destroy(face.surface);
            for heard in [&mut self.focus, &mut self.pointed] {
                heard.take_if(|surface| *surface == face.surface);
            }
        }
    }

    pub(super) fn is_let_go(&self) -> bool {
        is_cut(&self.hand.app.easel.desk.wire.socket)
    }

    fn meets(&mut self, door: u32) {
        if self.is_let_go() {
            return;
        }
        let wire = &mut self.hand.app.easel.desk.wire;
        let output = wire.id();
        wire.send(self.registry, 0, &bind(door, "wl_output", 4, output));
        let put = Put {
            output,
            port: String::new(),
            gone: false,
            face: None,
        };
        self.puts.insert(door, put);
    }

    fn takes_in(&mut self, heard: &Heard) {
        for (from, opcode, body) in heard {
            let (from, opcode) = (*from, *opcode);
            let is_blamed = (from, opcode) == (DISPLAY, ERROR);
            assert!(!is_blamed || self.breaks_a_rule, "it broke no rule");
            if from == self.registry {
                let door = word(body, 0);
                if opcode == COMES && body[8..].starts_with(b"wl_output\0") {
                    self.meets(door);
                } else if let Some(put) = self.puts.get_mut(&door).filter(|_| opcode == GOES) {
                    put.gone = true;
                }
            } else if from == self.lock {
                self.locked |= opcode == LOCKED;
                self.over |= opcode == FINISHED;
            } else if from == self.hand.keyboard {
                self.keyboard_says(opcode, body);
            } else if from == self.hand.pointer {
                match opcode {
                    ENTER => self.pointed = Some(word(body, 4)),
                    LEAVE => self.pointed = None,
                    BUTTON => self.clicked.push((word(body, 8), word(body, 12))),
                    SCROLLED => self.scrolled += 1,
                    _ => {}
                }
            }
            for put in self.puts.values_mut() {
                put.takes_in(from, opcode, body);
            }
        }
    }

    fn keyboard_says(&mut self, opcode: u32, body: &[u8]) {
        match opcode {
            FOCUSED => {
                self.focus = Some(word(body, 4));
                let held = word(body, 8) as usize / 4;
                self.down = (0..held).map(|at| word(body, 12 + 4 * at)).collect();
            }
            UNFOCUSED => {
                self.focus = None;
                self.down.clear();
            }
            KEY => {
                let (code, way) = (word(body, 8), word(body, 12));
                self.struck.push((code, way));
                if way == DOWN {
                    assert!(self.down.insert(code), "key {code} goes down twice");
                } else {
                    assert!(self.down.remove(&code), "key {code} was never down");
                }
                self.was_typed_to |= way == DOWN;
            }
            _ => {}
        }
    }

    pub(super) fn hears(&mut self, server: &mut Server) {
        let heard = self.hand.heard(server);
        self.takes_in(&heard);
        self.over |= self.is_let_go();
    }

    pub(super) fn asks_for_faces(&mut self, most: usize) {
        if self.is_let_go() {
            return;
        }
        self.lays_down(|put| put.gone);
        self.puts.retain(|_, put| !put.gone);
        let bare = self.puts.values_mut().filter(|put| put.face.is_none());
        for put in bare.take(most) {
            let surface = self.hand.app.easel.surface();
            let wire = &mut self.hand.app.easel.desk.wire;
            let face = wire.id();
            wire.send(self.lock, 1, &words(&[face, surface, put.output]));
            put.face = Some(Face {
                face,
                surface,
                size: None,
                unanswered: None,
                drawn: None,
            });
        }
    }

    pub(super) fn takes_a_face_back(&mut self, which: usize, goes_on: bool) -> bool {
        if self.is_let_go() || self.over {
            return false;
        }
        let mut faces = self.puts.values_mut().filter(|put| put.face.is_some());
        let Some(face) = faces.nth(which).and_then(|put| put.face.take()) else {
            return false;
        };
        self.hand.app.easel.destroy(face.face);
        if goes_on {
            let (width, height) = face.size.unwrap_or((640, 480));
            let picture = self.hand.app.picture(width, height);
            self.hand.app.easel.gives(face.surface, picture);
            self.hand.app.easel.destroy(picture);
        }
        true
    }

    pub(super) fn draws(&mut self, most: usize) {
        if self.is_let_go() {
            return;
        }
        let faces = self.puts.values_mut().filter_map(|put| put.face.as_mut());
        for face in faces.take(most) {
            let Some((width, height)) = face.size else {
                continue;
            };
            if let Some(serial) = face.unanswered.take() {
                let wire = &mut self.hand.app.easel.desk.wire;
                wire.send(face.face, 1, &words(&[serial]));
            }
            let picture = self.hand.app.picture(width, height);
            self.hand.app.easel.gives(face.surface, picture);
            self.hand.app.easel.destroy(picture);
            face.drawn = Some((width, height));
        }
    }

    pub(super) fn asks_to_open(&mut self, server: &mut Server) {
        self.hears(server);
        if !self.is_let_go() {
            let wire = &mut self.hand.app.easel.desk.wire;
            wire.send(self.lock, 2, &[]);
            self.breaks_a_rule |= !self.holds();
            self.hears(server);
        }
        self.asked_to_open = true;
        self.over = true;
    }

    pub(super) fn holds(&self) -> bool {
        self.locked && !self.over
    }

    pub(super) fn drawn_on(&self, port: &str) -> Option<u32> {
        self.picture_on(port).map(|(surface, _)| surface)
    }

    pub(super) fn picture_on(&self, port: &str) -> Option<(u32, (u32, u32))> {
        let puts = self.puts.values().filter(|put| !put.gone);
        let faces = puts
            .filter(|put| put.port == port)
            .filter_map(|put| put.face.as_ref());
        let mut drawn = faces.filter_map(|face| Some((face.surface, face.drawn?)));
        drawn.next()
    }

    pub(super) fn has_lost_the_lock(&mut self) {
        self.focus = None;
        self.pointed = None;
        self.struck.clear();
        self.clicked.clear();
        self.scrolled = 0;
    }

    pub(super) fn hears_nothing(&self) -> bool {
        self.focus.is_none()
            && self.pointed.is_none()
            && self.struck.is_empty()
            && self.clicked.is_empty()
            && self.scrolled == 0
    }
}

impl Put {
    fn takes_in(&mut self, from: u32, opcode: u32, body: &[u8]) {
        if from == self.output && opcode == NAMED {
            let length = word(body, 0) as usize;
            self.port = String::from_utf8(body[4..3 + length].to_vec()).unwrap();
        }
        let face = self.face.as_mut().filter(|face| face.face == from);
        if let Some(face) = face.filter(|_| opcode == 0) {
            face.unanswered = Some(word(body, 0));
            face.size = Some((word(body, 4), word(body, 8)));
        }
    }
}
