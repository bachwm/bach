use bach_config::wm::chord;
use bach_config::{Keyboard, LOCK_KEY};

use super::hands::Hand;
use super::lock::MayLock;
use super::locking::{Locker, locking};
use super::managers::{Heard, LATE, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, RENDER_START, of};
use super::wire::error;
use super::wm_keys::{
    A, BOARD, DOWN, Desk, ENABLE, LOGO, OTHER_BOARD, PRESSED, RELEASED, REPEAT, REPEATED, SHIFT,
    SUPER, UP, desk_of, keys,
};

const WORK_WHILE_LOCKED: u32 = 7;
const REST_WHILE_LOCKED: u32 = 8;
const MUTE: u32 = 113;
const STOP_OR_EJECT: u32 = 166;
const SYM_MUTE: u32 = 0x1008_ff12;
const SYM_STOP: u32 = 0x1008_ff15;
const SYM_A: u32 = 0x61;
const SYM_PRINT: u32 = 0xff61;
const PRINT: u32 = 99;
const WITH_SHIFT: u32 = 1;

struct Room {
    desk: Desk,
    manage: usize,
    render: usize,
}

impl std::ops::Deref for Room {
    type Target = Desk;

    fn deref(&self) -> &Desk {
        &self.desk
    }
}

impl std::ops::DerefMut for Room {
    fn deref_mut(&mut self) -> &mut Desk {
        &mut self.desk
    }
}

impl Room {
    fn hears(&mut self) -> Heard {
        let heard = self.desk.wm_heard();
        self.notes(&heard);
        heard
    }

    fn notes(&mut self, heard: &Heard) {
        self.manage += self.desk.wm.says(heard, MANAGE_START);
        self.render += self.desk.wm.says(heard, RENDER_START);
    }

    fn rests(&mut self) -> Heard {
        let mut all = self.hears();
        loop {
            let opcode = if self.manage > 0 {
                self.manage -= 1;
                MANAGE_FINISH
            } else if self.render > 0 {
                self.render -= 1;
                RENDER_FINISH
            } else {
                return all;
            };
            let heard = self.desk.wm.finish(&mut self.desk.server, opcode);
            self.notes(&heard);
            all.extend(heard);
        }
    }
}

fn working(sym: u32, mods: u32) -> (Room, u32) {
    let mut server = locking();
    server.keyboard(Some(&Keyboard {
        repeat_delay_ms: Some(300),
        repeat_rate: Some(20),
        ..Keyboard::default()
    }));
    let mut desk = desk_of(server);
    let binding = desk.binds(sym, mods);
    for request in [WORK_WHILE_LOCKED, REPEAT, ENABLE] {
        desk.wm.wire.send(binding, request, &[]);
    }
    desk.rounds_end();
    desk.app_keys();
    let mut room = Room {
        desk,
        manage: 0,
        render: 0,
    };
    room.rests();
    (room, binding)
}

fn locks(desk: &mut Room) -> Locker {
    let mut locker = Locker::new(&mut desk.server, "wm-locked");
    desk.server.lock_shown();
    locker.shows(&mut desk.server);
    assert!(desk.server.locked());
    desk.rests();
    locker
}

fn lock_keys(desk: &mut Room, hand: &mut Hand) -> Vec<(u32, u32)> {
    let heard = hand.heard(&mut desk.server);
    keys(hand, &heard)
}

fn told(desk: &mut Room, binding: u32) -> (usize, usize, usize) {
    let heard = desk.hears();
    counted(&heard, binding)
}

fn counted(heard: &Heard, binding: u32) -> (usize, usize, usize) {
    let count = |opcode| of(heard, binding, opcode).len();
    (count(PRESSED), count(RELEASED), count(REPEATED))
}

#[test]
fn a_volume_key_works_at_the_lock_and_the_lock_program_hears_only_the_others() {
    let (mut desk, binding) = working(SYM_MUTE, 0);
    let mut locker = locks(&mut desk);
    desk.key(BOARD, MUTE, true);
    assert_eq!(told(&mut desk, binding), (1, 0, 0));
    desk.key(BOARD, MUTE, false);
    desk.rests();
    assert_eq!(lock_keys(&mut desk, &mut locker.hand), []);
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    assert_eq!(told(&mut desk, binding), (0, 0, 0));
    assert_eq!(lock_keys(&mut desk, &mut locker.hand), [(A, DOWN), (A, UP)]);
    assert_eq!(desk.app_keys(), []);
}

