mod common;
mod greeting;
mod locking;

use bach_model::{Config, MonitorId};
use bach_test::{Rig, sample};
use common::{BROKEN_SCREENS_GET, MONITORS, Step, apply, config, connector, step};
use proptest::collection::vec;
use proptest::prelude::*;

fn desk() -> impl Strategy<Value = (u32, Vec<u8>)> {
    (1u32..=3).prop_flat_map(|crtcs| (Just(crtcs), vec(1u8..(1u8 << crtcs), 1..=4)))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1_000, ..ProptestConfig::default() })]

    #[test]
    fn random_hardware_sequences_keep_every_invariant(
        config in prop_oneof![Just(Config::default()), config()],
        (crtcs, ports) in desk(),
        start in vec((0..4u32, 0..MONITORS), 0..=4),
        calm_start in any::<bool>(),
        card_changes in prop::bool::weighted(0.2),
        steps in vec(step(), 1..200),
    ) {
        let mut fake = sample::fake(crtcs, &ports);
        for (c, m) in start {
            let c = connector(&fake, c);
            fake.plug(c, MonitorId(1 + m));
        }
        let mut rig = Rig::new(fake, config);
        if calm_start {
            let started = rig.settle();
            prop_assert!(rig.problems().is_empty(), "while starting: {:?}", rig.problems());
            prop_assert!(started.is_ok(), "while starting: {started:?}");
            let best = rig.lit_as_many_as_possible();
            prop_assert!(best.is_ok(), "after starting: {best:?}");
        }

        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::ReplaceCard) && !card_changes {
                continue;
            }
            apply(&mut rig, step);
            prop_assert!(rig.problems().is_empty(), "step {i} {step:?}: {:?}", rig.problems());
        }
        let healthy = rig.settle_around_broken_screens(BROKEN_SCREENS_GET);
        prop_assert!(rig.problems().is_empty(), "around broken screens: {:?}", rig.problems());
        prop_assert!(healthy.is_ok(), "around broken screens: {healthy:?}");

        let settled = rig.settle();
        prop_assert!(rig.problems().is_empty(), "while settling: {:?}", rig.problems());
        prop_assert!(settled.is_ok(), "{settled:?}");

        rig.fake.pause();
        let relit = rig.settle();
        prop_assert!(rig.problems().is_empty(), "after a VT switch: {:?}", rig.problems());
        prop_assert!(relit.is_ok(), "after a VT switch: {relit:?}");
        let best = rig.lit_as_many_as_possible();
        prop_assert!(best.is_ok(), "after a VT switch: {best:?}");
    }
}

fn room() -> impl Strategy<Value = u64> {
    prop_oneof![
        Just(0u64),
        (1u64..=12).prop_map(|parts| parts * 1_280 * 720 * 60_000),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1_000, ..ProptestConfig::default() })]

    #[test]
    fn random_hardware_sequences_on_a_card_short_of_room_end_at_the_best_modes_that_fit(
        config in prop_oneof![Just(Config::default()), config()],
        (crtcs, ports) in desk(),
        start in vec((0..4u32, 0..MONITORS), 0..=4),
        room in room(),
        steps in vec(step(), 1..200),
    ) {
        let mut fake = sample::fake(crtcs, &ports);
        fake.give_room(Some(room));
        for (c, m) in start {
            let c = connector(&fake, c);
            fake.plug(c, MonitorId(1 + m));
        }
        let mut rig = Rig::new(fake, config);
        for (i, step) in steps.iter().enumerate() {
            apply(&mut rig, step);
            prop_assert!(rig.problems().is_empty(), "step {i} {step:?}: {:?}", rig.problems());
        }
        let settled = rig.settle();
        prop_assert!(rig.problems().is_empty(), "while settling: {:?}", rig.problems());
        prop_assert!(settled.is_ok(), "{settled:?}");

        rig.fake.pause();
        let relit = rig.settle();
        prop_assert!(rig.problems().is_empty(), "after a VT switch: {:?}", rig.problems());
        prop_assert!(relit.is_ok(), "after a VT switch: {relit:?}");
    }
}

