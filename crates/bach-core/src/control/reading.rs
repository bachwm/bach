use std::iter::Peekable;
use std::ops::Index;
use std::str::Chars;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Yes(bool),
    Number(i64),
    Text(String),
    List(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Index<&str> for Value {
    type Output = Value;

    fn index(&self, name: &str) -> &Value {
        let Value::Object(fields) = self else {
            panic!("no object: {self:?}");
        };
        let found = fields.iter().find(|(known, _)| known == name);
        &found.unwrap_or_else(|| panic!("no {name}: {self:?}")).1
    }
}

impl Index<usize> for Value {
    type Output = Value;

    fn index(&self, at: usize) -> &Value {
        &self.list()[at]
    }
}

impl Value {
    pub fn list(&self) -> &[Value] {
        match self {
            Value::List(items) => items,
            _ => panic!("no list: {self:?}"),
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Value::Text(text) => text,
            _ => panic!("no text: {self:?}"),
        }
    }

    pub fn number(&self) -> Option<i64> {
        match self {
            Value::Number(number) => Some(*number),
            _ => None,
        }
    }
}

pub fn json(text: &str) -> Value {
    let mut letters = text.chars().peekable();
    let read = value(&mut letters);
    space(&mut letters);
    assert_eq!(letters.next(), None, "more after the value: {text}");
    read
}

fn space(letters: &mut Peekable<Chars<'_>>) {
    while letters
        .next_if(|c| matches!(c, ' ' | '\n' | '\r' | '\t'))
        .is_some()
    {}
}

fn value(letters: &mut Peekable<Chars<'_>>) -> Value {
    space(letters);
    match letters.peek().copied() {
        Some('{') => Value::Object(items(letters, '}', |letters| {
            space(letters);
            let name = string(letters);
            space(letters);
            assert_eq!(letters.next(), Some(':'));
            (name, value(letters))
        })),
        Some('[') => Value::List(items(letters, ']', value)),
        Some('"') => Value::Text(string(letters)),
        _ => word(letters),
    }
}

fn items<T>(
    letters: &mut Peekable<Chars<'_>>,
    end: char,
    mut item: impl FnMut(&mut Peekable<Chars<'_>>) -> T,
) -> Vec<T> {
    letters.next();
    space(letters);
    let mut found = Vec::new();
    if letters.next_if_eq(&end).is_some() {
        return found;
    }
    loop {
        found.push(item(letters));
        space(letters);
        match letters.next() {
            Some(',') => {}
            other => {
                assert_eq!(other, Some(end));
                return found;
            }
        }
    }
}

fn word(letters: &mut Peekable<Chars<'_>>) -> Value {
    let mut word = String::new();
    while let Some(letter) = letters.next_if(|c| c.is_ascii_alphanumeric() || *c == '-') {
        word.push(letter);
    }
    match word.as_str() {
        "null" => Value::Null,
        "true" => Value::Yes(true),
        "false" => Value::Yes(false),
        number => {
            let digits = number.strip_prefix('-').unwrap_or(number);
            assert!(digits == "0" || !digits.starts_with('0'), "{number}");
            Value::Number(number.parse().unwrap())
        }
    }
}

fn string(letters: &mut Peekable<Chars<'_>>) -> String {
    assert_eq!(letters.next(), Some('"'));
    let mut text = String::new();
    loop {
        match letters.next().unwrap() {
            '"' => return text,
            '\\' => match letters.next().unwrap() {
                same @ ('"' | '\\' | '/') => text.push(same),
                'n' => text.push('\n'),
                'u' => {
                    let code: String = letters.by_ref().take(4).collect();
                    assert_eq!(code.len(), 4);
                    text.push(char::from_u32(u32::from_str_radix(&code, 16).unwrap()).unwrap());
                }
                other => panic!("an escape this reader does not know: {other}"),
            },
            letter => {
                assert!(letter >= ' ', "a control character is not escaped");
                text.push(letter);
            }
        }
    }
}

#[test]
fn the_reader_of_the_tests_takes_json_and_nothing_else() {
    let read = json("{ \"a\": [1, -2, true, null], \"b\\u000a\": {} }\n");
    assert_eq!(read["a"][1], Value::Number(-2));
    assert_eq!(read["b\n"], Value::Object(Vec::new()));
    for wrong in [
        "", "{", "[1,]", "{\"a\"}", "01", "\"\n\"", "1 2", "[1 2]", "\"\\x\"", "nul",
    ] {
        assert!(std::panic::catch_unwind(|| json(wrong)).is_err(), "{wrong}");
    }
}