#[test]
fn a_window_manager_that_stands_still_after_a_volume_key_holds_nothing_back_from_the_lock() {
    let (mut desk, binding) = working(SYM_MUTE, 0);
    let mut locker = locks(&mut desk);
    desk.key(BOARD, MUTE, true);
    let heard = desk.hears();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    let typed = [
        (SHIFT, true),
        (A, true),
        (A, false),
        (SHIFT, false),
        (MUTE, false),
        (A, true),
        (A, false),
    ];
    for (code, down) in typed {
        desk.key(BOARD, code, down);
    }
    let whole = [
        (SHIFT, DOWN),
        (A, DOWN),
        (A, UP),
        (SHIFT, UP),
        (A, DOWN),
        (A, UP),
    ];
    assert_eq!(lock_keys(&mut desk, &mut locker.hand), whole);
    locker.unlocks(&mut desk.server);
    assert!(!desk.server.locked());

    let mut locker = Locker::new(&mut desk.server, "wm-locked-again");
    desk.server.lock_shown();
    locker.shows(&mut desk.server);
    desk.server.wm.clock += 2_000;
    desk.server.wm_tick();
    let Desk { server, wm, .. } = &mut desk.desk;
    let (code, said) = error(&wm.wire.read(server)).unwrap();
    assert_eq!(code, LATE, "{said}");
    assert!(!desk.server.wm.in_control());
    for down in [true, false] {
        desk.key(BOARD, MUTE, down);
        desk.key(BOARD, A, down);
    }
    assert_eq!(
        lock_keys(&mut desk, &mut locker.hand),
        [(MUTE, DOWN), (A, DOWN), (MUTE, UP), (A, UP)],
        "with no window manager every key is the lock program's"
    );
}

#[test]
fn no_other_key_works_at_the_lock_however_often_the_window_manager_asks() {
    for (sym, mods, code) in [
        (SYM_A, 0, A),
        (SYM_A, LOGO, A),
        (SYM_PRINT, 0, PRINT),
        (0xff0d, 0, 28),
    ] {
        let (mut desk, binding) = working(sym, mods);
        let mut locker = locks(&mut desk);
        for down in [true, false] {
            if mods == LOGO && down {
                desk.key(BOARD, SUPER, true);
            }
            desk.key(BOARD, code, down);
        }
        assert_eq!(told(&mut desk, binding), (0, 0, 0), "{sym:#x}");
        let heard = lock_keys(&mut desk, &mut locker.hand);
        assert!(heard.ends_with(&[(code, DOWN), (code, UP)]), "{heard:?}");
    }
}

#[test]
fn a_volume_key_whose_binding_rests_again_or_never_asked_is_the_lock_program_s() {
    let (mut desk, binding) = working(SYM_MUTE, 0);
    desk.wm.wire.send(binding, REST_WHILE_LOCKED, &[]);
    desk.key(BOARD, MUTE, true);
    desk.key(BOARD, MUTE, false);
    desk.rests();
    let mut locker = locks(&mut desk);
    desk.key(BOARD, MUTE, true);
    desk.key(BOARD, MUTE, false);
    let heard = lock_keys(&mut desk, &mut locker.hand);
    assert_eq!(told(&mut desk, binding), (0, 0, 0));
    assert_eq!(heard, [(MUTE, DOWN), (MUTE, UP)]);
}

#[test]
fn at_the_lock_a_key_counts_as_what_it_types_with_the_modifiers_that_are_held() {
    let (mut desk, binding) = working(SYM_STOP, WITH_SHIFT);
    let press = |desk: &mut Room| {
        for (code, down) in [
            (SHIFT, true),
            (STOP_OR_EJECT, true),
            (STOP_OR_EJECT, false),
            (SHIFT, false),
        ] {
            desk.key(BOARD, code, down);
        }
    };
    press(&mut desk);
    assert_eq!(told(&mut desk, binding).0, 1);
    desk.rests();
    let mut locker = locks(&mut desk);
    press(&mut desk);
    assert_eq!(told(&mut desk, binding), (0, 0, 0));
    let heard = lock_keys(&mut desk, &mut locker.hand);
    assert!(heard.contains(&(STOP_OR_EJECT, DOWN)), "{heard:?}");
}

#[test]
fn on_dark_screens_a_volume_key_works_and_every_other_key_goes_to_nobody() {
    let (mut desk, binding) = working(SYM_MUTE, 0);
    let mut locker = Locker::new(&mut desk.server, "wm-locked-dark");
    desk.rests();
    for code in [MUTE, A] {
        desk.key(BOARD, code, true);
    }
    assert_eq!(told(&mut desk, binding), (1, 0, 0));
    desk.server.lock_shown();
    locker.shows(&mut desk.server);
    for code in [MUTE, A] {
        desk.key(BOARD, code, false);
    }
    let heard = desk.hears();
    let later = desk.rests();
    let released = [heard, later]
        .iter()
        .map(|heard| of(heard, binding, RELEASED).len())
        .sum::<usize>();
    assert_eq!(released, 1);
    assert_eq!(lock_keys(&mut desk, &mut locker.hand), []);
    desk.rests();
    desk.key(BOARD, MUTE, true);
    assert_eq!(told(&mut desk, binding), (1, 0, 0), "it is not still held");
    desk.key(BOARD, A, true);
    assert_eq!(lock_keys(&mut desk, &mut locker.hand), [(A, DOWN)]);
}

