use std::ffi::{OsStr, OsString};
use std::os::fd::OwnedFd;

use rustix::io::Errno;
use xkbcommon::xkb::compose::{self, Status, Table};
use xkbcommon::xkb::{self, Keycode, Keymap, Keysym, State, keysyms};
use zeroize::Zeroize;

pub mod trying;

const LARGEST: usize = 4 << 20;
const EVDEV: u32 = 8;
const LONGEST_NAME: usize = 24;
const TONGUES: [(&str, &str); 52] = [
    ("Albanian", "sq"),
    ("Arabic", "ar"),
    ("Armenian", "hy"),
    ("Azerbaijani", "az"),
    ("Bangla", "bn"),
    ("Belarusian", "by"),
    ("Belgian", "be"),
    ("Bosnian", "bs"),
    ("Bulgarian", "bg"),
    ("Chinese", "zh"),
    ("Croatian", "hr"),
    ("Czech", "cs"),
    ("Danish", "da"),
    ("Dutch", "nl"),
    ("English", "en"),
    ("Estonian", "et"),
    ("Faroese", "fo"),
    ("Finnish", "fi"),
    ("French", "fr"),
    ("Georgian", "ka"),
    ("German", "de"),
    ("Greek", "el"),
    ("Hebrew", "he"),
    ("Hungarian", "hu"),
    ("Icelandic", "is"),
    ("Indian", "hi"),
    ("Irish", "ga"),
    ("Italian", "it"),
    ("Japanese", "ja"),
    ("Kazakh", "kk"),
    ("Khmer", "km"),
    ("Korean", "ko"),
    ("Kyrgyz", "ky"),
    ("Latvian", "lv"),
    ("Lithuanian", "lt"),
    ("Macedonian", "mk"),
    ("Mongolian", "mn"),
    ("Norwegian", "no"),
    ("Persian", "fa"),
    ("Polish", "pl"),
    ("Portuguese", "pt"),
    ("Romanian", "ro"),
    ("Russian", "ru"),
    ("Serbian", "sr"),
    ("Slovak", "sk"),
    ("Slovenian", "sl"),
    ("Spanish", "es"),
    ("Swedish", "sv"),
    ("Thai", "th"),
    ("Turkish", "tr"),
    ("Ukrainian", "uk"),
    ("Vietnamese", "vi"),
];

pub struct Keys {
    state: State,
    compose: Option<compose::State>,
    layouts: Vec<String>,
    keypad_off: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Enter,
    Escape,
    Backspace,
    Letters,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    On,
    Back,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    Left,
    Right,
    First,
    Last,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stands {
    pub layout: String,
    pub caps_lock: bool,
    pub keypad_off: bool,
}

pub(crate) fn handed(from: &OwnedFd, size: u32) -> Option<String> {
    let size = usize::try_from(size).ok().filter(|size| *size <= LARGEST)?;
    let mut bytes = vec![0; size];
    let mut filled = 0;
    while let Some(room) = bytes.get_mut(filled..).filter(|room| !room.is_empty()) {
        match rustix::io::pread(from, room, filled as u64) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(Errno::INTR) => {}
            Err(_) => return None,
        }
    }
    let end = bytes.iter().position(|byte| *byte == 0);
    bytes.truncate(end.unwrap_or(filled));
    String::from_utf8(bytes).ok()
}

impl Keys {
    pub fn read(keymap: String, locale: &OsStr) -> Option<Self> {
        Self::with(keymap, |context| {
            Table::new_from_locale(context, locale, compose::COMPILE_NO_FLAGS).ok()
        })
    }

