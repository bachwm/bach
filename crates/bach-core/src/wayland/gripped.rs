use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use bach_config::wm::{ALT, CTRL, Chord, SHIFT, SUPER};
use bach_config::{Keys, LOCK_KEY, SAFE_MODE_KEYS};
use bach_model::{DEVICES, DeviceId};
use smithay::input::keyboard::{Keycode, xkb};

use super::Server;
use super::bound::Bound;
use super::seat::KEYS;
use crate::escape;

const LAYOUTS: u32 = 4;
const KEYCODES: u32 = 8;
const RETURN: u32 = 0xff0d;
const LIFE: u32 = CTRL | ALT | SHIFT;
const EMERGENCY: Chord = Chord {
    keysym: RETURN,
    modifiers: LIFE,
    with_mod: false,
};
const RESTART: Chord = Chord {
    keysym: 0x72,
    modifiers: LIFE,
    with_mod: false,
};
const MODIFIERS: [(&str, u32); 4] = [
    ("Shift", SHIFT),
    ("Control", CTRL),
    ("Mod1", ALT),
    ("Mod4", SUPER),
];
const US_MODIFIERS: [(u32, u32); 8] = [
    (29, CTRL),
    (97, CTRL),
    (42, SHIFT),
    (54, SHIFT),
    (56, ALT),
    (100, ALT),
    (125, SUPER),
    (126, SUPER),
];
const US_RETURN: u32 = 28;
const FROM_US_R_TO_P: std::ops::RangeInclusive<u32> = 19..=25;
const US_ROWS: [(u32, &str); 4] = [
    (2, "1234567890"),
    (16, "qwertyuiop"),
    (30, "asdfghjkl"),
    (44, "zxcvbnm"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LockKey {
    pub(crate) used: Option<Chord>,
    pub(crate) unusable: Option<Unusable>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unusable {
    key: Chord,
    why: Why,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Missing,
    Modifier,
    Console,
    Taken,
}

impl fmt::Display for Unusable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = self.key;
        match self.why {
            Why::Missing => write!(out, "the keyboard has no `{key}`, which the settings name"),
            Why::Modifier => write!(
                out,
                "`{key}`, which the settings name, needs a modifier that the keyboard does not have in every layout"
            ),
            Why::Console => write!(
                out,
                "`{key}`, which the settings name, stops Bach or switches the console on this keyboard"
            ),
            Why::Taken => write!(
                out,
                "`{key}`, which the settings name, has the place of another of Bach's keys on this keyboard"
            ),
        }
    }
}

#[derive(Default)]
pub(super) struct Grip {
    held: BTreeMap<DeviceId, BTreeSet<u32>>,
    taken: BTreeSet<(DeviceId, u32)>,
    pub(super) tablet_buttons: BTreeMap<(DeviceId, u32), Vec<u32>>,
    board: Option<Board>,
    named: Option<Chord>,
    lock_key: LockKey,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Key {
    keysyms: BTreeSet<u32>,
    always: u32,
    ever: u32,
    of_life: u32,
}

type Laid = BTreeMap<u32, (u32, u32)>;

struct Board {
    layouts: Vec<Laid>,
    keys: BTreeMap<u32, Key>,
}

impl Grip {
    pub(super) fn let_go(&mut self) {
        self.held.clear();
        self.taken.clear();
        self.tablet_buttons.clear();
    }

    pub(super) fn gone(&mut self, device: DeviceId) {
        self.held.remove(&device);
        self.taken.retain(|(holder, _)| *holder != device);
        self.tablet_buttons
            .retain(|(holder, _), _| *holder != device);
    }

    pub(super) fn holds_a_key(&self) -> bool {
        !self.held.is_empty()
    }

    #[cfg(test)]
    pub(super) fn took(&self, device: DeviceId, code: u32) -> bool {
        self.taken.contains(&(device, code))
    }

    pub(super) fn forget_the_board(&mut self) {
        self.board = None;
    }

    pub(super) fn knows_the_board(&self) -> bool {
        self.board.is_some()
    }

    fn presses(&mut self, device: DeviceId, code: u32) -> bool {
        let known = self.held.len();
        let held = match self.held.get_mut(&device) {
            Some(held) => held,
            None if known < DEVICES => self.held.entry(device).or_default(),
            None => return false,
        };
        held.len() < KEYS && held.insert(code)
    }

    fn releases(&mut self, device: DeviceId, code: u32) -> bool {
        if let Some(held) = self.held.get_mut(&device) {
            held.remove(&code);
            if held.is_empty() {
                self.held.remove(&device);
            }
        }
        self.taken.remove(&(device, code))
    }

    fn finds_the_lock_key(&mut self) {
        let named = self.board.as_ref().zip(self.named);
        self.lock_key = named.map_or_else(LockKey::default, |(board, named)| {
            let why = board.refuses(named);
            LockKey {
                used: Some(if why.is_some() { LOCK_KEY } else { named }),
                unusable: why.map(|why| Unusable { key: named, why }),
            }
        });
    }

    fn holds(&self, modifiers: u32) -> bool {
        let held = |part: fn(&Key) -> u32| {
            let keys = self.board.iter().map(|board| &board.keys);
            keys.flat_map(|keys| {
                self.held
                    .values()
                    .flatten()
                    .filter_map(|code| keys.get(code))
            })
            .fold(0, |all, key| all | part(key))
        };
        if modifiers == LIFE {
            held(|key| key.of_life) == LIFE
        } else {
            held(|key| key.always) == modifiers && held(|key| key.ever) == modifiers
        }
    }

    fn own(&self, code: u32) -> Option<Bound> {
        let board = self.board.as_ref()?;
        let keys = [
            (Bound::Emergency, Some(EMERGENCY)),
            (Bound::Lock, self.lock_key.used),
            (Bound::Restart, Some(RESTART)),
        ];
        let pressed = |chord: Chord| self.holds(chord.modifiers) && board.is(code, chord.keysym);
        let found = keys
            .into_iter()
            .find(|(_, chord)| chord.is_some_and(pressed))
            .map(|(bound, _)| bound);
        let crowded_out = || {
            self.lock_key.used == Some(LOCK_KEY)
                && self.holds(LIFE)
                && board.restarts_instead() == Some(code)
        };
        found.or_else(|| crowded_out().then_some(Bound::Restart))
    }
}

impl Board {
    fn plain() -> Board {
        let mut keys = BTreeMap::new();
        for (first, row) in US_ROWS {
            for (code, letter) in (first..).zip(row.chars()) {
                keys.insert(code, (u32::from(letter), 0));
            }
        }
        keys.insert(US_RETURN, (RETURN, 0));
        for (code, modifier) in US_MODIFIERS {
            keys.insert(code, (0, modifier));
        }
        Board::of(vec![keys])
    }

    fn read(keymap: String) -> Option<Board> {
        let context =
            xkb::Context::new(xkb::CONTEXT_NO_DEFAULT_INCLUDES | xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
        if context.get_raw_ptr().is_null() {
            return None;
        }
        let keymap = xkb::Keymap::new_from_string(
            &context,
            keymap,
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )?;
        let layouts = 0..keymap.num_layouts().min(LAYOUTS);
        Some(Board::of(
            layouts.map(|layout| layout_of(&keymap, layout)).collect(),
        ))
    }

    fn of(layouts: Vec<Laid>) -> Board {
        let codes: BTreeSet<u32> = layouts.iter().flat_map(BTreeMap::keys).copied().collect();
        let keys = codes.into_iter().map(|code| {
            let mut key = Key {
                always: u32::MAX,
                ..Key::default()
            };
            for layout in &layouts {
                let (keysym, modifiers) = layout.get(&code).copied().unwrap_or_default();
                key.keysyms.insert(keysym);
                key.always &= modifiers;
                key.ever |= modifiers;
            }
            key.of_life = key.ever;
            (code, key)
        });
        let keys = keys.collect();
        let mut board = Board { layouts, keys };
        board.gives_life_its_modifiers();
        board
    }

    fn gives_life_its_modifiers(&mut self) {
        let missing = |keys: &BTreeMap<u32, Key>| {
            let mut wanted = [CTRL, ALT, SHIFT].into_iter();
            wanted.find(|modifier| keys.values().all(|key| key.of_life != *modifier))
        };
        while let Some(missing) = missing(&self.keys) {
            for (code, modifier) in US_MODIFIERS {
                if modifier == missing {
                    self.keys.entry(code).or_default().of_life = modifier;
                }
            }
        }
    }

    fn gives(&self, keysym: u32) -> bool {
        self.keys.values().any(|key| key.keysyms.contains(&keysym))
    }

    fn is(&self, code: u32, keysym: u32) -> bool {
        let here = self
            .keys
            .get(&code)
            .is_some_and(|key| key.keysyms.contains(&keysym));
        here || (us_place(keysym) == Some(code) && !self.gives(keysym))
    }

    fn codes(&self, wanted: Keys, layout: usize) -> Option<Vec<u32>> {
        let modifiers = MODIFIERS.iter().map(|(_, modifier)| *modifier);
        let modifiers = modifiers.filter(|modifier| wanted.modifiers & modifier != 0);
        let mut codes: Vec<u32> = modifiers
            .map(|modifier| self.holds_down(modifier))
            .collect::<Option<_>>()?;
        if let Some(keysym) = wanted.keysym {
            codes.push(self.types(keysym, layout)?);
        }
        Some(codes)
    }

    fn holds_down(&self, modifier: u32) -> Option<u32> {
        let mut keys = self.keys.iter();
        let found = keys.find(|(_, key)| key.part_of(modifier) == Some(modifier));
        found.map(|(code, _)| *code)
    }

    fn types(&self, keysym: u32, layout: usize) -> Option<u32> {
        let here = |laid: &Laid| {
            let found = laid.iter().find(|(_, (given, _))| *given == keysym);
            found.map(|(code, _)| *code)
        };
        let active = self.layouts.get(layout).and_then(here);
        let letter = char::from_u32(keysym).filter(char::is_ascii_lowercase);
        active
            .or_else(|| self.layouts.iter().find_map(here))
            .or_else(|| letter.and_then(|_| us_place(keysym)))
    }

    fn refuses(&self, chord: Chord) -> Option<Why> {
        if chord == LOCK_KEY {
            return None;
        }
        if !self.gives(chord.keysym) && us_place(chord.keysym).is_none() {
            return Some(Why::Missing);
        }
        if !self.gives_at_once(chord.modifiers, chord.modifiers) {
            return Some(Why::Modifier);
        }
        if self.is_the_console_s(chord) {
            return Some(Why::Console);
        }
        self.has_the_place_of_another(chord).then_some(Why::Taken)
    }

    fn is_the_console_s(&self, chord: Chord) -> bool {
        let parts = |codes: [u32; 2]| -> BTreeSet<u32> {
            let keys = codes.iter().filter_map(|code| self.keys.get(code));
            keys.filter_map(|key| key.part_of(chord.modifiers))
                .filter(|part| *part != 0)
                .collect()
        };
        let (ctrls, alts) = (parts(escape::CTRLS), parts(escape::ALTS));
        let both = ctrls.iter().any(|ctrl| alts.iter().any(|alt| alt != ctrl));
        let mut codes = self.keys.keys();
        both && codes.any(|code| escape::does(*code).is_some() && self.is(*code, chord.keysym))
    }

    fn has_the_place_of_another(&self, chord: Chord) -> bool {
        let of_life = [EMERGENCY, RESTART].map(|own| (own.keysym, own.modifiers));
        let mut others = of_life.into_iter().chain(SAFE_MODE_KEYS);
        others.any(|(other, modifiers)| {
            let mut codes = self.keys.keys();
            self.gives_at_once(chord.modifiers, modifiers)
                && codes.any(|code| self.is(*code, chord.keysym) && self.is(*code, other))
        })
    }

    fn gives_at_once(&self, one: u32, other: u32) -> bool {
        let parts = self.keys.values();
        let parts = parts.filter_map(|key| Some((key.part_of(one)?, key.part_of(other)?)));
        let all = parts.fold((0, 0), |all, part| (all.0 | part.0, all.1 | part.1));
        all == (one, other)
    }

    fn restarts_instead(&self) -> Option<u32> {
        let locks = |code| self.is(code, LOCK_KEY.keysym);
        let mut codes = self.keys.keys();
        if codes.any(|code| self.is(*code, RESTART.keysym) && !locks(*code)) {
            return None;
        }
        FROM_US_R_TO_P.into_iter().find(|code| !locks(*code))
    }
}

impl Key {
    fn part_of(&self, modifiers: u32) -> Option<u32> {
        let part = match modifiers {
            LIFE => self.of_life,
            _ if self.always == self.ever => self.ever,
            _ => return None,
        };
        (part & !modifiers == 0).then_some(part)
    }
}

fn layout_of(keymap: &xkb::Keymap, layout: u32) -> Laid {
    let codes = keymap.min_keycode().raw()..=keymap.max_keycode().raw();
    codes
        .filter_map(|raw| {
            let code = raw.checked_sub(KEYCODES)?;
            let keycode = Keycode::new(raw);
            let keysym = keymap
                .key_get_syms_by_level(keycode, layout, 0)
                .first()
                .map_or(0, |keysym| keysym.raw());
            let mut state = xkb::State::new(keymap);
            state.update_mask(0, 0, 0, 0, 0, layout);
            state.update_key(keycode, xkb::KeyDirection::Down);
            let modifiers = MODIFIERS
                .iter()
                .filter(|(name, _)| state.mod_name_is_active(*name, xkb::STATE_MODS_DEPRESSED))
                .fold(0, |all, (_, bit)| all | bit);
            ((keysym, modifiers) != (0, 0)).then_some((code, (keysym, modifiers)))
        })
        .collect()
}

fn us_place(keysym: u32) -> Option<u32> {
    if keysym == RETURN {
        return Some(US_RETURN);
    }
    let typed = char::from_u32(keysym)?;
    US_ROWS.iter().find_map(|(first, row)| {
        (*first..)
            .zip(row.chars())
            .find(|(_, letter)| *letter == typed)
            .map(|(code, _)| code)
    })
}

impl Server {
    pub(crate) fn lock_key_is(&mut self, named: Option<Chord>) {
        if self.hands.grip.named != named {
            self.hands.grip.named = named;
            self.hands.grip.finds_the_lock_key();
        }
    }

    pub(crate) fn lock_key(&mut self) -> LockKey {
        if self.hands.grip.named.is_some() {
            self.learns_the_board();
        }
        self.hands.grip.lock_key
    }

    pub(super) fn gripped(&mut self, device: DeviceId, code: u32, down: bool) -> bool {
        if !down {
            return self.hands.grip.releases(device, code);
        }
        self.learns_the_board();
        if !self.hands.grip.presses(device, code) {
            return self.hands.grip.taken.contains(&(device, code));
        }
        let own = self.hands.grip.own(code).filter(|own| match own {
            Bound::Emergency => !self.locked() || self.lock_is_kept(),
            Bound::Lock => self.lock_key_counts(),
            _ => !self.locked(),
        });
        if let Some(own) = own {
            self.hands.grip.taken.insert((device, code));
            self.carry(own);
        }
        own.is_some()
    }

    pub(super) fn codes_of(&mut self, wanted: Keys) -> Option<Vec<u32>> {
        self.learns_the_board();
        let layout = usize::try_from(self.layout().0).ok()?;
        self.hands.grip.board.as_ref()?.codes(wanted, layout)
    }

    fn learns_the_board(&mut self) {
        if self.hands.grip.board.is_none() {
            let keymap = self.keymap();
            self.hands.grip.board = Some(keymap.and_then(Board::read).unwrap_or_else(Board::plain));
            self.hands.grip.finds_the_lock_key();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escape::EscapeKeys;

    const L: u32 = 38;
    const N: u32 = 49;
    const Q: u32 = 16;
    const R: u32 = 19;
    const BACKSPACE: u32 = 14;
    const ALTGR: u32 = 100;
    const LEFT: [u32; 3] = [29, 56, 42];
    const RIGHT: [u32; 3] = [97, 100, 54];
    const ONE: DeviceId = DeviceId(1);
    const PAUSE: u32 = 0xff13;

    fn board(layout: &str, options: Option<&str>) -> Board {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "",
            "",
            layout,
            "",
            options.map(str::to_string),
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .unwrap();
        Board::read(keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)).unwrap()
    }

    fn key(text: &str) -> Chord {
        bach_config::wm::chord(text).unwrap()
    }

    fn gripping(board: Board, named: Chord) -> Grip {
        let mut grip = Grip {
            board: Some(board),
            named: Some(named),
            ..Grip::default()
        };
        grip.finds_the_lock_key();
        grip
    }

    fn locking(layout: &str, options: Option<&str>) -> Grip {
        gripping(board(layout, options), LOCK_KEY)
    }

    impl Grip {
        fn presses_all(&mut self, codes: &[u32]) -> Option<Bound> {
            for code in codes {
                assert!(self.presses(ONE, *code));
            }
            self.own(*codes.last()?)
        }

        fn chord(&mut self, held: &[u32], code: u32) -> Option<Bound> {
            let all: Vec<u32> = held.iter().copied().chain([code]).collect();
            let own = self.presses_all(&all);
            for code in all.iter().rev() {
                self.releases(ONE, *code);
            }
            assert!(self.held.is_empty());
            own
        }

        fn unusable(&self) -> Option<String> {
            self.lock_key.unusable.map(|key| key.to_string())
        }
    }

    #[test]
    fn the_lock_key_needs_exactly_its_modifiers_from_either_side_of_the_keyboard() {
        for board in [board("us", None), Board::plain()] {
            let mut grip = gripping(board, LOCK_KEY);
            for held in [&LEFT[..], &RIGHT, &[29, 100, 54, 30], &[42, 29, 56]] {
                assert_eq!(grip.chord(held, L), Some(Bound::Lock), "{held:?}");
            }
            assert_eq!(grip.chord(&LEFT, R), Some(Bound::Restart));
            assert_eq!(grip.chord(&LEFT, US_RETURN), Some(Bound::Emergency));
            assert_eq!(grip.chord(&LEFT, L + 1), None);
            for held in [&[29, 56][..], &[29, 42], &[56, 42], &[29, 56, 42, 125], &[]] {
                assert_eq!(grip.chord(held, L), None, "{held:?}");
            }
        }
    }

    #[test]
    fn a_letter_counts_in_every_layout_of_the_settings() {
        let mut both = locking("us,us(dvorak)", None);
        assert_eq!(both.chord(&LEFT, L), Some(Bound::Lock));
        let keys = &both.board.as_ref().unwrap().keys;
        let place = keys
            .iter()
            .find(|(code, key)| **code != L && key.keysyms.contains(&LOCK_KEY.keysym))
            .map(|(code, _)| *code)
            .unwrap();
        assert_eq!(both.chord(&LEFT, place), Some(Bound::Lock));
        let mut alone = locking("us(dvorak)", None);
        assert_eq!(alone.chord(&LEFT, place), Some(Bound::Lock));
        assert_eq!(alone.chord(&LEFT, L), None);
        for layouts in ["us,ru,il", "ru,us", "il,us"] {
            let mut grip = locking(layouts, None);
            assert_eq!(grip.chord(&LEFT, L), Some(Bound::Lock), "{layouts}");
        }
    }

    #[test]
    fn a_named_key_at_the_place_of_another_of_bach_s_keys_is_not_used() {
        for (layouts, named, places) in [
            (
                "us,us(dvorak)",
                "Ctrl+Alt+Shift+p",
                vec![(R, Bound::Restart)],
            ),
            ("us,fr", "Super+Shift+a", vec![]),
            ("fr,us", "Super+Shift+a", vec![]),
        ] {
            let mut grip = gripping(board(layouts, None), key(named));
            assert_eq!(grip.lock_key.used, Some(LOCK_KEY), "{layouts}");
            assert_eq!(
                grip.unusable().unwrap(),
                format!(
                    "`{}`, which the settings name, has the place of another of Bach's keys on this keyboard",
                    key(named)
                )
            );
            for (code, own) in places {
                assert_eq!(grip.chord(&LEFT, code), Some(own), "{layouts}");
            }
            for code in [Q, 30] {
                assert_eq!(grip.chord(&[125, 42], code), None, "{layouts}");
            }
            assert_eq!(grip.chord(&LEFT, L), Some(Bound::Lock), "{layouts}");
        }
        for (layouts, named) in [("us,fr", "Super+a"), ("us", "Super+Shift+a")] {
            let grip = gripping(board(layouts, None), key(named));
            assert_eq!(grip.unusable(), None, "{layouts} {named}");
        }
        let mut bepo = locking("us,fr(bepo)", None);
        assert_eq!(bepo.unusable(), None);
        assert_eq!(bepo.chord(&LEFT, L), Some(Bound::Lock));
        assert_eq!(bepo.chord(&LEFT, R), Some(Bound::Restart));
    }

    #[test]
    fn a_named_key_that_the_same_fingers_press_as_another_of_bach_s_keys_is_not_used() {
        let moved = Some("altwin:swap_alt_win,grp:win_switch");
        for (named, code, own) in [
            ("Super+Ctrl+Shift+Return", US_RETURN, Bound::Emergency),
            ("Super+Ctrl+Shift+r", R, Bound::Restart),
        ] {
            let usual = gripping(board("us,ru", None), key(named));
            assert_eq!(usual.unusable(), None, "{named}");
            let mut grip = gripping(board("us,ru", moved), key(named));
            assert_eq!(grip.lock_key.used, Some(LOCK_KEY), "{named}");
            assert!(
                grip.unusable()
                    .unwrap()
                    .contains("has the place of another")
            );
            assert_eq!(grip.chord(&LEFT, code), Some(own), "{named}");
            assert_eq!(grip.chord(&LEFT, L), Some(Bound::Lock), "{named}");
        }
        let mut beside = gripping(board("us,ru", moved), key("Super+Ctrl+Shift+x"));
        assert_eq!(beside.unusable(), None);
        assert_eq!(beside.chord(&LEFT, 45), Some(Bound::Lock));
    }

    #[test]
    fn the_restart_key_keeps_a_place_when_the_lock_key_has_all_of_its_own() {
        let places = |grip: &Grip, keysym| -> Vec<u32> {
            let board = grip.board.as_ref().unwrap();
            let codes = board.keys.keys().copied();
            codes.filter(|code| board.is(*code, keysym)).collect()
        };
        for (layouts, instead) in [
            ("pt(nativo),tr(f)", R),
            ("us(carpalx),lv(ergonomic)", R + 1),
        ] {
            let mut crossed = locking(layouts, None);
            let both = places(&crossed, LOCK_KEY.keysym);
            assert_eq!(both, places(&crossed, RESTART.keysym), "{layouts}");
            for code in both {
                assert_eq!(crossed.chord(&LEFT, code), Some(Bound::Lock), "{layouts}");
            }
            assert_eq!(crossed.chord(&LEFT, instead), Some(Bound::Restart));
            assert_eq!(crossed.chord(&LEFT, instead + 1), None, "{layouts}");
            assert_eq!(crossed.chord(&LEFT[..2], instead), None, "{layouts}");
        }
        for layouts in ["pt(nativo)", "tr(f)", "us,fr(bepo)", "us(dvorak)"] {
            let mut grip = locking(layouts, None);
            let restarts = places(&grip, RESTART.keysym).into_iter();
            let kept: Vec<u32> = restarts
                .filter(|code| grip.chord(&LEFT, *code) == Some(Bound::Restart))
                .collect();
            assert!(!kept.is_empty(), "{layouts}");
            let at_us = grip.chord(&LEFT, R) == Some(Bound::Restart);
            assert_eq!(at_us, kept.contains(&R), "{layouts}");
        }
    }

    #[test]
    fn without_a_latin_letter_the_place_on_a_us_keyboard_counts() {
        for layouts in ["ru", "il", "il,ru"] {
            let board = board(layouts, None);
            assert!(!board.gives(LOCK_KEY.keysym), "{layouts}");
            let mut grip = gripping(board, LOCK_KEY);
            assert_eq!(grip.lock_key.used, Some(LOCK_KEY), "{layouts}");
            for (code, own) in [
                (L, Some(Bound::Lock)),
                (N, None),
                (R, Some(Bound::Restart)),
                (US_RETURN, Some(Bound::Emergency)),
            ] {
                assert_eq!(grip.chord(&LEFT, code), own, "{layouts} {code}");
            }
        }
    }

    #[test]
    fn options_that_switch_the_layout_or_move_a_modifier_take_no_key_from_bach() {
        for option in [
            "grp:alt_shift_toggle",
            "grp:ctrl_shift_toggle",
            "grp:ctrl_alt_toggle",
            "grp:lalt_lshift_toggle",
        ] {
            let mut grip = locking("us,ru", Some(option));
            assert_eq!(grip.chord(&LEFT, L), Some(Bound::Lock), "{option}");
        }
        let mut moved = locking("us", Some("ctrl:nocaps"));
        assert_eq!(moved.chord(&[58, 56, 42], L), Some(Bound::Lock));
        let mut swapped = locking("us", Some("altwin:swap_lalt_lwin"));
        assert_eq!(swapped.chord(&[29, 125, 42], L), Some(Bound::Lock));
        assert_eq!(swapped.chord(&LEFT, L), None);
    }

    #[test]
    fn a_letter_typed_with_alt_gr_does_not_lock_whatever_the_key_is_in_another_layout() {
        for layouts in ["us,pl", "pl,us", "pl"] {
            let mut grip = gripping(board(layouts, None), key("Alt+l"));
            assert_eq!(grip.unusable(), None, "{layouts}");
            assert_eq!(grip.chord(&[ALTGR], L), None, "{layouts}");
            assert_eq!(grip.chord(&[56], L), Some(Bound::Lock), "{layouts}");
        }
        let mut alone = gripping(board("us", None), key("Alt+l"));
        assert_eq!(alone.chord(&[ALTGR], L), Some(Bound::Lock));
        let mut beside = gripping(board("us,pl", None), key("Super+l"));
        assert_eq!(beside.chord(&[125], L), Some(Bound::Lock));
        assert_eq!(beside.chord(&[125, ALTGR], L), None);
    }

    #[test]
    fn a_named_key_whose_modifier_a_layout_lacks_is_not_used() {
        for (layouts, options) in [
            ("us", "lv3:alt_switch"),
            ("us,pl", "grp:lalt_toggle"),
            ("pl,us", "grp:lalt_toggle"),
        ] {
            let mut grip = gripping(board(layouts, Some(options)), key("Alt+l"));
            assert_eq!(grip.lock_key.used, Some(LOCK_KEY), "{layouts} {options}");
            assert_eq!(
                grip.unusable().as_deref(),
                Some(
                    "`Alt+l`, which the settings name, needs a modifier that the keyboard does not have in every layout"
                )
            );
            for alt in [56, ALTGR] {
                assert_eq!(grip.chord(&[alt], L), None, "{layouts} {options}");
            }
            assert_eq!(grip.chord(&RIGHT, L), Some(Bound::Lock), "{layouts}");
        }
    }

    #[test]
    fn a_modifier_that_no_key_gives_any_more_sits_where_a_us_keyboard_has_it() {
        for options in [
            "lv3:alt_switch",
            "grp:lalt_toggle,lv3:ralt_switch",
            "altwin:swap_alt_win,grp:win_switch",
            "altwin:ctrl_alt_win,grp:win_switch",
        ] {
            let mut grip = locking("us,ru", Some(options));
            for (code, own) in [
                (L, Bound::Lock),
                (R, Bound::Restart),
                (US_RETURN, Bound::Emergency),
            ] {
                assert_eq!(grip.chord(&LEFT, code), Some(own), "{options}");
                assert_eq!(grip.chord(&RIGHT, code), Some(own), "{options}");
            }
        }
        let moved = Some("altwin:swap_alt_win,grp:win_switch");
        let mut with_super = gripping(board("us,ru", moved), key("Super+l"));
        assert_eq!(with_super.unusable(), None);
        assert_eq!(with_super.chord(&[56], L), Some(Bound::Lock));
        let plain = board("us", None);
        assert!(plain.keys.values().all(|key| key.of_life == key.ever));
    }

    #[test]
    fn a_key_that_would_stop_bach_or_switch_the_console_is_not_taken_for_the_lock() {
        let on = |options, chord| gripping(board("us", options), key(chord)).lock_key;
        let swapped = Some("altwin:swap_alt_win");
        for (chord, code, does) in [
            ("Super+Ctrl+BackSpace", BACKSPACE, escape::Action::Quit),
            ("Super+Ctrl+Shift+F2", 60, escape::Action::SwitchVt(2)),
        ] {
            let mut console = EscapeKeys::default();
            for held in [29, 56] {
                assert_eq!(console.key(1, held, true), None);
            }
            assert_eq!(console.key(1, code, true), Some(does));
            let plain = on(None, chord);
            assert_eq!((plain.used, plain.unusable), (Some(key(chord)), None));
            let moved = on(swapped, chord);
            assert_eq!(moved.used, Some(LOCK_KEY));
            assert_eq!(
                moved.unusable.unwrap().to_string(),
                format!(
                    "`{}`, which the settings name, stops Bach or switches the console on this keyboard",
                    key(chord)
                )
            );
        }
        for chord in ["Super+BackSpace", "Super+Ctrl+Delete", "Super+Ctrl+l", "F5"] {
            assert_eq!(on(swapped, chord).used, Some(key(chord)), "{chord}");
        }
        assert_eq!(on(Some("altwin:ctrl_alt_win"), "Ctrl+F5").unusable, None);
    }

    #[test]
    fn a_key_that_no_layout_gives_is_known_to_be_missing() {
        let of = |keysym| Chord {
            keysym,
            modifiers: 0,
            with_mod: false,
        };
        let used = |board, keysym| gripping(board, of(keysym)).lock_key.used;
        for keysym in [PAUSE, 0x1008_ff2d] {
            assert_eq!(used(board("us", None), keysym), Some(of(keysym)));
        }
        assert_eq!(used(Board::plain(), PAUSE), Some(LOCK_KEY));
        let us = board("us", None);
        assert!(!us.gives(key("F13").keysym));
        let mut grip = gripping(us, key("F13"));
        assert_eq!(grip.lock_key.used, Some(LOCK_KEY));
        assert_eq!(
            grip.unusable().as_deref(),
            Some("the keyboard has no `F13`, which the settings name")
        );
        grip.named = None;
        grip.finds_the_lock_key();
        assert_eq!(grip.lock_key, LockKey::default());
    }

    #[test]
    fn a_keymap_that_cannot_be_read_leaves_the_usual_places() {
        assert!(Board::read("xkb_keymap { }; nothing".to_string()).is_none());
        for (keysym, code) in [('1', 2), ('0', 11), ('q', 16), ('l', L), ('m', 50)] {
            assert_eq!(us_place(u32::from(keysym)), Some(code));
        }
        assert_eq!(us_place(RETURN), Some(US_RETURN));
        assert_eq!(us_place(PAUSE), None);
        assert_eq!(us_place(u32::from('+')), None);
    }

    #[test]
    fn what_is_held_is_bounded_and_forgotten_with_its_device() {
        let mut grip = Grip::default();
        for device in 0..DEVICES as u64 {
            assert!(grip.presses(DeviceId(device), 1));
        }
        assert!(!grip.presses(DeviceId(DEVICES as u64), 1));
        for code in 2..=KEYS as u32 {
            assert!(grip.presses(DeviceId(0), code));
        }
        assert!(!grip.presses(DeviceId(0), KEYS as u32 + 1));
        assert!(!grip.presses(DeviceId(1), 1), "a repeat is no press");
        grip.taken.insert((DeviceId(0), 1));
        grip.taken.insert((DeviceId(1), 1));
        grip.gone(DeviceId(0));
        assert!(!grip.releases(DeviceId(0), 1));
        assert!(grip.holds_a_key());
        assert!(grip.releases(DeviceId(1), 1));
        assert!(!grip.releases(DeviceId(1), 1));
        assert!(grip.presses(DeviceId(1), 1));
        assert!(grip.holds_a_key());
        grip.let_go();
        assert!(!grip.holds_a_key() && grip.taken.is_empty());
    }
}
