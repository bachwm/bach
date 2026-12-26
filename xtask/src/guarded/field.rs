pub const MOST: usize = 511;
const ESCAPE: u32 = 1;
const BACKSPACE: u32 = 14;
const ENTER: [u32; 2] = [28, 96];
const LETTERS: [(u32, &[u8]); 5] = [
    (2, b"1234567890"),
    (16, b"qwertyuiop"),
    (30, b"asdfghjkl"),
    (44, b"zxcvbnm"),
    (57, b" "),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Letter(u8),
    Enter,
    Escape,
    Backspace,
    Other,
}

impl Key {
    pub fn of(code: u32) -> Key {
        match code {
            ESCAPE => Key::Escape,
            BACKSPACE => Key::Backspace,
            code if ENTER.contains(&code) => Key::Enter,
            code => LETTERS
                .iter()
                .find_map(|(first, letters)| {
                    let place = usize::try_from(code.checked_sub(*first)?).ok()?;
                    letters.get(place).copied().map(Key::Letter)
                })
                .unwrap_or(Key::Other),
        }
    }
}

pub fn keys_of(word: &str) -> Option<Vec<u32>> {
    let key_of = |letter| (1..=57).find(|code| Key::of(*code) == Key::Letter(letter));
    word.bytes().map(key_of).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Nothing,
    Typing,
    Empty,
    Send,
}

#[derive(Debug, Default)]
pub struct Field {
    typed: Vec<u8>,
    void: bool,
    asked: bool,
}

impl Field {
    pub fn new() -> Field {
        Field {
            typed: Vec::with_capacity(MOST),
            ..Field::default()
        }
    }

    pub fn asked(&mut self, asked: bool) {
        self.asked = asked;
    }

    pub fn typed(&self) -> &[u8] {
        &self.typed
    }

    pub fn is_void(&self) -> bool {
        self.void
    }

    pub fn wipes(&mut self) {
        self.typed.fill(0);
        self.typed.clear();
    }

    pub fn pressed(&mut self, key: Key) -> Then {
        match key {
            Key::Letter(_) if self.void => Then::Empty,
            Key::Letter(_) if self.typed.len() == MOST => {
                self.wipes();
                self.void = true;
                Then::Empty
            }
            Key::Letter(letter) => {
                self.typed.push(letter);
                if self.typed.len() == 1 {
                    Then::Typing
                } else {
                    Then::Nothing
                }
            }
            Key::Escape => {
                self.wipes();
                self.void = false;
                Then::Empty
            }
            Key::Enter if self.typed.is_empty() => {
                self.void = false;
                Then::Empty
            }
            Key::Enter if self.asked => {
                self.asked = false;
                Then::Send
            }
            Key::Backspace => {
                if let Some(last) = self.typed.last_mut() {
                    *last = 0;
                }
                self.typed.pop();
                self.left()
            }
            Key::Enter | Key::Other => self.left(),
        }
    }

    fn left(&self) -> Then {
        if self.typed.is_empty() {
            Then::Empty
        } else {
            Then::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(field: &mut Field, word: &str) -> Vec<Then> {
        word.bytes()
            .map(|letter| field.pressed(Key::Letter(letter)))
            .collect()
    }

    #[test]
    fn each_key_of_a_word_is_found_by_its_place_on_the_keyboard() {
        let typed =
            |codes: &[u32]| -> Vec<Key> { codes.iter().map(|code| Key::of(*code)).collect() };
        let letters = |word: &str| -> Vec<Key> { word.bytes().map(Key::Letter).collect() };
        assert_eq!(typed(&[48, 30, 46, 35]), letters("bach"));
        assert_eq!(keys_of("bach"), Some(vec![48, 30, 46, 35]));
        assert_eq!(keys_of("Bach"), None);
        assert_eq!(typed(&[2, 11, 16, 25, 38, 44, 50, 57]), letters("10qplzm "));
        assert_eq!(
            typed(&[1, 14, 28, 96]),
            [Key::Escape, Key::Backspace, Key::Enter, Key::Enter]
        );
        assert!(
            typed(&[0, 12, 15, 26, 29, 39, 42, 51, 58, 194, u32::MAX])
                .iter()
                .all(|key| *key == Key::Other)
        );
    }

    #[test]
    fn enter_sends_what_was_typed_once_and_only_after_the_guard_asked() {
        let mut field = Field::new();
        assert_eq!(types(&mut field, "ab"), [Then::Typing, Then::Nothing]);
        assert_eq!(field.pressed(Key::Enter), Then::Nothing);
        assert_eq!(field.typed(), b"ab");
        field.asked(true);
        assert_eq!(field.pressed(Key::Enter), Then::Send);
        assert_eq!(field.pressed(Key::Enter), Then::Nothing);
        field.wipes();
        field.asked(true);
        for _ in 0..3 {
            assert_eq!(field.pressed(Key::Enter), Then::Empty);
        }
        assert_eq!(types(&mut field, "c"), [Then::Typing]);
        assert_eq!(field.pressed(Key::Enter), Then::Send);
        assert_eq!(field.typed(), b"c");
    }

    #[test]
    fn an_entry_that_is_too_long_is_void_until_enter_or_escape_ends_it() {
        for ends in [Key::Enter, Key::Escape] {
            let mut field = Field::new();
            field.asked(true);
            types(&mut field, &"x".repeat(MOST));
            assert_eq!(field.typed().len(), MOST);
            assert_eq!(types(&mut field, "tail"), [Then::Empty; 4]);
            assert!(field.is_void() && field.typed().is_empty());
            assert_eq!(field.pressed(Key::Backspace), Then::Empty);
            assert!(field.is_void());
            assert_eq!(field.pressed(ends), Then::Empty);
            assert!(!field.is_void() && field.typed().is_empty());
            assert_eq!(types(&mut field, "a"), [Then::Typing]);
            assert_eq!(field.pressed(Key::Enter), Then::Send);
        }
    }

    #[test]
    fn a_key_that_types_nothing_says_only_whether_the_field_is_empty() {
        let mut field = Field::new();
        assert_eq!(field.pressed(Key::Other), Then::Empty);
        assert_eq!(field.pressed(Key::Backspace), Then::Empty);
        types(&mut field, "ab");
        assert_eq!(field.pressed(Key::Other), Then::Nothing);
        assert_eq!(field.pressed(Key::Backspace), Then::Nothing);
        assert_eq!(field.typed(), b"a");
        assert_eq!(field.pressed(Key::Backspace), Then::Empty);
        types(&mut field, "ab");
        assert_eq!(field.pressed(Key::Escape), Then::Empty);
        assert!(field.typed().is_empty());
    }
}