#[derive(Clone, Debug)]
enum Turn {
    Open,
    Close(u64),
    Change(u64),
    Screens(u64),
    Size(u64, u32),
    Keyboard(Option<u64>),
    Fullscreen(u64, bool),
    Maximized(u64, bool),
    Tiled(u64, u8),
    Place(u64, i32),
    Hide(u64, bool),
    Restack(Vec<u64>),
    Done,
    Finish(bool),
    Dirty,
    Redrawn(u64),
    Wait(u64),
    Stood(u64),
    Take,
    Drop,
    Main(Vec<u64>),
    Held(Vec<u64>),
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        3 => Just(Turn::Open),
        2 => (0..12u64).prop_map(Turn::Close),
        1 => (0..12u64).prop_map(Turn::Change),
        1 => (0..4u64).prop_map(Turn::Screens),
        3 => (0..14u64, 0..3u32).prop_map(|(id, size)| Turn::Size(id, size)),
        1 => proptest::option::of(0..12u64).prop_map(Turn::Keyboard),
        1 => (0..14u64, any::<bool>()).prop_map(|(id, on)| Turn::Fullscreen(id, on)),
        1 => (0..14u64, any::<bool>()).prop_map(|(id, on)| Turn::Maximized(id, on)),
        1 => (0..14u64, 0..16u8).prop_map(|(id, edges)| Turn::Tiled(id, edges)),
        2 => (0..14u64, -50..50i32).prop_map(|(id, at)| Turn::Place(id, at)),
        1 => (0..12u64, any::<bool>()).prop_map(|(id, hidden)| Turn::Hide(id, hidden)),
        1 => vec(0..12u64, 0..5).prop_map(Turn::Restack),
        5 => Just(Turn::Done),
        3 => any::<bool>().prop_map(Turn::Finish),
        1 => Just(Turn::Dirty),
        2 => (0..12u64).prop_map(Turn::Redrawn),
        2 => prop_oneof![0..300u64, 900..1_100u64].prop_map(Turn::Wait),
        1 => (100..5_000u64).prop_map(Turn::Stood),
        1 => Just(Turn::Take),
        1 => Just(Turn::Drop),
        1 => vec(0..5u64, 0..3).prop_map(Turn::Main),
        1 => vec(1..5u64, 0..3).prop_map(Turn::Held),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1_000, ..ProptestConfig::default() })]

    #[test]
    fn random_window_manager_rounds_keep_every_invariant(turns in vec(turn(), 1..200)) {
        use bach_model::{Edges, Point, RoundKind, Rounds, Said, Size, Spot, Time, WindowId, Why, Wish, PlaceId};
        let mut rounds = Rounds::new();
        let mut now = Time(0);
        let mut next = 1u64;
        let mut lit = 0u64;
        let mut held: Vec<PlaceId> = Vec::new();
        for turn in turns {
            let said = match turn {
                Turn::Open => {
                    next += 1;
                    rounds.window_opened(WindowId(next), now)
                }
                Turn::Close(id) => rounds.window_closed(WindowId(id), now),
                Turn::Change(id) => rounds.window_changed(WindowId(id), now),
                Turn::Screens(count) => {
                    lit = count;
                    let screens: Vec<Spot> = (1..=count)
                        .map(|place| Spot {
                            place: PlaceId(place),
                            at: Point { x: 0, y: 0 },
                            size: Size { width: 1920, height: 1080 },
                        })
                        .collect();
                    rounds.screens(&screens, now)
                }
                Turn::Size(id, size) => rounds.wish(Wish::Size(
                    WindowId(id),
                    Size { width: size * 400, height: size * 300 },
                )),
                Turn::Keyboard(id) => rounds.wish(Wish::Keyboard(id.map(WindowId))),
                Turn::Fullscreen(id, on) => rounds.wish(Wish::Fullscreen(WindowId(id), on)),
                Turn::Maximized(id, on) => rounds.wish(Wish::Maximized(WindowId(id), on)),
                Turn::Tiled(id, edges) => rounds.wish(Wish::Tiled(
                    WindowId(id),
                    Edges {
                        top: edges & 1 != 0,
                        bottom: edges & 2 != 0,
                        left: edges & 4 != 0,
                        right: edges & 8 != 0,
                    },
                )),
                Turn::Place(id, at) => rounds.wish(Wish::Place(WindowId(id), Point { x: at, y: at })),
                Turn::Hide(id, hidden) => rounds.wish(Wish::Hide(WindowId(id), hidden)),
                Turn::Restack(order) => {
                    let order: Vec<WindowId> = order.into_iter().map(WindowId).collect();
                    rounds.restack(&order)
                }
                Turn::Done => rounds.done(now),
                Turn::Finish(manage) => {
                    let kind = if manage { RoundKind::Manage } else { RoundKind::Render };
                    let open = rounds.open();
                    let said = rounds.finish(kind, now);
                    if open.is_some_and(|open| open != kind) {
                        prop_assert!(!rounds.in_control(), "a finish of the other kind was taken");
                    }
                    said
                }
                Turn::Dirty => rounds.dirty(now),
                Turn::Redrawn(id) => rounds.redrawn_by(WindowId(id), now),
                Turn::Wait(ms) => {
                    now = now.after(ms);
                    rounds.tick(now)
                }
                Turn::Stood(ms) => {
                    let from = now;
                    now = now.after(ms);
                    rounds.stood(from, now);
                    prop_assert!(rounds.deadline().is_none_or(|due| due <= now.after(1000)));
                    rounds.tick(now)
                }
                Turn::Take => {
                    let standing = rounds.laid();
                    rounds.take(now, &standing)
                }
                Turn::Drop => rounds.drop_manager(Why::Late),
                Turn::Main(wanted) => {
                    let wanted: Vec<PlaceId> = wanted.into_iter().map(PlaceId).collect();
                    rounds.wants_main(&wanted);
                    rounds.settle(now)
                }
                Turn::Held(places) => {
                    held = places.into_iter().map(PlaceId).collect();
                    rounds.held(&held);
                    rounds.settle(now)
                }
            };
            prop_assert_eq!(rounds.broken(), None, "after {:?}", said);
            let main = rounds.main_screen();
            let shown = (1..=lit).map(PlaceId).any(|place| !held.contains(&place));
            prop_assert_eq!(main.is_some(), lit > 0);
            prop_assert!(main.is_none_or(|main| main.0 <= lit && !(shown && held.contains(&main))));
            let rounds_said = said.iter().filter(|one| matches!(one, Said::Round { .. })).count();
            prop_assert!(rounds_said <= 2, "{:?}", said);
            if !rounds.in_control() {
                prop_assert_eq!(rounds.deadline(), None);
                prop_assert_eq!(rounds.open(), None);
            }
            if let Some(deadline) = rounds.deadline() {
                prop_assert!(deadline.0 > now.0, "a round outlived its deadline");
            }
            for (id, _, size) in rounds.shown() {
                prop_assert!(size.width > 0 && size.height > 0, "{:?}", id);
                prop_assert!(rounds.placed(id).is_some());
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Key {
    Bind(u64, usize, usize),
    Unbind(u64),
    Enable(u64, bool),
    Layout(u64, Option<u32>),
    Repeat(u64, bool),
    WhileLocked(u64, bool),
    Eat(bool),
    Press(u64, u32, usize, u32, bool),
    Release(u64, u32),
    Motion,
    Gone(u64),
    LetGo,
    Lock(bool),
    Rate(u64, u64),
    Wait(u64),
    Done,
    Dirty,
    Take,
    Drop,
}

fn key_turn() -> impl Strategy<Value = Key> {
    prop_oneof![
        2 => (0..4u64, 0..3usize, 0..2usize).prop_map(|(id, sym, mods)| Key::Bind(id, sym, mods)),
        2 => (0..4u64).prop_map(Key::Unbind),
        4 => (0..4u64, prop::bool::weighted(0.7)).prop_map(|(id, on)| Key::Enable(id, on)),
        1 => (0..4u64, proptest::option::of(0..3u32)).prop_map(|(id, layout)| Key::Layout(id, layout)),
        3 => (0..4u64, prop::bool::weighted(0.7)).prop_map(|(id, on)| Key::Repeat(id, on)),
        2 => (0..4u64, any::<bool>()).prop_map(|(id, on)| Key::WhileLocked(id, on)),
        1 => any::<bool>().prop_map(Key::Eat),
        6 => (0..2u64, prop_oneof![3 => Just(0u32), 2 => 1..4u32], 0..2usize, 0..2u32, prop::bool::weighted(0.1))
            .prop_map(|(device, code, mods, layout, modifier)| Key::Press(device, code, mods, layout, modifier)),
        5 => (0..2u64, prop_oneof![3 => Just(0u32), 2 => 1..4u32]).prop_map(|(device, code)| Key::Release(device, code)),
        2 => Just(Key::Motion),
        1 => (0..2u64).prop_map(Key::Gone),
        1 => Just(Key::LetGo),
        1 => any::<bool>().prop_map(Key::Lock),
        1 => (0..700u64, 0..40u64).prop_map(|(delay, rate)| Key::Rate(delay, rate)),
        3 => prop_oneof![6 => 0..120u64, 1 => 900..1_100u64].prop_map(Key::Wait),
        5 => Just(Key::Done),
        2 => Just(Key::Dirty),
        3 => Just(Key::Take),
        1 => Just(Key::Drop),
    ]
}

mod keys {
    use bach_model::{
        BindingChange, BindingId, Bindings, DeviceId, Entry, Heard, LAYOUTS, Laid, Merge, Mods,
        RoundKind, Rounds, Said, Struck, Time, Wait, Waiting, Why, Wish,
    };
    use std::collections::BTreeMap;

    pub const SYMS: [u32; 3] = [0x71, 0x51, 0x6ca];
    pub const MODS: [Mods; 3] = [Mods::NONE, Mods::LOGO, Mods::CTRL];
    const KEYMAP: [[u32; 2]; 4] = [[0x71, 0x6ca], [0x77, 0x6c3], [0x2f, 0x2e], [0xff0d, 0xff0d]];

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Ev {
        Press(u64, Struck),
        Release(u64, DeviceId, u32),
        Motion(u64),
    }

    impl Merge for Ev {
        fn merge(&mut self, next: &Ev) -> bool {
            matches!((self, next), (Ev::Motion(_), Ev::Motion(_)))
        }
    }

    pub fn struck(device: u64, code: u32, mods: usize, layout: u32, modifier: bool) -> Struck {
        let mut syms = [None; LAYOUTS];
        let row = KEYMAP.get(code as usize).copied().unwrap_or_default();
        for (slot, sym) in syms.iter_mut().zip(row) {
            *slot = Some(sym);
        }
        Struck {
            device: DeviceId(device),
            code,
            mods: MODS.get(mods).copied().unwrap_or_default(),
            layout,
            syms,
            modifier,
        }
    }

    pub struct Desk {
        pub rounds: Rounds,
        pub bindings: Bindings,
        pub waiting: Waiting<Ev>,
        pub now: Time,
        pub seq: u64,
        pub handled: Vec<u64>,
        pub pressed: BTreeMap<(DeviceId, u32), Heard>,
        pub faults: Vec<String>,
        pub locked: bool,
    }

    impl Default for Desk {
        fn default() -> Desk {
            Desk {
                rounds: Rounds::new(),
                bindings: Bindings::new(),
                waiting: Waiting::new(),
                now: Time(0),
                seq: 0,
                handled: Vec::new(),
                pressed: BTreeMap::new(),
                faults: Vec::new(),
                locked: false,
            }
        }
    }

    impl Desk {
        pub fn hear(&mut self, said: Vec<Said>) {
            for one in said {
                match one {
                    Said::Round {
                        number,
                        kind: RoundKind::Manage,
                        ..
                    } => self.waiting.began(number),
                    Said::Managed(number) => {
                        self.bindings.land();
                        self.waiting.landed(number);
                    }
                    Said::Dropped(_) => {
                        self.bindings.reset();
                        for heard in self.pressed.values_mut() {
                            if matches!(heard, Heard::Pressed(_)) {
                                *heard = Heard::Swallowed;
                            }
                        }
                        self.waiting.ended();
                    }
                    _ => {}
                }
            }
            self.drain();
        }

        pub fn drain(&mut self) {
            while let Some(event) = self.waiting.freed() {
                self.handle(event);
            }
        }

        pub fn told(&mut self, heard: Heard) {
            if heard.tells() {
                self.waiting.told();
                let said = self.rounds.dirty(self.now);
                self.hear(said);
            }
        }

        pub fn change(&mut self, id: u64, change: Option<BindingChange>, eat: Option<bool>) {
            if self.rounds.open() != Some(RoundKind::Manage) && !self.seq.is_multiple_of(8) {
                let said = self.rounds.dirty(self.now);
                self.hear(said);
                if self.rounds.open() != Some(RoundKind::Manage) {
                    return;
                }
            }
            let said = self.rounds.wish(Wish::Bindings);
            if !said.is_empty() {
                self.hear(said);
                return;
            }
            if let Some(change) = change {
                let _ = self.bindings.stage(BindingId(id), change);
            }
            if let Some(eat) = eat {
                self.bindings.stage_eat(eat);
            }
        }

        pub fn input(&mut self, event: Ev) {
            match self.waiting.hold(event) {
                Entry::Now(event) => self.handle(event),
                Entry::Queued => {}
                Entry::Over(event) => {
                    let said = self.rounds.drop_manager(Why::Late);
                    self.hear(said);
                    self.handle(event);
                }
            }
        }

        fn handle(&mut self, event: Ev) {
            let seq = match event {
                Ev::Press(seq, _) | Ev::Release(seq, _, _) | Ev::Motion(seq) => seq,
            };
            self.handled.push(seq);
            match event {
                Ev::Press(_, struck) => {
                    let key = (struck.device, struck.code);
                    let fresh = !self.pressed.contains_key(&key);
                    let heard = self.bindings.press(struck, self.now);
                    if let Heard::Pressed(id) = heard
                        && !self
                            .bindings
                            .binding(id)
                            .is_some_and(|binding| binding.enabled)
                    {
                        self.faults.push(format!("{id:?} fired while disabled"));
                    }
                    if let Heard::Pressed(id) = heard
                        && self.locked
                        && !self
                            .bindings
                            .binding(id)
                            .is_some_and(|binding| binding.while_locked)
                    {
                        self.faults.push(format!("{id:?} fired while locked"));
                    }
                    if fresh {
                        self.pressed.insert(key, heard);
                    } else if heard != Heard::Swallowed {
                        self.faults.push(format!("a second press gave {heard:?}"));
                    }
                    self.told(heard);
                }
                Ev::Release(_, device, code) => {
                    let expected = match self.pressed.remove(&(device, code)) {
                        None | Some(Heard::App) => Heard::App,
                        Some(Heard::Pressed(id)) => Heard::Released(id),
                        Some(_) => Heard::Swallowed,
                    };
                    let heard = self.bindings.release(device, code);
                    if heard != expected {
                        self.faults
                            .push(format!("released {heard:?}, pressed {expected:?}"));
                    }
                    self.told(heard);
                }
                Ev::Motion(_) => {}
            }
        }

        pub fn let_go(&mut self, device: Option<u64>) {
            self.waiting.forget(|event| match event {
                Ev::Press(_, struck) => {
                    device.is_none_or(|device| struck.device == DeviceId(device))
                }
                Ev::Release(_, held, _) => device.is_none_or(|device| *held == DeviceId(device)),
                Ev::Motion(_) => false,
            });
            let owed: Vec<Heard> = self
                .pressed
                .iter()
                .filter(|((held, _), _)| device.is_none_or(|device| *held == DeviceId(device)))
                .filter_map(|(_, heard)| match heard {
                    Heard::Pressed(id) => Some(Heard::Released(*id)),
                    _ => None,
                })
                .collect();
            self.pressed
                .retain(|(held, _), _| device.is_some_and(|device| *held != DeviceId(device)));
            let heard = match device {
                Some(device) => self.bindings.device_gone(DeviceId(device)),
                None => self.bindings.release_all(),
            };
            if heard != owed {
                self.faults.push(format!("let go {heard:?}, owed {owed:?}"));
            }
            let kept = match device {
                Some(device) => self.bindings.holds(DeviceId(device)),
                None => (0..2).any(|device| self.bindings.holds(DeviceId(device))),
            };
            if kept {
                self.faults
                    .push(format!("keys of {device:?} are still held"));
            }
            if device.is_none() && self.bindings.deadline().is_some() {
                self.faults
                    .push("a repeat survived letting go of every key".to_string());
            }
            if let Some(last) = heard.last() {
                self.told(*last);
            }
        }

        pub fn wait(&mut self, ms: u64) {
            self.now = self.now.after(ms);
            let said = self.rounds.tick(self.now);
            self.hear(said);
            self.repeats();
        }

        pub fn repeats(&mut self) {
            if self.waiting.wait() == Wait::Free
                && self.waiting.is_empty()
                && let Some(heard) = self.bindings.tick(self.now)
            {
                self.told(heard);
            }
        }

        pub fn take(&mut self) {
            if !self.rounds.in_control() {
                let said = self.rounds.take(self.now, &Laid::default());
                self.hear(said);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1_000, ..ProptestConfig::default() })]

    #[test]
    fn random_keys_under_a_window_manager_keep_every_invariant(turns in vec(key_turn(), 1..250)) {
        use bach_model::{BindingChange, BindingId, DeviceId, Wait, Why};
        use keys::{Desk, Ev, MODS, SYMS, struck};
        let mut desk = Desk::default();
        desk.take();
        for turn in turns {
            match turn {
                Key::Bind(id, sym, mods) => {
                    if desk.rounds.in_control() {
                        let _ = desk.bindings.bind(BindingId(id), SYMS[sym], MODS[mods]);
                    }
                }
                Key::Unbind(id) => {
                    desk.bindings.unbind(BindingId(id));
                    for heard in desk.pressed.values_mut() {
                        if *heard == bach_model::Heard::Pressed(BindingId(id)) {
                            *heard = bach_model::Heard::Swallowed;
                        }
                    }
                }
                Key::Enable(id, on) => desk.change(id, Some(BindingChange::Enabled(on)), None),
                Key::Layout(id, layout) => desk.change(id, Some(BindingChange::Layout(layout)), None),
                Key::Repeat(id, on) => desk.change(id, Some(BindingChange::Repeat(on)), None),
                Key::WhileLocked(id, on) => {
                    desk.change(id, Some(BindingChange::WhileLocked(on)), None);
                }
                Key::Eat(on) => desk.change(0, None, Some(on)),
                Key::Press(device, code, mods, layout, modifier) => {
                    desk.seq += 1;
                    let event = Ev::Press(desk.seq, struck(device, code, mods, layout, modifier));
                    desk.input(event);
                }
                Key::Release(device, code) => {
                    desk.seq += 1;
                    let event = Ev::Release(desk.seq, DeviceId(device), code);
                    desk.input(event);
                }
                Key::Motion => {
                    desk.seq += 1;
                    let event = Ev::Motion(desk.seq);
                    desk.input(event);
                }
                Key::Gone(device) => desk.let_go(Some(device)),
                Key::LetGo => desk.let_go(None),
                Key::Lock(on) => {
                    if on != desk.locked && desk.bindings.deadline().is_some() {
                        desk.bindings.set_locked(on);
                        prop_assert_eq!(desk.bindings.deadline(), None, "a repeat outlived the lock");
                    }
                    desk.bindings.set_locked(on);
                    desk.locked = on;
                }
                Key::Rate(delay, rate) => desk.bindings.set_rate(delay, rate),
                Key::Wait(ms) => desk.wait(ms),
                Key::Done => {
                    if desk.rounds.open().is_some() {
                        let now = desk.now;
                        let said = desk.rounds.done(now);
                        desk.hear(said);
                    }
                }
                Key::Dirty => {
                    let now = desk.now;
                    let said = desk.rounds.dirty(now);
                    desk.hear(said);
                }
                Key::Take => desk.take(),
                Key::Drop => {
                    let said = desk.rounds.drop_manager(Why::Stopped);
                    desk.hear(said);
                }
            }
            desk.repeats();
            prop_assert_eq!(desk.faults.first(), None);
            prop_assert_eq!(desk.bindings.broken(), None);
            prop_assert_eq!(desk.rounds.broken(), None);
            prop_assert!(!desk.waiting.broken());
            prop_assert!(desk.handled.windows(2).all(|pair| pair[0] < pair[1]), "input out of order");
            if desk.waiting.wait() == Wait::Free {
                prop_assert!(desk.waiting.is_empty(), "free input left waiting");
            } else {
                prop_assert!(desk.rounds.in_control(), "input waits for no window manager");
                prop_assert!(desk.rounds.deadline().is_some(), "input waits for no round");
            }
            if !desk.rounds.in_control() {
                prop_assert!(desk.bindings.is_empty(), "bindings outlived their window manager");
            }
            if let Some(deadline) = desk.bindings.deadline() {
                prop_assert!(deadline.0 > desk.now.0 || desk.waiting.wait() != Wait::Free || !desk.waiting.is_empty(), "a repeat is overdue");
            }
        }
    }
}

#[test]
fn a_repeat_that_fell_due_while_input_waited_comes_once_the_round_frees_it() {
    use bach_model::{BindingChange, BindingId, Time, Wait};
    use keys::{Desk, Ev, MODS, SYMS, struck};
    let mut desk = Desk::default();
    desk.take();
    assert_eq!(desk.bindings.bind(BindingId(0), SYMS[0], MODS[1]), Ok(()));
    desk.change(0, Some(BindingChange::Enabled(true)), None);
    desk.change(0, Some(BindingChange::Repeat(true)), None);
    for _ in 0..2 {
        let said = desk.rounds.done(desk.now);
        desk.hear(said);
    }
    assert_eq!(desk.waiting.wait(), Wait::Free);
    desk.seq += 1;
    let event = Ev::Press(desk.seq, struck(0, 0, 1, 0, false));
    desk.input(event);
    assert_ne!(desk.waiting.wait(), Wait::Free, "the press was not heard");
    for _ in 0..6 {
        desk.wait(100);
    }
    assert_eq!(desk.now, Time(600));
    let said = desk.rounds.done(desk.now);
    desk.hear(said);
    assert_eq!(desk.waiting.wait(), Wait::Free);
    desk.repeats();
    assert_ne!(
        desk.waiting.wait(),
        Wait::Free,
        "the due repeat was not heard"
    );
    assert_eq!(desk.faults.first(), None);
}

#[test]
fn a_keyboard_that_goes_takes_its_waiting_presses_with_it() {
    use bach_model::{BindingChange, BindingId, DeviceId, Wait};
    use keys::{Desk, Ev, MODS, SYMS, struck};
    let mut desk = Desk::default();
    desk.take();
    assert_eq!(desk.bindings.bind(BindingId(0), SYMS[0], MODS[1]), Ok(()));
    desk.change(0, Some(BindingChange::Enabled(true)), None);
    desk.change(0, Some(BindingChange::Repeat(true)), None);
    for _ in 0..2 {
        let said = desk.rounds.done(desk.now);
        desk.hear(said);
    }
    desk.seq += 1;
    let event = Ev::Press(desk.seq, struck(0, 0, 1, 0, false));
    desk.input(event);
    desk.seq += 1;
    let event = Ev::Press(desk.seq, struck(1, 0, 1, 0, false));
    desk.input(event);
    assert_eq!(desk.waiting.len(), 1);
    desk.let_go(Some(1));
    assert!(desk.waiting.is_empty());
    let said = desk.rounds.done(desk.now);
    desk.hear(said);
    assert_eq!(desk.waiting.wait(), Wait::Free);
    assert!(!desk.bindings.holds(DeviceId(1)));
    desk.let_go(None);
    assert_eq!(desk.bindings.deadline(), None);
    assert_eq!(desk.faults.first(), None);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1_000, ..ProptestConfig::default() })]

    #[test]
    fn random_events_never_open_a_lock_without_a_yes_and_always_leave_a_way_back(
        rules in proptest::option::weighted(0.9, locking::rules()),
        own in prop::bool::weighted(0.8),
        turns in vec(locking::turn(), 1..200),
    ) {
        let mut world = locking::World::new(rules, own);
        for (i, turn) in turns.into_iter().enumerate() {
            world.turn(turn.clone());
            prop_assert_eq!(world.faults.first(), None, "turn {} {:?}: {:?}", i, turn, world.locker);
        }
        world.a_person_gets_back_in();
        prop_assert_eq!(world.faults.first(), None, "at the end: {:?}", world.locker);
    }

    #[test]
    fn random_events_never_keep_a_login_that_fails_and_never_end_one_without_a_reason(
        named in any::<bool>(),
        turns in vec(greeting::turn(), 1..60),
    ) {
        let mut world = greeting::World::new(named);
        for (i, turn) in turns.into_iter().enumerate() {
            world.turn(turn);
            prop_assert_eq!(world.faults.first(), None, "turn {} {:?}: {:?}", i, turn, world.greeter);
        }
        world.a_login_comes_or_it_is_over();
        prop_assert_eq!(world.faults.first(), None, "at the end: {:?}", world.greeter);
    }
}
