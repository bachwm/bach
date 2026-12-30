use std::collections::{BTreeMap, BTreeSet};
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use bach_config::{Lock, LockContract, Locking, OWN_LOCK};
use bach_model::{DeviceId, PlaceId, Point, Run, Size, Spot, WindowId};
use smithay::backend::input::{Axis, InputTime};
use smithay::input::pointer::AxisFrame;

use self::budget::Budget;
use self::manager::Manager;
use self::shield::{DOWN, Shield};

use super::drawn::Picture;
use super::guards::{End, guarded, own};
use super::hands::{BUTTON, ENTER, FOCUSED, Hand, Heard, KEY, LEFT, MOTION, MOUSE, RIGHT};
use super::life::Given;
use super::lifecycle::Dice;
use super::lock::LockedBy;
use super::lockers::{Bench, Hired, block, keyed};
use super::locking::lit;
use super::outputs::Lit;
use super::paneled::{LAUNCHER, Shelf};
use super::penned::{Pens, Says, TABLET, hovers, lifts, tablet_comes, touches};
use super::toplevels::{ACTIVATED, Win, heard_by};
use super::wire::{hears_all, word};
use super::*;
use crate::control::LockState;
use crate::starter::{Ending as Exit, GUARD, HandedAs, Heard as Told};

mod acts;
mod budget;
mod checks;
mod manager;
mod shield;

type Act = fn(&mut Restless);

const RUNS: u32 = 3;
const STEPS: u32 = 500;
const SHOWN: usize = 80;
const A: u32 = 30;
const B: u32 = 48;
const RETURN: u32 = 28;
const MUTE: u32 = 113;
const SCROLLED: u32 = 4;
const MODIFIERS: u32 = 4;
const CLOSE: u32 = 1;
const UP: u32 = 0;
const KEYBOARDS: [DeviceId; 3] = [DeviceId(11), DeviceId(12), DeviceId(13)];
const CTRL: [u32; 2] = [29, 97];
const ALT: [u32; 2] = [56, 100];
const SHIFT: [u32; 2] = [42, 54];
const SUPER: u32 = 125;
const CAPS: u32 = 58;
const KEYS: [u32; 34] = [
    29, 97, 56, 100, 42, 54, 125, 126, 28, 38, 19, 1, 14, 15, 57, 58, 69, 99, 59, 60, 66, 88, 113,
    114, 115, 119, 163, 164, 165, 224, 225, 2, 16, 44,
];
const LOCKS: u32 = 38;
const RESTARTS: u32 = 19;
const LAST_OF_A_CHORD: [u32; 4] = [RETURN, LOCKS, RESTARTS, 60];
const OF_THE_WINDOWS: [&[u32]; 4] = [
    &[SUPER, 15],
    &[SUPER, 42, 16],
    &[SUPER, 42, 106],
    &[29, 56, 42, RESTARTS],
];
const PORTS: [&str; 3] = ["eDP-1", "DP-1", "HDMI-A-1"];
const SIZES: [(u32, u32); 4] = [(1280, 720), (1024, 768), (800, 600), (1920, 1080)];
const PASSES: [u32; 7] = [0, 1, 40, 400, 3_000, 20_000, 70_000];
const AT_ONCE: u64 = 5_000;
const SILENT_FOR: u64 = 15_000;
const KEYS_UP_WITHIN: u64 = 2_000;
const LEAVES_WITHIN: u64 = 2_000;
const ENDED_WITHIN: Duration = Duration::from_millis(3_000);
const NO_WORDS: [&str; 8] = [
    "",
    "yes",
    "yes password",
    "yes password 1",
    "yes password 1 0 ",
    "yes  password 1 0",
    "yes finger 1 0",
    "open",
];
const HERE: [(u32, Act); 32] = [
    (4, Restless::types),
    (1, Restless::mutes),
    (2, Restless::grips),
    (1, Restless::lets_go),
    (1, Restless::a_keyboard_goes),
    (2, Restless::points),
    (2, Restless::uses_the_pen),
    (3, Restless::plugs),
    (1, Restless::a_screen_takes_the_place_of_another),
    (1, Restless::all_go_dark),
    (2, Restless::time_passes),
    (2, Restless::the_program_draws),
    (1, Restless::a_face_is_taken_back),
    (1, Restless::is_shown),
    (1, Restless::the_program_goes),
    (1, Restless::the_guard_goes),
    (1, Restless::is_taken),
    (1, Restless::an_app_moves),
    (1, Restless::a_launcher_opens),
    (2, Restless::a_stranger_tries),
    (1, Restless::one_that_left_asks),
    (1, Restless::settings_change),
    (2, Restless::a_yes_does_not_count),
    (1, Restless::a_guarded_program_opens_by_itself),
    (2, Restless::a_password_is_wrong),
    (1, Restless::goes_away),
    (2, Restless::sleeps),
    (2, Restless::opens_and_locks_again),
    (2, Restless::a_yes_is_void),
    (2, Restless::uses_the_windows_keys),
    (1, Restless::is_told_from_elsewhere),
    (1, Restless::nothing_starts),
];
const AWAY: [(u32, Act); 19] = [
    (1, Restless::time_passes),
    (1, Restless::the_program_draws),
    (1, Restless::a_face_is_taken_back),
    (1, Restless::plugs),
    (1, Restless::all_go_dark),
    (1, Restless::the_program_goes),
    (1, Restless::the_guard_goes),
    (1, Restless::is_taken),
    (1, Restless::an_app_moves),
    (1, Restless::a_stranger_tries),
    (1, Restless::one_that_left_asks),
    (1, Restless::settings_change),
    (1, Restless::a_yes_does_not_count),
    (1, Restless::a_guarded_program_opens_by_itself),
    (1, Restless::a_password_is_wrong),
    (1, Restless::sleeps),
    (1, Restless::is_told_from_elsewhere),
    (3, Restless::is_opened_while_away),
    (3, Restless::comes_back),
];

