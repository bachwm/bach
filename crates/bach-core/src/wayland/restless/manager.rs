use std::collections::VecDeque;

use crate::wayland::Server;
use crate::wayland::hands::{Heard, LEFT};
use crate::wayland::managers::{
    CLEAR_FOCUS, FOCUS, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, RENDER_START,
    SEAT, WINDOW, Wm,
};
use crate::wayland::wire::{word, words};
use crate::wayland::wm_keys::{ENABLE, GET_KEY_BINDING, LOGO, RELEASED};

const EAT_NEXT_KEY: u32 = 4;
const CANCEL_EAT_NEXT_KEY: u32 = 5;
const GET_POINTER_BINDING: u32 = 6;
const OP_START_POINTER: u32 = 7;
const OP_END: u32 = 8;
const WORK_WHILE_LOCKED: u32 = 7;
pub(super) const DRAGS: u32 = 4;
const OF_THE_POINTER: [u32; 6] = [1, 3, 4, 6, 8, 9];
const OF_A_DRAG: [u32; 2] = [4, 9];
const MUTES: (u32, u32, u32) = (GET_KEY_BINDING, 0x1008_ff12, 0);
const BOUND: [(u32, u32, u32); 5] = [
    (GET_KEY_BINDING, 0x61, 0),
    (GET_KEY_BINDING, 0xff0d, 0),
    (GET_KEY_BINDING, 0x71, LOGO),
    (GET_POINTER_BINDING, LEFT, 0),
    MUTES,
];
const ERROR: (u32, u32) = (1, 0);

pub(super) struct Manager {
    wm: Wm,
    seat: u32,
    windows: Vec<u32>,
    bound: Vec<u32>,
    muting: u32,
    rounds: VecDeque<u32>,
    pub(super) keys: usize,
    pub(super) mutes: usize,
    pub(super) pointer: Vec<(u32, Vec<u8>)>,
}

impl Manager {
    pub(super) fn new(server: &mut Server) -> Manager {
        let (wm, heard) = Wm::binds(server);
        wm.wire.socket.set_nonblocking(true).unwrap();
        let mut manager = Manager {
            seat: wm.made(&heard, SEAT)[0],
            wm,
            windows: Vec::new(),
            bound: Vec::new(),
            muting: 0,
            rounds: VecDeque::new(),
            keys: 0,
            mutes: 0,
            pointer: Vec::new(),
        };
        manager.takes_in(&heard);
        for bound in BOUND {
            let (request, what, modifiers) = bound;
            let wire = &mut manager.wm.wire;
            let binding = wire.id();
            wire.send(manager.seat, request, &words(&[binding, what, modifiers]));
            wire.send(binding, ENABLE, &[]);
            if request == GET_KEY_BINDING {
                wire.send(binding, WORK_WHILE_LOCKED, &[]);
            }
            match bound {
                MUTES => manager.muting = binding,
                _ => manager.bound.push(binding),
            }
        }
        manager.goes_back_to_work(server);
        manager
    }

    fn takes_in(&mut self, heard: &Heard) {
        for (from, opcode, body) in heard {
            let (from, opcode) = (*from, *opcode);
            assert!((from, opcode) != ERROR, "the window manager is let go");
            if from == self.wm.manager {
                match opcode {
                    MANAGE_START => self.rounds.push_back(MANAGE_FINISH),
                    RENDER_START => self.rounds.push_back(RENDER_FINISH),
                    WINDOW => self.windows.push(word(body, 0)),
                    _ => {}
                }
            } else if from == self.muting {
                self.mutes += usize::from(opcode != RELEASED);
            } else if self.bound.contains(&from) {
                self.keys += usize::from(opcode != RELEASED);
            } else if from == self.seat && OF_THE_POINTER.contains(&opcode) {
                self.pointer.push((opcode, body.clone()));
            }
        }
    }

    pub(super) fn hears(&mut self, server: &mut Server) {
        let heard = self.wm.heard(server);
        self.takes_in(&heard);
    }

    pub(super) fn answers(&mut self, server: &mut Server, wish: u32) {
        let wishes: &[(u32, &[u32])] = match wish {
            1 => &[(FOCUS, &[*self.windows.last().unwrap()])],
            2 => &[(CLEAR_FOCUS, &[])],
            3 => &[(EAT_NEXT_KEY, &[])],
            DRAGS => &[(OP_START_POINTER, &[])],
            5 => &[(OP_END, &[])],
            _ => &[],
        };
        self.asks(server, wishes);
    }

    pub(super) fn goes_back_to_work(&mut self, server: &mut Server) {
        let first = self.windows[0];
        let wishes: [(u32, &[u32]); 3] =
            [(FOCUS, &[first]), (CANCEL_EAT_NEXT_KEY, &[]), (OP_END, &[])];
        self.asks(server, &wishes);
        self.forgets();
    }

    fn asks(&mut self, server: &mut Server, wishes: &[(u32, &[u32])]) {
        self.hears(server);
        if !wishes.is_empty() && !self.rounds.contains(&MANAGE_FINISH) {
            self.wm.wire.send(self.wm.manager, MANAGE_DIRTY, &[]);
            self.hears(server);
        }
        let mut wishes = Some(wishes);
        while let Some(finish) = self.rounds.pop_front() {
            let now = wishes.take_if(|_| finish == MANAGE_FINISH);
            for (request, about) in now.into_iter().flatten() {
                self.wm.wire.send(self.seat, *request, &words(about));
            }
            let heard = self.wm.finish(server, finish);
            self.takes_in(&heard);
        }
    }

    pub(super) fn hears_the_end_of_a_drag(&mut self) {
        self.pointer
            .retain(|(opcode, _)| !OF_A_DRAG.contains(opcode));
    }

    pub(super) fn forgets(&mut self) {
        self.keys = 0;
        self.pointer.clear();
    }
}