#[test]
fn a_volume_key_held_over_the_lock_or_the_opening_is_released_to_its_binding_and_stops_repeating() {
    let (mut desk, binding) = working(SYM_MUTE, 0);
    let repeats = |desk: &mut Room| {
        desk.server.wm.clock += 300;
        desk.server.wm_tick();
        let told = told(desk, binding).2;
        desk.rests();
        told
    };
    desk.key(BOARD, MUTE, true);
    desk.rests();
    assert_eq!(repeats(&mut desk), 1);
    let mut locker = locks(&mut desk);
    assert_eq!(repeats(&mut desk), 0);
    desk.key(BOARD, MUTE, false);
    assert_eq!(told(&mut desk, binding), (0, 1, 0));
    desk.rests();
    desk.key(BOARD, MUTE, true);
    desk.rests();
    assert_eq!(repeats(&mut desk), 1, "it repeats at the lock");
    locker.unlocks(&mut desk.server);
    assert!(!desk.server.locked());
    desk.rests();
    assert_eq!(repeats(&mut desk), 0);
    desk.key(BOARD, MUTE, false);
    assert_eq!(told(&mut desk, binding), (0, 1, 0));
    assert_eq!(lock_keys(&mut desk, &mut locker.hand), []);
    let heard = desk.app_keys();
    assert!(heard.iter().all(|(code, _)| *code != MUTE), "{heard:?}");
}

#[test]
fn the_lock_key_comes_before_a_binding_that_works_while_locked() {
    let (mut desk, binding) = working(SYM_MUTE, 0);
    desk.server.may_lock(MayLock::Only(None));
    let mute = chord("XF86AudioMute").unwrap();
    assert_ne!(mute, LOCK_KEY);
    desk.server.lock_key_is(Some(mute));
    for _ in 0..2 {
        desk.key(BOARD, MUTE, true);
        desk.key(BOARD, MUTE, false);
        assert!(desk.server.locked());
        assert_eq!(told(&mut desk, binding), (0, 0, 0));
        desk.rests();
    }
}

#[test]
fn a_volume_key_held_on_two_keyboards_is_released_once_by_whichever_lets_go_last() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum At {
        TheDesktop,
        TheLock,
        DarkScreens,
    }
    for at in [At::TheDesktop, At::TheLock, At::DarkScreens] {
        for unplugged in [false, true] {
            let (mut desk, binding) = working(SYM_MUTE, 0);
            let mut locker = (at == At::DarkScreens).then(|| {
                let locker = Locker::new(&mut desk.server, "wm-locked-two-boards");
                desk.rests();
                locker
            });
            if at == At::TheLock {
                locker = Some(locks(&mut desk));
            }
            let what = format!("{at:?}, unplugged: {unplugged}");
            desk.key(BOARD, MUTE, true);
            assert_eq!(told(&mut desk, binding), (1, 0, 0), "{what}");
            desk.key(OTHER_BOARD, MUTE, true);
            assert_eq!(counted(&desk.rests(), binding), (0, 0, 0), "{what}");
            if unplugged {
                desk.server.device_gone(BOARD);
            } else {
                desk.key(BOARD, MUTE, false);
            }
            assert_eq!(counted(&desk.rests(), binding), (0, 0, 0), "{what}");
            desk.key(OTHER_BOARD, MUTE, false);
            assert_eq!(told(&mut desk, binding), (0, 1, 0), "{what}");
            assert_eq!(counted(&desk.rests(), binding), (0, 0, 0), "{what}");
            desk.server.wm.clock += 300;
            desk.server.wm_tick();
            assert_eq!(told(&mut desk, binding), (0, 0, 0), "{what}");
            desk.key(BOARD, MUTE, true);
            assert_eq!(told(&mut desk, binding), (1, 0, 0), "{what}");
            desk.rests();
            desk.key(BOARD, MUTE, false);
            assert_eq!(told(&mut desk, binding), (0, 1, 0), "{what}");
            if let Some(mut locker) = locker {
                assert_eq!(lock_keys(&mut desk, &mut locker.hand), [], "{what}");
            }
            assert_eq!(desk.app_keys(), [], "{what}");
        }
    }
}