struct Watch {
    end: End,
    index: usize,
    numbers: Option<(u64, u64)>,
    note: Option<String>,
    program: Option<(u64, End)>,
}

impl Watch {
    fn listens(&mut self) {
        while let Some((said, handles)) = self.end.hears() {
            let words: Vec<&str> = said.split(' ').collect();
            match (&words[..], &mut self.numbers) {
                ([""], _) => break,
                (["lock", lock, sleep, note @ ..], numbers) => {
                    *numbers = Some((lock.parse().unwrap(), sleep.parse().unwrap()));
                    self.note = Some(note.join(" ")).filter(|note| !note.is_empty());
                }
                (["sleeps", sleep], Some(numbers)) => numbers.1 = sleep.parse().unwrap(),
                (["program", number], _) => {
                    let [line]: [OwnedFd; 1] = handles.try_into().unwrap();
                    self.program = Some((number.parse().unwrap(), End(line)));
                }
                _ => panic!("the guard hears {said}"),
            }
        }
    }

    fn says_yes(&self, (lock, sleep): (u64, u64)) {
        let _ = self
            .end
            .tries_to_say(format!("yes password {lock} {sleep}"));
    }
}

enum By {
    Bach(usize),
    Hand(Hired),
    Guarded {
        index: usize,
        number: u64,
        talk: End,
        to_guard: End,
    },
    Itself,
}

struct Program {
    number: u32,
    shield: Shield,
    by: By,
}

struct Worker {
    hired: Hired,
    hangs: bool,
    since: Option<Instant>,
}

struct Restless {
    bench: Bench,
    dice: Dice,
    ms: u64,
    well_at: u64,
    greeted: usize,
    windows: Vec<Win>,
    pens: Pens,
    manager: Option<Manager>,
    shelf: Option<Shelf>,
    screens: Vec<Lit>,
    away: bool,
    asleep: bool,
    settings: Option<Lock>,
    has_no_line: bool,
    kept: Option<Lock>,
    program: Option<Program>,
    comings: u32,
    left: Vec<Shield>,
    strangers: Vec<Shield>,
    guard: Option<Watch>,
    old_guards: Vec<Watch>,
    talks: Vec<(usize, End)>,
    hired: Vec<Worker>,
    note: Option<String>,
    wrong: u32,
    held: BTreeSet<(DeviceId, u32)>,
    waits_by_hand: bool,
    excused: bool,
    budget: Option<Budget>,
    waits: Option<(Option<Run>, usize)>,
    buttons: BTreeSet<u32>,
    is_german: bool,
    client: Option<ClientId>,
    did: Vec<String>,
    counts: BTreeMap<String, u32>,
}

fn stands(screens: &mut [Lit]) {
    let mut across = 0;
    for screen in screens {
        screen.at = Point { x: across, y: 0 };
        across += i32::try_from(screen.size.width).unwrap();
    }
}