    fn with(keymap: String, table: impl FnOnce(&xkb::Context) -> Option<Table>) -> Option<Self> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = Keymap::new_from_string(
            &context,
            keymap,
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )?;
        let compose =
            table(&context).map(|table| compose::State::new(&table, compose::STATE_NO_FLAGS));
        let names = (0..keymap.num_layouts()).map(|layout| keymap.layout_get_name(layout));
        Some(Self {
            layouts: labels(names.map(str::to_string).collect()),
            compose,
            state: State::new(&keymap),
            keypad_off: false,
        })
    }

    pub fn stand(&mut self, [depressed, latched, locked, layout]: [u32; 4]) {
        self.state
            .update_mask(depressed, latched, locked, 0, 0, layout);
        if self.is_on(xkb::MOD_NAME_NUM) {
            self.keypad_off = false;
        }
    }

    pub fn starts_anew(&mut self) {
        if let Some(compose) = &mut self.compose {
            compose.reset();
        }
    }

    pub fn is_composing(&self) -> bool {
        self.compose
            .as_ref()
            .is_some_and(|compose| compose.status() == Status::Composing)
    }

    pub fn stands(&self) -> Stands {
        let layout = self.state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE);
        let layout = usize::try_from(layout).ok();
        Stands {
            layout: layout
                .and_then(|layout| self.layouts.get(layout))
                .cloned()
                .unwrap_or_default(),
            caps_lock: self.is_on(xkb::MOD_NAME_CAPS),
            keypad_off: self.keypad_off,
        }
    }

    pub fn pressed(&mut self, code: u32, mut takes: impl FnMut(char)) -> Pressed {
        let is_a_command = self.is_a_command(code);
        let code = Keycode::new(code.saturating_add(EVDEV));
        let key = self.state.key_get_one_sym(code);
        let pressed = match key.raw() {
            keysyms::KEY_Return | keysyms::KEY_KP_Enter | keysyms::KEY_ISO_Enter => {
                return Pressed::Enter;
            }
            keysyms::KEY_Escape => Pressed::Escape,
            keysyms::KEY_BackSpace => Pressed::Backspace,
            _ if is_a_command => return Pressed::Nothing,
            _ => return self.typed(code, key, &mut takes),
        };
        let stopped = self.is_composing();
        self.starts_anew();
        if stopped && pressed == Pressed::Backspace {
            return Pressed::Nothing;
        }
        pressed
    }

    pub fn goes(&self, code: u32) -> Option<Goes> {
        let code = Keycode::new(code.saturating_add(EVDEV));
        match self.state.key_get_one_sym(code).raw() {
            keysyms::KEY_Tab => Some(Goes::On),
            keysyms::KEY_ISO_Left_Tab => Some(Goes::Back),
            keysyms::KEY_Up | keysyms::KEY_KP_Up => Some(Goes::Up),
            keysyms::KEY_Down | keysyms::KEY_KP_Down => Some(Goes::Down),
            _ => None,
        }
    }

    pub fn moves(&self, code: u32) -> Option<Moves> {
        let code = Keycode::new(code.saturating_add(EVDEV));
        match self.state.key_get_one_sym(code).raw() {
            keysyms::KEY_Left | keysyms::KEY_KP_Left => Some(Moves::Left),
            keysyms::KEY_Right | keysyms::KEY_KP_Right => Some(Moves::Right),
            keysyms::KEY_Home | keysyms::KEY_KP_Home => Some(Moves::First),
            keysyms::KEY_End | keysyms::KEY_KP_End => Some(Moves::Last),
            _ => None,
        }
    }

    pub fn latin(&self, code: u32) -> Option<char> {
        let code = Keycode::new(code.saturating_add(EVDEV));
        let keymap = self.state.get_keymap();
        (0..keymap.num_layouts()).find_map(|layout| {
            let keys = keymap.key_get_syms_by_level(code, layout, 0);
            let letter = keys.first()?.key_char()?;
            letter.is_ascii_graphic().then_some(letter)
        })
    }

    pub fn is_with_ctrl(&self, code: u32) -> bool {
        let code = Keycode::new(code.saturating_add(EVDEV));
        self.commands(code, xkb::MOD_NAME_CTRL)
    }

    pub fn is_a_command(&self, code: u32) -> bool {
        let code = Keycode::new(code.saturating_add(EVDEV));
        let commands = [xkb::MOD_NAME_CTRL, xkb::MOD_NAME_ALT, xkb::MOD_NAME_LOGO];
        commands.iter().any(|name| self.commands(code, name))
    }

    pub fn is_with_shift(&self) -> bool {
        self.is_on(xkb::MOD_NAME_SHIFT)
    }

    pub fn is_delete(&self, code: u32) -> bool {
        let code = Keycode::new(code.saturating_add(EVDEV));
        let key = self.state.key_get_one_sym(code).raw();
        matches!(key, keysyms::KEY_Delete | keysyms::KEY_KP_Delete)
    }

    fn typed(&mut self, code: Keycode, key: Keysym, takes: &mut impl FnMut(char)) -> Pressed {
        if let Some(compose) = &mut self.compose
            && key != Keysym::NoSymbol
            && !key.is_modifier_key()
        {
            compose.feed(key);
            match compose.status() {
                Status::Nothing => {}
                Status::Composing | Status::Cancelled => return Pressed::Nothing,
                Status::Composed => {
                    let mut composed = compose.utf8().unwrap_or_default();
                    let typed = taken(composed.chars(), takes);
                    composed.zeroize();
                    compose.reset();
                    return typed;
                }
            }
        }
        let single = char::from_u32(self.state.key_get_utf32(code));
        let single = single.filter(|letter| *letter != '\0');
        if single.is_none() && key.is_keypad_key() && !self.is_on(xkb::MOD_NAME_NUM) {
            self.keypad_off = true;
        }
        match single {
            Some(letter) => taken([letter].into_iter(), takes),
            None => {
                let several = self.state.key_get_syms(code);
                taken(several.iter().filter_map(|key| key.key_char()), takes)
            }
        }
    }

    fn commands(&self, code: Keycode, name: &str) -> bool {
        let index = self.state.get_keymap().mod_get_index(name);
        index != xkb::MOD_INVALID
            && self.is_on(name)
            && !self.state.mod_index_is_consumed(code, index)
    }

    fn is_on(&self, name: &str) -> bool {
        self.state
            .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE)
    }
}

