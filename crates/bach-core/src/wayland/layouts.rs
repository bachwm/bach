use bach_config::Keyboard;
use smithay::input::keyboard::Layout;

use super::Server;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutTold {
    pub layout: Option<String>,
    pub variant: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutsTold {
    pub layouts: Vec<LayoutTold>,
    pub active: u32,
}

fn written(list: Option<&str>, at: usize) -> Option<String> {
    list?
        .split(',')
        .nth(at)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
}

#[derive(Default)]
pub(super) struct Layouts {
    before_the_keys: Layout,
    before_the_lock: Option<Layout>,
    starts: bool,
    asked: Option<Keyboard>,
    known: Option<Vec<LayoutTold>>,
}

impl Layouts {
    pub(super) fn are_those_of(&mut self, block: Option<&Keyboard>) {
        self.asked = block.cloned();
        self.known = None;
    }

    pub(super) fn are_new(&mut self) {
        self.before_the_keys = Layout::default();
        self.before_the_lock = self.before_the_lock.map(|_| Layout::default());
    }
}

impl Server {
    pub fn layouts_told(&mut self) -> Option<LayoutsTold> {
        let keyboard = self.hands.keyboard.clone()?;
        let active = self.layout().0;
        if self.hands.layouts.known.is_none() {
            let names = keyboard.with_xkb_state(self, |keys| {
                let xkb = keys.xkb().lock().ok()?;
                let names = xkb.layouts().map(|layout| xkb.layout_name(layout));
                Some(names.map(str::to_string).collect::<Vec<String>>())
            })?;
            let asked = self.hands.layouts.asked.as_ref();
            let layout = asked.and_then(|block| block.layout.as_deref());
            let variant = asked
                .filter(|block| block.layout.is_some())
                .and_then(|block| block.variant.as_deref());
            let known = names.into_iter().enumerate().map(|(at, name)| LayoutTold {
                layout: written(layout, at),
                variant: written(variant, at),
                name: Some(name).filter(|name| !name.is_empty()),
            });
            self.hands.layouts.known = Some(known.collect());
        }
        let layouts = self.hands.layouts.known.clone()?;
        Some(LayoutsTold { layouts, active })
    }

    pub(super) fn layout(&self) -> Layout {
        Layout(self.modifiers().serialized.layout_effective)
    }

    fn uses_layout(&mut self, layout: Layout) {
        if let Some(keyboard) = self.hands.keyboard.clone() {
            keyboard.with_xkb_state(self, |mut keys| keys.set_layout(layout));
        }
    }

    pub(super) fn layout_before_the_keys(&mut self) {
        self.hands.layouts.before_the_keys = self.layout();
    }

    pub(super) fn layout_after_a_key(&mut self, down: bool) {
        self.hands.layouts.starts &= !down;
        if self.hands.layouts.starts {
            self.uses_layout(Layout::default());
        }
    }

    pub(crate) fn starts_in_the_first_layout(&mut self) {
        self.hands.layouts.starts = true;
        self.uses_layout(Layout::default());
    }

    pub(super) fn layout_at_the_lock(&mut self) {
        let before = if self.hands.keys.is_empty() {
            self.layout()
        } else {
            self.hands.layouts.before_the_keys
        };
        self.hands.layouts.before_the_lock = Some(before);
        self.starts_in_the_first_layout();
    }

    pub(super) fn layout_from_before_the_lock(&mut self) {
        self.hands.layouts.starts = false;
        if let Some(before) = self.hands.layouts.before_the_lock.take() {
            self.hands.layouts.before_the_keys = before;
            self.uses_layout(before);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::hands::{Hand, Heard};
    use super::super::lockers::{Bench, EMERGENCY, block, keyed};
    use super::super::locking::{Locker, locking};
    use super::super::wire::word;
    use super::*;

    const MODIFIERS: u32 = 4;
    const CTRL: u32 = 29;
    const SHIFT: u32 = 42;
    const ALT: u32 = 56;
    const SUPER: u32 = 125;
    const L: u32 = 38;
    const LOCKS: [u32; 4] = [CTRL, ALT, SHIFT, L];

    fn layouts(hand: &Hand, heard: &Heard) -> Vec<u32> {
        hand.keyboard_heard(heard, MODIFIERS)
            .iter()
            .map(|body| word(body, 16))
            .collect()
    }

    fn told(hand: &mut Hand, server: &mut Server) -> Option<u32> {
        let heard = hand.heard(server);
        layouts(hand, &heard).last().copied()
    }

    fn types(server: &mut Server, codes: &[u32]) {
        for code in codes {
            server.key(*code, true);
        }
        for code in codes.iter().rev() {
            server.key(*code, false);
        }
    }

    fn locked(server: &mut Server) -> (Locker, Vec<u32>) {
        let mut locker = Locker::new(server, "layouts-locker");
        server.lock_shown();
        let (_, heard) = locker.shows(server);
        let told = layouts(&locker.hand, &heard);
        (locker, told)
    }

    fn with(layout: &str, options: &str) -> (Server, Hand) {
        let mut server = locking();
        server.keyboard(Some(&keyed(layout, Some(options))));
        let mut app = Hand::new(&mut server, "layouts-app");
        app.shows(&mut server, 300, 200);
        (server, app)
    }

    fn known(server: &mut Server) -> (Vec<[Option<String>; 3]>, u32) {
        let told = server.layouts_told().unwrap();
        let layouts = told.layouts.into_iter();
        (
            layouts
                .map(|one| [one.layout, one.variant, one.name])
                .collect(),
            told.active,
        )
    }

    fn row(layout: &str, variant: &str, name: &str) -> [Option<String>; 3] {
        [layout, variant, name].map(|text| Some(text.to_string()).filter(|text| !text.is_empty()))
    }

    #[test]
    fn the_layouts_are_told_as_the_settings_and_the_keymap_name_them_with_the_one_that_is_on() {
        let (mut server, _app) = with("us,ru,il", "grp:alt_shift_toggle");
        let three = vec![
            row("us", "", "English (US)"),
            row("ru", "", "Russian"),
            row("il", "", "Hebrew"),
        ];
        for active in [0, 1, 2, 0, 1] {
            assert_eq!(known(&mut server), (three.clone(), active));
            types(&mut server, &[ALT, SHIFT]);
        }
        let (mut locker, _) = locked(&mut server);
        assert_eq!(known(&mut server), (three.clone(), 0));
        locker.unlocks(&mut server);
        assert_eq!(known(&mut server), (three, 2));
        server.keyboard(Some(&Keyboard {
            variant: Some(",phonetic".to_string()),
            ..keyed("de,ru", None)
        }));
        let two = vec![
            row("de", "", "German"),
            row("ru", "phonetic", "Russian (phonetic)"),
        ];
        assert_eq!(known(&mut server), (two, 0));
    }

    #[test]
    fn layouts_that_no_settings_name_are_told_by_the_name_of_the_keymap_alone() {
        let mut server = locking();
        let usual = known(&mut server);
        assert!(!usual.0.is_empty());
        for [layout, variant, name] in &usual.0 {
            assert_eq!((layout, variant), (&None, &None));
            assert!(name.is_some());
        }
        server.keyboard(Some(&Keyboard {
            variant: Some("dvorak".to_string()),
            ..Keyboard::default()
        }));
        assert_eq!(known(&mut server).0[0][..2], [None, None]);
        server.keyboard(Some(&keyed("us,ru", None)));
        assert_eq!(known(&mut server).0.len(), 2);
        server.keyboard(Some(&keyed("no-such-layout", None)));
        assert_eq!(known(&mut server), usual);
        server.keyboard(Some(&keyed("us,ru", None)));
        server.keyboard(None);
        assert_eq!(known(&mut server), usual);
    }

    #[test]
    fn a_lock_starts_in_the_first_layout_and_the_opening_brings_back_the_one_from_before() {
        let (mut server, mut app) = with("us,ru,il", "grp:alt_shift_toggle");
        types(&mut server, &[ALT, SHIFT]);
        assert_eq!(told(&mut app, &mut server), Some(1));
        let (mut locker, first) = locked(&mut server);
        assert_eq!(first, [0]);
        types(&mut server, &[ALT, SHIFT]);
        types(&mut server, &[ALT, SHIFT]);
        assert_eq!(told(&mut locker.hand, &mut server), Some(2));
        let heard = app.heard(&mut server);
        assert!(!layouts(&app, &heard).contains(&2));
        locker.unlocks(&mut server);
        assert!(!server.locked());
        assert_eq!(told(&mut app, &mut server), Some(1));
        assert_eq!(told(&mut locker.hand, &mut server), None);
        types(&mut server, &[ALT, SHIFT]);
        assert_eq!(told(&mut app, &mut server), Some(2));
    }

    #[test]
    fn the_lock_key_leads_to_the_first_layout_though_its_own_keys_change_it() {
        for (options, changes) in [
            ("grp:alt_shift_toggle", [ALT, SHIFT]),
            ("grp:ctrl_shift_toggle", [CTRL, SHIFT]),
            ("grp:ctrl_alt_toggle", [CTRL, ALT]),
        ] {
            for before in 0..3 {
                let mut bench = Bench::new(Some(block("my-lock", None)));
                bench
                    .server
                    .keyboard(Some(&keyed("us,ru,il", Some(options))));
                for _ in 0..before {
                    bench.presses(&changes);
                }
                bench.presses(&LOCKS);
                assert!(bench.server.locked());
                bench.follow(0);
                let mut locker = bench.holds(0, 10);
                assert_eq!(bench.server.layout(), Layout(0), "{options} {before}");
                for again in [LOCKS, EMERGENCY] {
                    bench.presses(&changes);
                    let told = told(&mut locker.hand, &mut bench.server);
                    assert_eq!(told, Some(1), "{options} {before}");
                    bench.presses(&again);
                    assert_eq!(bench.server.layout(), Layout(0), "{options} {before}");
                }
                bench.app.heard(&mut bench.server);
                bench.follow(20);
                let locker = bench.holds(1, 30);
                bench.opened_by(locker, 40);
                let told = told(&mut bench.app, &mut bench.server);
                assert_eq!(told, Some(before), "{options}");
            }
        }
    }

    #[test]
    fn a_layout_that_is_on_only_while_a_key_is_held_does_not_stay_after_the_lock() {
        let (mut server, mut app) = with("us,ru", "grp:win_switch");
        server.key(SUPER, true);
        assert_eq!(told(&mut app, &mut server), Some(1));
        let (mut locker, first) = locked(&mut server);
        assert_eq!(first, [0]);
        server.key(SUPER, false);
        assert_eq!(server.layout(), Layout(0));
        locker.unlocks(&mut server);
        assert_eq!(told(&mut app, &mut server), Some(0));
    }

    #[test]
    fn a_layout_that_changes_as_the_keys_of_the_lock_are_let_go_is_the_first_all_the_same() {
        let (mut server, _app) = with("us,ru", "grp:alt_shift_toggle");
        for code in [CTRL, L] {
            server.key(code, true);
        }
        let (mut locker, _) = locked(&mut server);
        for code in [L, CTRL] {
            server.uses_layout(Layout(1));
            server.key(code, false);
            assert_eq!(server.layout(), Layout(0));
        }
        server.key(L, true);
        server.uses_layout(Layout(1));
        server.key(L, false);
        assert_eq!(server.layout(), Layout(1));
        locker.unlocks(&mut server);
        assert_eq!(server.layout(), Layout(0));
        server.uses_layout(Layout(1));
        server.key(L, false);
        types(&mut server, &[L]);
        assert_eq!(server.layout(), Layout(1));
    }

    #[test]
    fn a_change_of_the_settings_during_a_lock_starts_in_the_first_of_the_new_layouts() {
        let (mut server, mut app) = with("us,ru", "grp:alt_shift_toggle");
        types(&mut server, &[ALT, SHIFT]);
        let (mut locker, _) = locked(&mut server);
        server.keyboard(Some(&keyed("de,us,ru", Some("grp:alt_shift_toggle"))));
        assert_eq!(server.layout(), Layout(0));
        types(&mut server, &[ALT, SHIFT]);
        assert_eq!(server.layout(), Layout(1));
        locker.unlocks(&mut server);
        assert_eq!(told(&mut app, &mut server), Some(0));
    }

    #[test]
    fn without_a_lock_nothing_changes_the_layout_but_its_keys() {
        let mut bench = Bench::new(None);
        bench
            .server
            .keyboard(Some(&keyed("us,ru", Some("grp:alt_shift_toggle"))));
        bench.presses(&[ALT, SHIFT]);
        bench.presses(&[SUPER, L]);
        assert_eq!(bench.server.layout(), Layout(1));
        bench.presses(&LOCKS);
        assert_eq!(bench.server.layout(), Layout(0));
        bench.server.hands_away();
        assert_eq!(bench.server.layout(), Layout(0));
    }
}