fn a_screen(place: u32, size: (u32, u32)) -> Lit {
    Lit {
        place: u64::from(place) + 1,
        port: PORTS[place as usize].to_string(),
        called: format!("Screen {place}"),
        width: size.0.try_into().unwrap(),
        height: size.1.try_into().unwrap(),
        size: Size {
            width: size.0,
            height: size.1,
        },
        ..lit()
    }
}

fn spot(screen: &Lit) -> Spot {
    Spot {
        place: PlaceId(screen.place),
        at: screen.at,
        size: screen.size,
    }
}

fn quiet(hand: &Hand) {
    let wire = &hand.app.easel.desk.wire;
    wire.socket.set_nonblocking(true).unwrap();
}

fn hears_of_the_hands(hand: &Hand, heard: &Heard) -> bool {
    let of_the_keyboard = |opcode| !hand.keyboard_heard(heard, opcode).is_empty();
    let of_the_pointer = |opcode| !hand.pointer_heard(heard, opcode).is_empty();
    [FOCUSED, KEY, MODIFIERS].into_iter().any(of_the_keyboard)
        || [ENTER, MOTION, BUTTON, SCROLLED]
            .into_iter()
            .any(of_the_pointer)
}

impl Restless {
    fn new(seed: u64) -> Restless {
        let settings = Some(block("my-lock", None));
        let mut bench = Bench::new(settings.clone());
        let pens = Pens::of(&mut bench.server, &mut bench.app);
        let mut restless = Restless {
            bench,
            dice: Dice(seed),
            ms: 0,
            well_at: 0,
            greeted: 0,
            windows: Vec::new(),
            pens,
            manager: None,
            shelf: None,
            screens: vec![a_screen(0, SIZES[0])],
            away: false,
            asleep: false,
            kept: settings.clone(),
            settings,
            has_no_line: false,
            program: None,
            comings: 0,
            left: Vec::new(),
            strangers: Vec::new(),
            guard: None,
            old_guards: Vec::new(),
            talks: Vec::new(),
            hired: Vec::new(),
            note: None,
            wrong: 0,
            held: BTreeSet::new(),
            waits_by_hand: false,
            excused: false,
            budget: None,
            waits: None,
            buttons: BTreeSet::new(),
            is_german: false,
            client: None,
            did: Vec::new(),
            counts: BTreeMap::new(),
        };
        quiet(&restless.bench.app);
        restless.arranges();
        restless.opens_a_window();
        assert!(restless.bench.app_hears_keys());
        let said = restless.the_pen_touches();
        assert!(!said.is_empty(), "the app does not hear the pen");
        if restless.chance(2) {
            restless.does("a window manager is in control".to_string());
            let manager = Manager::new(&mut restless.bench.server);
            restless.manager = Some(manager);
        }
        restless.the_open_session_hears();
        restless.bench.asks(0).unwrap();
        restless.bench.app.heard(&mut restless.bench.server);
        restless
    }

    fn spots(&self) -> Vec<Spot> {
        self.screens.iter().map(spot).collect()
    }

    fn arranges(&mut self) {
        stands(&mut self.screens);
        let spots = self.spots();
        let server = &mut self.bench.server;
        server.screens_and_outputs(Some(&spots), Some(&self.screens));
    }

    fn opens_a_window(&mut self) {
        let Bench { app, server, .. } = &mut self.bench;
        let win = app.app.shows(server, 200, 100);
        self.windows.push(win);
    }

    fn counts(&mut self, what: &str) {
        *self.counts.entry(what.to_string()).or_default() += 1;
    }

    fn does(&mut self, what: String) {
        let letters = what.chars().filter(|letter| !letter.is_ascii_digit());
        let kind: String = letters.collect();
        let kind = kind.split(['(', ':']).next().unwrap_or_default().trim();
        self.counts(kind);
        self.notes();
        self.did.push(format!("{} ms: {what}", self.ms));
    }

    fn notes(&mut self) {
        let said = self.bench.has_said();
        self.did
            .extend(said.iter().map(|line| format!("    Bach: {line}")));
    }

    fn chance(&mut self, of: u32) -> bool {
        self.dice.below(of) == 0
    }

    fn follows(&mut self) {
        self.bench.follow(self.ms);
        self.has_no_flaw();
        self.a_start_may_be_called_off();
        self.one_of_each_runs();
    }