fn taken(letters: impl Iterator<Item = char>, takes: &mut impl FnMut(char)) -> Pressed {
    let mut pressed = Pressed::Nothing;
    for letter in letters.filter(|letter| !letter.is_control()) {
        takes(letter);
        pressed = Pressed::Letters;
    }
    pressed
}

pub(crate) fn locale(named: impl Fn(&str) -> Option<OsString>) -> OsString {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(named)
        .find(|named| !named.is_empty())
        .unwrap_or_else(|| OsString::from("C"))
}

fn labels(names: Vec<String>) -> Vec<String> {
    let short: Vec<String> = names.iter().map(|name| code(name)).collect();
    names
        .into_iter()
        .zip(&short)
        .map(|(name, code)| {
            if short.iter().filter(|other| *other == code).count() > 1 {
                name.chars().take(LONGEST_NAME).collect()
            } else {
                code.clone()
            }
        })
        .collect()
}

fn code(name: &str) -> String {
    let tongue = name.split([' ', '(', ',']).next().unwrap_or_default();
    TONGUES
        .iter()
        .find(|(known, _)| *known == tongue)
        .map_or_else(
            || {
                tongue
                    .chars()
                    .take(3)
                    .flat_map(char::to_lowercase)
                    .collect()
            },
            |(_, code)| (*code).to_string(),
        )
}

#[cfg(test)]
mod tests {
    use rustix::fs::{MemfdFlags, memfd_create};

    use super::trying::{KEY_A, KEY_BACKSPACE, KEY_E, KEY_ENTER, KEY_QUOTE, KEY_SHIFT, keymap};
    use super::*;

    const SHIFT: u32 = 1;
    const CAPS: u32 = 2;
    const CTRL: u32 = 4;
    const ALT: u32 = 8;
    const NUM: u32 = 16;
    const SUPER: u32 = 64;
    const LEVEL_THREE: u32 = 128;
    const KEY_ESCAPE: u32 = 1;
    const KEY_TAB: u32 = 15;
    const KEY_SPACE: u32 = 57;
    const KEY_F1: u32 = 59;
    const KEYPAD_7: u32 = 71;
    const KEYPAD_DOT: u32 = 83;
    const KEYPAD_ENTER: u32 = 96;
    const KEY_HOME: u32 = 102;
    const KEY_LEFT: u32 = 105;
    const KEY_RIGHT: u32 = 106;
    const KEY_END: u32 = 107;
    const KEY_DELETE: u32 = 111;

    fn keys(layouts: &str, variants: &str, options: &str) -> Keys {
        super::trying::keys(layouts, variants, options).unwrap()
    }

    fn types(keys: &mut Keys, codes: &[u32]) -> (String, Pressed) {
        let mut typed = String::new();
        let mut last = Pressed::Nothing;
        for code in codes {
            last = keys.pressed(*code, |letter| typed.push(letter));
        }
        (typed, last)
    }

    #[test]
    fn a_key_types_the_letter_of_the_layout_that_is_on() {
        let mut keys = keys("us,ru,il,de", ",,,", "");
        let layouts = [("en", "a"), ("ru", "ф"), ("he", "ש"), ("de", "a")];
        for (number, (name, letter)) in (0..).zip(layouts) {
            keys.stand([0, 0, 0, number]);
            assert_eq!(keys.stands().layout, name);
            assert_eq!(
                types(&mut keys, &[KEY_A]),
                (letter.to_string(), Pressed::Letters)
            );
        }
        keys.stand([SHIFT, 0, 0, 1]);
        assert_eq!(types(&mut keys, &[KEY_A]).0, "Ф");
        keys.stand([0, 0, CAPS, 0]);
        assert_eq!(types(&mut keys, &[KEY_A]).0, "A");
        assert!(keys.stands().caps_lock);
        keys.stand([LEVEL_THREE, 0, 0, 3]);
        assert_eq!(types(&mut keys, &[KEY_E]).0, "€");
        assert!(!keys.stands().caps_lock);
    }

