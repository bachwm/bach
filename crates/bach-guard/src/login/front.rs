use std::mem;

use bach_secret::{LONGEST, Secret, wiped};

use super::rules::Kind;

const LONGEST_NAME: usize = 255;
const ESCAPE: u8 = 0x1b;
const RUBOUT: &str = "\u{8} \u{8}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Nothing,
    Entry,
    TooLong,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Code {
    #[default]
    None,
    Begun,
    Named,
    Last,
}

pub struct Front {
    kind: Kind,
    entry: Secret,
    letter: [u8; 4],
    parts: usize,
    code: Code,
    too_long: bool,
}

impl Front {
    pub fn new() -> Front {
        Front {
            kind: Kind::Name,
            entry: Secret::empty(),
            letter: [0; 4],
            parts: 0,
            code: Code::None,
            too_long: false,
        }
    }

    pub fn asks(&mut self, kind: Kind) {
        self.kind = kind;
        self.empties();
        self.code = Code::None;
    }

    pub fn entry(&self) -> &[u8] {
        self.entry.bytes()
    }

    pub fn gives(&mut self) -> Secret {
        let entry = mem::replace(&mut self.entry, Secret::empty());
        self.empties();
        entry
    }

    pub fn empties(&mut self) {
        self.entry.wipe();
        self.forgets_the_letter();
        self.too_long = false;
    }

    pub fn takes(&mut self, byte: u8, shows: &mut dyn FnMut(&str)) -> Typed {
        if self.is_in_a_code(byte) {
            return Typed::Nothing;
        }
        match byte {
            b'\r' | b'\n' => {
                self.forgets_the_letter();
                if self.too_long {
                    self.empties();
                    return Typed::TooLong;
                }
                return Typed::Entry;
            }
            0x08 | 0x7f => self.rubs_out(shows),
            0x15 => {
                while !self.entry.bytes().is_empty() {
                    self.rubs_out(shows);
                }
            }
            0..0x20 => {}
            _ => self.takes_a_part(byte, shows),
        }
        Typed::Nothing
    }

    fn is_in_a_code(&mut self, byte: u8) -> bool {
        let (next, is_part) = match (self.code, byte) {
            (_, ESCAPE) => (Code::Begun, true),
            (Code::Begun, b'[') => (Code::Named, true),
            (Code::Begun, b'O') | (Code::Named, b'[') => (Code::Last, true),
            (Code::Named, 0x20..0x40) => (Code::Named, true),
            (Code::Named, 0x40..0x7f) | (Code::Last, 0x20..0x7f) => (Code::None, true),
            _ => (Code::None, false),
        };
        self.code = next;
        is_part
    }

    fn rubs_out(&mut self, shows: &mut dyn FnMut(&str)) {
        self.forgets_the_letter();
        if self.is_shown() && !self.entry.bytes().is_empty() {
            shows(RUBOUT);
        }
        self.entry.loses_the_last_letter();
    }

    fn takes_a_part(&mut self, byte: u8, shows: &mut dyn FnMut(&str)) {
        if !(0x80..0xc0).contains(&byte) {
            self.forgets_the_letter();
        }
        if let Some(room) = self.letter.get_mut(self.parts) {
            *room = byte;
            self.parts += 1;
        }
        let part = self.letter.get(..self.parts).unwrap_or_default();
        let letter = match std::str::from_utf8(part) {
            Ok(text) => text.chars().next(),
            Err(error) if error.error_len().is_none() => return,
            Err(_) => None,
        };
        self.forgets_the_letter();
        if let Some(letter) = letter.filter(|letter| !letter.is_control()) {
            self.adds(letter, shows);
        }
    }

    fn adds(&mut self, letter: char, shows: &mut dyn FnMut(&str)) {
        let most = match self.kind {
            Kind::Name | Kind::Session => LONGEST_NAME,
            Kind::Secret | Kind::Open => LONGEST,
        };
        if self.too_long {
            return;
        }
        if self.entry.bytes().len() + letter.len_utf8() > most || !self.entry.takes(letter) {
            self.entry.wipe();
            self.too_long = true;
        } else if self.is_shown() {
            shows(letter.encode_utf8(&mut [0; 4]));
        }
    }

    fn is_shown(&self) -> bool {
        self.kind != Kind::Secret
    }

    fn forgets_the_letter(&mut self) {
        wiped(&mut self.letter);
        self.parts = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(kind: Kind, bytes: &[u8]) -> (Front, String, Vec<Typed>) {
        let mut front = Front::new();
        front.asks(kind);
        let (mut shown, mut ends) = (String::new(), Vec::new());
        for byte in bytes {
            let end = front.takes(*byte, &mut |text| shown.push_str(text));
            if end != Typed::Nothing {
                ends.push(end);
            }
        }
        (front, shown, ends)
    }

    #[test]
    fn a_name_is_shown_and_a_secret_is_not() {
        let (front, shown, ends) = typed(Kind::Name, "jörg\r".as_bytes());
        assert_eq!((front.entry(), shown.as_str()), ("jörg".as_bytes(), "jörg"));
        assert_eq!(ends, [Typed::Entry]);
        let (front, shown, _) = typed(Kind::Secret, "pä ß\u{7f}s".as_bytes());
        assert_eq!((front.entry(), shown.as_str()), ("pä s".as_bytes(), ""));
        let (front, shown, _) = typed(Kind::Open, "1ю\u{8}2".as_bytes());
        assert_eq!(
            (front.entry(), shown.as_str()),
            (&b"12"[..], "1ю\u{8} \u{8}2")
        );
        let (front, shown, _) = typed(Kind::Name, b"\x7f\x7fab\x15");
        assert_eq!(front.entry(), b"");
        assert_eq!(shown.matches(RUBOUT).count(), 2);
    }

    #[test]
    fn keys_that_type_nothing_change_nothing() {
        for keys in [
            "\u{1b}[A",
            "\u{1b}[[A",
            "\u{1b}OP",
            "\u{1b}[1;5C",
            "\u{1b}[3~",
            "\u{3}\u{1a}\u{1c}\u{4}\t",
            "\u{85}",
        ] {
            let (front, _, ends) = typed(Kind::Secret, format!("a{keys}b").as_bytes());
            assert_eq!(front.entry(), b"ab", "{keys:?}");
            assert!(ends.is_empty(), "{keys:?}");
        }
        let (front, _, _) = typed(Kind::Secret, b"a\xff\xc3b\x80c");
        assert_eq!(front.entry(), b"abc");
    }

    #[test]
    fn an_entry_that_is_too_long_is_refused_as_a_whole() {
        for (kind, most) in [(Kind::Secret, LONGEST), (Kind::Name, LONGEST_NAME)] {
            let whole = [&vec![b'x'; most][..], b"\r"].concat();
            let (front, _, ends) = typed(kind, &whole);
            assert_eq!(
                (front.entry().len(), &ends[..]),
                (most, &[Typed::Entry][..])
            );
            let long = [&vec![b'x'; most + 1][..], b"rest\x7f\rgood\r"].concat();
            let (front, _, ends) = typed(kind, &long);
            assert_eq!(front.entry(), b"good");
            assert_eq!(ends, [Typed::TooLong, Typed::Entry]);
        }
        let last = [&vec![b'x'; LONGEST - 1][..], "я\r".as_bytes()].concat();
        assert_eq!(typed(Kind::Secret, &last).2, [Typed::TooLong]);
    }
}