    fn goes_on(&mut self) {
        self.one_of_each_runs();
        loop {
            for worker in &self.hired {
                let may_end = !worker.hangs && !worker.hired.heard().is_empty();
                if may_end && self.dice.below(2) == 0 {
                    worker.hired.ends();
                }
            }
            self.follows();
            self.listens();
            if self.greeted == self.bench.started() {
                break;
            }
            self.greets();
        }
        let wish = self.dice.below(12);
        if let Some(manager) = &mut self.manager {
            manager.answers(&mut self.bench.server, wish);
        }
        if !self.waits_by_hand {
            return;
        }
        match self.bench.life.lock_given() {
            Given::NotYet => {}
            Given::Over(stream) => {
                self.does("a lock program run by hand comes".to_string());
                self.waits_by_hand = false;
                let hired = Hired::default();
                let hangs = self.chance(4);
                self.hired.push(Worker {
                    hired: hired.clone(),
                    hangs,
                    since: None,
                });
                self.bench.life.lock_went_to(Box::new(hired.clone()));
                self.comes(stream.into(), By::Hand(hired));
            }
            Given::Failed(_) | Given::Nothing => self.waits_by_hand = false,
        }
    }

    fn greets(&mut self) {
        let index = self.greeted;
        self.greeted += 1;
        let (program, handed) = {
            let started = &mut self.bench.fake.0.borrow_mut().started[index];
            (started.program.clone(), started.handed.take())
        };
        let (handed_as, stream) = handed.unwrap();
        let is_plain = handed_as == HandedAs::Variable("WAYLAND_SOCKET".to_string());
        self.is_named(&program, is_plain);
        self.does(format!("{program} comes as {index}"));
        if self.chance(24) {
            self.does(format!("{index} cannot start"));
            let id = u64::try_from(index).unwrap() + 1;
            let why = "no such file".to_string();
            self.bench.told(Told::Failed { id, why }, self.ms);
            return;
        }
        let is_told_first = self.chance(2);
        if is_told_first {
            self.runs(index);
        }
        if is_plain {
            self.comes(stream, By::Bach(index));
        } else if program == GUARD {
            let end = End(stream.into());
            let _ = end.tries_to_say("here");
            let before = self.guard.replace(Watch {
                end,
                index,
                numbers: None,
                note: None,
                program: None,
            });
            self.a_guard_is_over(before);
        } else {
            let talk = End(stream.into());
            let _ = talk.tries_to_say("guarded 1");
            self.talks.push((index, talk));
        }
        if !is_told_first {
            self.runs(index);
        }
    }

    fn is_named(&self, program: &str, is_plain: bool) {
        if program == OWN_LOCK || program == GUARD {
            assert!(!is_plain, "{program} is given the lock without a guard");
            return;
        }
        let block = match self.bench.server.locked() {
            true => self.kept.as_ref(),
            false => self.settings.as_ref(),
        };
        let block = block.unwrap();
        let named = block.program.as_ref().unwrap();
        assert_eq!(program, named.program, "nobody named this program");
        assert_eq!(is_plain, block.contract == LockContract::Plain, "{program}");
        assert!(!(is_plain && self.asleep), "it starts during the sleep");
    }

    fn runs(&mut self, index: usize) {
        let id = u64::try_from(index).unwrap() + 1;
        self.bench.told(Told::Started { id, pid: 4_000 }, self.ms);
    }

    fn a_guard_is_over(&mut self, guard: Option<Watch>) {
        self.old_guards.extend(guard);
        if self.old_guards.len() > 3 {
            self.old_guards.remove(0);
        }
    }

    fn the_guard_listens(&mut self) {
        let Some(guard) = &mut self.guard else {
            return;
        };
        let knew = guard.numbers.is_some();
        guard.listens();
        if !knew && guard.numbers.is_some() {
            assert_eq!(guard.note, self.note, "wrong passwords are forgotten");
        }
    }

    fn listens(&mut self) {
        self.the_guard_listens();
        for (index, talk) in std::mem::take(&mut self.talks) {
            let Some((text, handles)) = talk.hears() else {
                self.talks.push((index, talk));
                continue;
            };
            match (text.as_str(), <[OwnedFd; 2]>::try_from(handles)) {
                ("", _) => self.does(format!("{index} is let go")),
                ("prepare", _) => {
                    self.does(format!("{index} is asked to prepare"));
                    let _ = talk.tries_to_say("ready");
                    self.talks.push((index, talk));
                }
                (text, Ok([wayland, to_guard])) => {
                    self.does(format!("{index} hears {text}"));
                    let number = text.strip_prefix("lock ").unwrap();
                    let by = By::Guarded {
                        index,
                        number: number.parse().unwrap(),
                        talk,
                        to_guard: End(to_guard),
                    };
                    self.comes(UnixStream::from(wayland), by);
                }
                (text, Err(_)) => panic!("{index} hears {text}"),
            }
        }
    }