    #[test]
    fn a_key_with_ctrl_is_told_from_one_without_in_every_layout() {
        let mut keys = keys("us,ru", ",", "");
        for layout in 0..2 {
            for (held, with) in [(0, false), (CTRL, true), (CTRL | SHIFT, true), (ALT, false)] {
                keys.stand([held, 0, 0, layout]);
                assert_eq!(keys.is_with_ctrl(KEY_A), with, "{held} {layout}");
            }
        }
    }

    #[test]
    fn shift_and_the_keys_that_delete_are_known_in_every_layout() {
        let mut keys = keys("us,ru", ",", "");
        for layout in 0..2 {
            for (held, with) in [(0, false), (SHIFT, true), (CTRL, false)] {
                keys.stand([held, 0, 0, layout]);
                assert_eq!(keys.is_with_shift(), with, "{layout} {held}");
                assert!(keys.is_delete(KEY_DELETE));
                assert!(!keys.is_delete(KEY_A) && !keys.is_delete(u32::MAX));
            }
            keys.stand([0, 0, 0, layout]);
            assert!(keys.is_delete(KEYPAD_DOT));
        }
        keys.stand([0, 0, NUM, 0]);
        assert!(!keys.is_delete(KEYPAD_DOT));
    }

    #[test]
    fn keys_that_move_and_commands_are_known_in_every_layout() {
        let mut keys = keys("us,ru", ",", "");
        for layout in 0..2 {
            for (held, command) in [(0, false), (CTRL, true), (ALT, true), (SUPER, true)] {
                keys.stand([held, 0, 0, layout]);
                for (code, moves) in [
                    (KEY_LEFT, Some(Moves::Left)),
                    (KEY_RIGHT, Some(Moves::Right)),
                    (KEY_HOME, Some(Moves::First)),
                    (KEY_END, Some(Moves::Last)),
                    (KEY_A, None),
                    (u32::MAX, None),
                ] {
                    assert_eq!(keys.moves(code), moves, "{code}");
                    assert_eq!(keys.is_a_command(code), command, "{code} {held}");
                }
            }
        }
    }

    #[test]
    fn a_key_has_the_latin_letter_of_the_first_layout_with_one_whichever_is_on() {
        let mut keys = keys("ru,il,us", ",,", "");
        for layout in 0..3 {
            keys.stand([SHIFT, 0, 0, layout]);
            assert_eq!(keys.latin(KEY_A), Some('a'));
            assert_eq!(keys.latin(KEY_F1), None);
            assert_eq!(keys.latin(u32::MAX), None);
        }
        assert_eq!(super::tests::keys("ru", "", "").latin(KEY_A), None);
    }

    #[test]
    fn a_key_that_only_changes_something_or_is_a_command_types_nothing() {
        let mut keys = keys("us", "", "");
        let nothing = (String::new(), Pressed::Nothing);
        for code in [KEY_SHIFT, KEY_F1, KEY_LEFT, KEY_TAB, 0, 700, u32::MAX] {
            assert_eq!(types(&mut keys, &[code]), nothing, "{code}");
        }
        for held in [CTRL, ALT, SUPER, CTRL | SHIFT] {
            keys.stand([held, 0, 0, 0]);
            assert_eq!(types(&mut keys, &[KEY_A]), nothing, "{held}");
        }
        for held in [0, SHIFT, CTRL] {
            keys.stand([held, 0, 0, 0]);
            for (code, key) in [
                (KEY_ENTER, Pressed::Enter),
                (KEYPAD_ENTER, Pressed::Enter),
                (KEY_ESCAPE, Pressed::Escape),
                (KEY_BACKSPACE, Pressed::Backspace),
            ] {
                assert_eq!(types(&mut keys, &[code]), (String::new(), key), "{held}");
            }
        }
    }