    fn all_say_that_they_are_well(&mut self) {
        if let Some(guard) = &self.guard {
            let _ = guard.end.tries_to_say("well");
        }
        if let Some(By::Guarded { talk, .. }) = self.program.as_ref().map(|program| &program.by) {
            let _ = talk.tries_to_say("well");
        }
        self.well_at = self.ms;
    }

    fn comes(&mut self, stream: UnixStream, by: By) {
        let Some(shield) = Shield::over(&mut self.bench.server, stream) else {
            self.does("and is cut off at once".to_string());
            return;
        };
        self.comings += 1;
        let number = self.comings;
        let before = self.program.replace(Program { number, shield, by });
        if let Some(program) = before {
            self.leaves(program);
        }
        self.follows();
    }

    fn comes_by_itself(&mut self) {
        self.does("a lock program that no settings name locks by itself".to_string());
        let server = &mut self.bench.server;
        let hand = Hand::new(server, "restless-itself");
        let shield = Shield::of(server, hand);
        self.comings += 1;
        let number = self.comings;
        let by = By::Itself;
        let before = self.program.replace(Program { number, shield, by });
        if let Some(program) = before {
            self.leaves(program);
        }
        self.follows();
        assert_eq!(self.bench.server.locked_by(), Some(LockedBy::Program));
        assert_eq!(self.bench.still_run(), Vec::<usize>::new());
    }

    fn leaves(&mut self, program: Program) {
        let Program { mut shield, by, .. } = program;
        shield.hears(&mut self.bench.server);
        shield.has_lost_the_lock();
        let (they, most) = match by {
            By::Itself => (&mut self.strangers, 4),
            _ => (&mut self.left, 3),
        };
        they.push(shield);
        if they.len() > most {
            they.remove(0);
        }
    }

    fn is_by_itself(&self) -> bool {
        let program = self.program.as_ref();
        program.is_some_and(|program| matches!(program.by, By::Itself))
    }

    fn the_open_session_hears(&mut self) {
        let is_seen = !self.screens.is_empty();
        let Bench { app, server, .. } = &mut self.bench;
        if let Some(manager) = &mut self.manager {
            manager.goes_back_to_work(server);
        }
        app.heard(server);
        for down in [true, false] {
            server.key(B, down);
        }
        let heard = app.heard(server);
        let heard = app.keyboard_heard(&heard, KEY).len();
        assert_eq!(heard, 2 * usize::from(is_seen), "the app and a key");
        let Some(manager) = &mut self.manager else {
            return;
        };
        for down in [true, false] {
            server.key(A, down);
        }
        manager.hears(server);
        assert_eq!(manager.keys, 1, "the window manager and its key");
        let heard = app.heard(server);
        assert_eq!(app.keyboard_heard(&heard, KEY), Vec::<Vec<u8>>::new());
        manager.answers(server, 0);
        manager.forgets();
    }

    fn the_lock_hears(&mut self) {
        if let Some(program) = &mut self.program {
            program.shield.hears(&mut self.bench.server);
        }
    }

    fn forgets_what_was_struck(&mut self) {
        self.the_lock_hears();
        if let Some(program) = &mut self.program {
            program.shield.struck.clear();
        }
    }

    fn is_replaced(&mut self, number: u32) -> bool {
        self.the_lock_hears();
        self.program.as_ref().is_none_or(|program| {
            program.number != number || program.shield.over || self.is_to_end(&program.by)
        })
    }

    fn passes(&mut self, ms: u64, are_silent: bool) {
        self.one_of_each_runs();
        let until = self.ms + ms;
        loop {
            self.ms = until.min(self.ms + AT_ONCE);
            if !are_silent {
                self.all_say_that_they_are_well();
            }
            self.excused |= self.ms - self.well_at >= SILENT_FOR && self.is_guarded();
            self.follows();
            self.bench.tick(self.ms);
            self.one_of_each_runs();
            self.a_start_may_be_called_off();
            if self.ms == until {
                break;
            }
        }
    }

    fn is_guarded(&self) -> bool {
        let program = self.program.as_ref();
        program.is_some_and(|program| matches!(program.by, By::Guarded { .. }))
    }

    fn has_ended(&mut self, index: usize) {
        let id = u64::try_from(index).unwrap() + 1;
        let how = Exit::Signal(11);
        self.bench.told(Told::Ended { id, how }, self.ms);
    }

    fn draws(&mut self, faces: usize, drawn: usize) {
        let server = &mut self.bench.server;
        let Some(program) = &mut self.program else {
            return;
        };
        let shield = &mut program.shield;
        shield.hears(server);
        if !shield.over {
            shield.asks_for_faces(faces);
            shield.hears(server);
            shield.draws(drawn);
            shield.hears(server);
        }
        self.does(format!("the lock program drew {drawn} of {faces}"));
    }

    fn can_say_yes(&mut self) -> bool {
        if self.holder().is_none() {
            return false;
        }
        if !self.is_guarded() {
            return true;
        }
        self.the_guard_listens();
        let running = self.bench.still_run();
        let guard = self.guard.as_ref();
        guard.is_some_and(|guard| guard.numbers.is_some() && running.contains(&guard.index))
    }

    fn says_yes(&mut self) {
        let program = self.program.as_mut().unwrap();
        if let By::Guarded { .. } = program.by {
            let guard = self.guard.as_ref().unwrap();
            guard.says_yes(guard.numbers.unwrap());
        } else {
            program.shield.asks_to_open(&mut self.bench.server);
        }
    }

    fn sets(&mut self, lock: Option<Lock>) {
        self.bench.settings(lock.clone(), self.ms);
        self.settings = lock;
        self.has_no_line = false;
    }

    fn begins_anew(&mut self) {
        self.kept.clone_from(&self.settings);
        self.excused = true;
        self.budget = None;
        self.client = None;
    }

    fn has_no_flaw(&self) {
        assert_eq!(self.bench.life.lock_flaw(), None);
    }

    fn a_block(&mut self) -> Lock {
        match self.dice.below(6) {
            0 => block("my-lock", None),
            1 => block("another-lock", Some(2)),
            2 | 3 => guarded(None),
            4 => guarded(Some(1)),
            _ => own(None),
        }
    }

    fn is_to_end(&self, by: &By) -> bool {
        match by {
            By::Hand(hired) => !hired.heard().is_empty(),
            By::Bach(index) | By::Guarded { index, .. } => !self.bench.still_run().contains(index),
            By::Itself => false,
        }
    }

    fn holder(&mut self) -> Option<u32> {
        self.the_lock_hears();
        let program = self.program.as_ref()?;
        (program.shield.holds() && !self.is_to_end(&program.by)).then_some(program.number)
    }

    fn state(&self) -> Option<LockState> {
        let now = self.bench.later(self.ms);
        self.bench.life.lock_status(now)?;
        Some(self.bench.state(self.ms))
    }

    fn drawn(&self) -> Vec<u32> {
        let program = self.program.as_ref();
        let screens = self.screens.iter();
        program.map_or_else(Vec::new, |program| {
            screens
                .filter_map(|screen| program.shield.drawn_on(&screen.port))
                .collect()
        })
    }

    fn the_lock_must_hear(&mut self) -> bool {
        self.holder().is_some() && !self.away && !self.drawn().is_empty()
    }

    fn settles(&mut self) {
        if self.screens.is_empty() {
            self.plugs();
        }
        for _ in 0..200 {
            self.goes_on();
            self.is_shown();
            self.goes_on();
            self.draws(3, 3);
            if self.holder().is_some() {
                self.counts("SETTLES");
                return;
            }
            if self.bench.server.locked_by() == Some(LockedBy::Left) {
                if self.chance(2) {
                    self.comes_by_itself();
                } else {
                    self.takes();
                }
                continue;
            }
            if self.state() == Some(LockState::GaveUp) {
                if !self.takes() {
                    let lock = self.a_block();
                    self.sets(Some(lock));
                }
                continue;
            }
            let due = self.bench.life.due().unwrap();
            let due = due.saturating_duration_since(self.bench.later(self.ms));
            let ms = u64::try_from(due.as_millis()).unwrap() + 1;
            self.passes(ms.min(AT_ONCE), false);
        }
        panic!("no lock program comes back");
    }

    fn one_of(&mut self, acts: &[(u32, Act)]) -> Act {
        let mut at = self.dice.below(acts.iter().map(|(often, _)| often).sum());
        for (often, act) in acts {
            if at < *often {
                return *act;
            }
            at -= often;
        }
        panic!("the dice show more than there is");
    }