    #[test]
    fn a_keypad_without_num_lock_types_nothing_and_that_is_told() {
        let mut keys = keys("us", "", "");
        assert!(!keys.stands().keypad_off);
        assert_eq!(types(&mut keys, &[KEYPAD_7]).1, Pressed::Nothing);
        assert!(keys.stands().keypad_off);
        keys.stand([0, 0, 0, 0]);
        assert!(keys.stands().keypad_off);
        keys.stand([0, 0, NUM, 0]);
        assert!(!keys.stands().keypad_off);
        assert_eq!(types(&mut keys, &[KEYPAD_7]).0, "7");
    }

    #[test]
    fn letters_are_put_together_as_in_the_apps() {
        let mut keys = keys("us", "intl", "");
        let dead = KEY_QUOTE;
        assert_eq!(types(&mut keys, &[dead, KEY_E]).0, "é");
        assert_eq!(types(&mut keys, &[dead, KEY_SPACE]).0, "'");
        assert_eq!(types(&mut keys, &[KEY_E]).0, "e");
        let (typed, last) = types(&mut keys, &[dead, KEY_BACKSPACE]);
        assert_eq!((typed.as_str(), last), ("", Pressed::Nothing));
        assert_eq!(types(&mut keys, &[KEY_E]).0, "e");
        let (typed, last) = types(&mut keys, &[dead, KEY_ENTER]);
        assert_eq!((typed.as_str(), last), ("", Pressed::Enter));
        assert_eq!(types(&mut keys, &[KEY_E]).0, "é");
        types(&mut keys, &[dead]);
        keys.starts_anew();
        assert_eq!(types(&mut keys, &[KEY_E]).0, "e");
    }

    #[test]
    fn two_layouts_of_one_language_go_by_their_whole_names() {
        let mut keys = keys("us,us,ru", ",dvorak,", "");
        let names = (0..3).map(|number| {
            keys.stand([0, 0, 0, number]);
            keys.stands().layout
        });
        assert_eq!(
            names.collect::<Vec<_>>(),
            ["English (US)", "English (Dvorak)", "ru"]
        );
        assert_eq!(code("Tamazight (Latin)"), "tam");
        assert_eq!(code(""), "");
    }

    #[test]
    fn a_layout_without_a_name_types_and_goes_by_none() {
        let named = keymap("us,de", "", "").unwrap();
        let names = |line: &str| line.trim_start().starts_with("name[");
        let lines = named.lines();
        let lines = lines.filter(|line| !names(line) || line.contains("German"));
        let nameless = lines.collect::<Vec<_>>().join("\n");
        assert_ne!(nameless, named);
        let mut keys = Keys::with(nameless, |_| None).unwrap();
        assert_eq!(types(&mut keys, &[KEY_A]).0, "a");
        assert_eq!(keys.stands().layout, "");
        keys.stand([0, 0, 0, 1]);
        assert_eq!(keys.stands().layout, "de");
    }

    #[test]
    fn a_keymap_is_taken_as_far_as_it_goes_and_a_broken_one_is_none() {
        let handle = |text: &[u8]| {
            let memory = memfd_create("keymap", MemfdFlags::CLOEXEC).unwrap();
            rustix::io::write(&memory, text).unwrap();
            memory
        };
        let text = |bytes: &[u8], size| handed(&handle(bytes), size);
        assert_eq!(text(b"abc\0\0xyz", 8), Some("abc".to_string()));
        assert_eq!(text(b"abc", 2), Some("ab".to_string()));
        assert_eq!(text(b"abc", 4096), Some("abc".to_string()));
        assert_eq!(text(b"abc", u32::MAX), None);
        assert_eq!(text(b"\xff\xfe", 2), None);
        let read = |keymap: &str| Keys::read(keymap.to_string(), OsStr::new("C"));
        assert!(read("xkb_keymap {").is_none());
        assert!(read("").is_none());
        assert!(read(&keymap("us", "", "").unwrap()).is_some());
    }

    #[test]
    fn the_language_is_the_first_that_the_session_names() {
        let names = |given: [&'static str; 3]| {
            locale(move |name| match name {
                "LC_ALL" => Some(given[0].into()),
                "LC_CTYPE" => Some(given[1].into()),
                "LANG" => Some(given[2].into()),
                _ => None,
            })
        };
        assert_eq!(names(["C.UTF-8", "de_DE.UTF-8", "ru_RU.UTF-8"]), "C.UTF-8");
        assert_eq!(names(["", "de_DE.UTF-8", "ru_RU.UTF-8"]), "de_DE.UTF-8");
        assert_eq!(names(["", "", "ru_RU.UTF-8"]), "ru_RU.UTF-8");
        assert_eq!(names(["", "", ""]), "C");
        assert_eq!(locale(|_| None), "C");
    }
}