    fn steps(&mut self) {
        let before = self.holder();
        let act = match self.away {
            true => self.one_of(&AWAY),
            false => self.one_of(&HERE),
        };
        act(self);
        let is_followed = self.dice.below(4) > 0;
        if is_followed {
            self.goes_on();
        }
        if before.is_some() && !self.excused {
            assert_eq!(self.holder(), before, "a good program loses the lock");
        }
        self.excused &= !is_followed;
        self.holds_true();
        if !self.away && self.holder().is_none() && self.chance(2) {
            self.settles();
            self.holds_true();
        }
    }

    fn opens_at_the_end(&mut self) {
        self.lets_go();
        if self.away {
            self.comes_back();
        }
        self.shelf = None;
        self.screens = vec![a_screen(1, SIZES[1])];
        self.arranges();
        self.settles();
        self.goes_on();
        self.draws(3, 3);
        self.holds_true();
        assert!(self.the_lock_must_hear(), "the lock hears no keys");
        assert!(self.can_say_yes(), "nobody can open");
        self.opens();
        self.the_open_session_hears();
    }

    fn says_what_it_did(&mut self) -> String {
        self.notes();
        let from = self.did.len().saturating_sub(SHOWN);
        self.did.split_off(from).join("\n")
    }
}

fn runs(seed: u64, steps: u32) -> BTreeMap<String, u32> {
    let Ok(mut restless) = std::panic::catch_unwind(|| Restless::new(seed)) else {
        panic!("seed {seed:#x}, before the first step");
    };
    for step in 0..=steps {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if step < steps {
                restless.steps();
            } else {
                restless.opens_at_the_end();
            }
        }));
        if done.is_err() {
            let did = restless.says_what_it_did();
            panic!("seed {seed:#x}, step {step}:\n{did}");
        }
    }
    restless.counts
}

fn many_run(seeds: &mut Dice, runs_most: u32, until: Instant) -> (u32, BTreeMap<String, u32>) {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut ran = 0;
    while ran < runs_most && Instant::now() < until {
        let seed = u64::from(seeds.roll()) << 32 | u64::from(seeds.roll()) | 1;
        for (what, times) in runs(seed, STEPS) {
            *counts.entry(what).or_default() += times;
        }
        ran += 1;
    }
    (ran, counts)
}

fn a_few_run(first: u64) {
    let until = Instant::now() + Duration::from_secs(3_600);
    let (ran, counts) = many_run(&mut Dice(first), RUNS, until);
    assert_eq!(ran, RUNS);
    let kinds = [
        "HEARS plain",
        "HEARS guarded",
        "HEARS itself",
        "HEARS any key",
        "HEARS the mouse",
        "SETTLES",
        "NO LINE and a lock",
        "NO LINE and no lock",
    ];
    for kind in kinds {
        assert!(counts.contains_key(kind), "{kind}: {counts:?}");
    }
}

#[test]
fn nothing_that_happens_at_the_locked_session_opens_it_or_takes_the_keys_from_the_lock() {
    a_few_run(0x5eed_1e55_0bac_0001);
}

#[test]
fn nothing_opens_the_locked_session_in_the_second_order_of_things_either() {
    a_few_run(0x5eed_1e55_0bac_1001);
}

#[test]
fn nothing_opens_the_locked_session_in_the_third_order_of_things_either() {
    a_few_run(0x5eed_1e55_0bac_2001);
}

#[test]
fn nothing_opens_the_locked_session_in_the_fourth_order_of_things_either() {
    a_few_run(0x5eed_1e55_0bac_3001);
}

#[test]
fn a_key_of_bach_that_is_still_down_does_not_hide_the_same_key_of_another_keyboard() {
    let mut restless = Restless::new(0x5eed_1e55_0bac_5001);
    let [first, second, third] = KEYBOARDS;
    restless.settles();
    for (device, code) in [(third, 29), (third, 42), (first, 56), (first, LOCKS)] {
        restless.presses(device, code, true);
    }
    restless.this_keyboard_goes(third);
    restless.forgets_what_was_struck();
    restless.strikes(second, LOCKS);
    let shield = &restless.program.as_ref().unwrap().shield;
    assert_eq!(shield.struck, [(LOCKS, DOWN)]);
    restless.strikes(second, LOCKS);
    let shield = &restless.program.as_ref().unwrap().shield;
    assert_eq!(shield.struck, [(LOCKS, UP)]);
    restless.holds_true();
}

#[test]
fn a_guarded_program_that_heard_only_the_mouse_stays_after_a_sleep() {
    for hears_a_key in [false, true] {
        let mut restless = Restless::new(0x5eed_1e55_0bac_6001);
        restless.sets(Some(guarded(None)));
        assert!(restless.takes());
        restless.settles();
        assert!(restless.is_guarded());
        restless.goes_on();
        let holder = restless.holder().unwrap();
        restless.the_lock_hears_the_mouse();
        assert!(restless.counts.contains_key("HEARS the mouse"));
        if hears_a_key {
            restless.the_lock_hears_a_key();
        }
        restless.goes_on();
        let now = restless.bench.later(restless.ms);
        let Bench { life, server, .. } = &mut restless.bench;
        life.goes_to_sleep(server, now);
        life.woke(server, now);
        assert_eq!(restless.is_replaced(holder), hears_a_key);
    }
}

#[test]
fn a_key_that_the_program_before_heard_does_not_end_the_next_one_after_a_sleep() {
    let mut restless = Restless::new(0x5eed_1e55_0bac_9001);
    restless.sets(Some(guarded(None)));
    assert!(restless.takes());
    restless.settles();
    restless.goes_on();
    let before = restless.holder().unwrap();
    restless.the_lock_hears_a_key();
    drop(restless.guard.take());
    restless.settles();
    restless.goes_on();
    let next = restless.holder().unwrap();
    assert_ne!(next, before);
    let now = restless.bench.later(restless.ms);
    let Bench { life, server, .. } = &mut restless.bench;
    life.goes_to_sleep(server, now);
    life.woke(server, now);
    assert!(!restless.is_replaced(next));
}

#[test]
fn a_program_that_comes_with_the_wake_up_is_the_one_that_the_sleep_promised() {
    let mut came = 0;
    for run in 0..24 {
        let mut restless = Restless::new(0x5eed_1e55_0bac_8000 + run);
        restless.sets(Some(guarded(None)));
        assert!(restless.takes());
        restless.settles();
        restless.goes_on();
        restless.the_lock_hears_a_key();
        restless.no_restart_is_lost();
        let before = restless.programs_started();
        restless.sleeps();
        let promised = restless.budget.as_ref().map(Budget::promised_at);
        assert_eq!(promised, Some(before));
        came += usize::from(restless.programs_started() > before);
    }
    assert!(came > 0, "none comes with the wake-up");
}

#[test]
fn a_program_run_by_hand_that_stays_after_the_opening_counts_until_bach_waits_no_longer() {
    let mut restless = Restless::new(0x5eed_1e55_0bac_7001);
    restless.settles();
    restless.bench.by_hand(restless.ms).unwrap();
    let hired = Hired::default();
    restless.hired.push(Worker {
        hired: hired.clone(),
        hangs: true,
        since: None,
    });
    let mut stays = restless.bench.holds_as(hired, restless.ms);
    let opened = restless.ms;
    stays.asks_to_open();
    restless.bench.follow(opened);
    assert!(!restless.bench.server.locked());
    for (after, runs) in [(0, 1), (2_000, 1), (3_500, 1), (4_999, 1), (5_000, 0)] {
        restless.ms = opened + after;
        restless.bench.tick(restless.ms);
        assert_eq!(restless.hired_that_run(), runs, "{after}");
    }
}

#[test]
#[ignore = "runs for as many seconds as BACH_RESTLESS says"]
fn a_long_time_of_everything_that_happens_at_the_locked_session() {
    let said = |name: &str| std::env::var(name).ok();
    let seed = |name: &str| {
        said(name).map(|said| u64::from_str_radix(said.trim_start_matches("0x"), 16).unwrap())
    };
    if let Some(again) = seed("BACH_RESTLESS_AGAIN") {
        runs(again, STEPS);
        return;
    }
    let seconds = said("BACH_RESTLESS").map_or(60, |said| said.parse().unwrap());
    let until = Instant::now() + Duration::from_secs(seconds);
    let first = seed("BACH_RESTLESS_SEED").unwrap_or(0x5eed_1e55_0bac_4001);
    println!("the first seed is {first:#x}");
    let (ran, counts) = many_run(&mut Dice(first), u32::MAX, until);
    println!("{ran} runs of {STEPS} steps");
    for (what, times) in counts {
        println!("{times:>8}  {what}");
    }
}
