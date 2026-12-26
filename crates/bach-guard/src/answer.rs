pub const TEXTS: usize = 8;
pub const LETTERS: usize = 200;
const LONGEST_LINE: usize = 1_024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Unable(String),
    Broken,
}

pub fn shown(text: &str) -> String {
    let plain = text.replace(char::is_control, " ");
    plain.trim().chars().take(LETTERS).collect()
}

#[derive(Debug, Default)]
pub struct Listened {
    line: Vec<u8>,
    texts: usize,
    answer: Option<Answer>,
    broken: bool,
}

impl Listened {
    pub fn hears(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut said = Vec::new();
        for byte in bytes {
            if self.broken {
                break;
            }
            if *byte != b'\n' {
                self.line.push(*byte);
                self.broken = self.line.len() > LONGEST_LINE;
                continue;
            }
            let line = std::mem::take(&mut self.line);
            match String::from_utf8(line) {
                Ok(line) => said.extend(self.hears_a_line(&line)),
                Err(_) => self.broken = true,
            }
        }
        said
    }

    fn hears_a_line(&mut self, line: &str) -> Option<String> {
        let says = line.strip_prefix("says ");
        if self.answer.is_some() || (says.is_some() && self.texts == TEXTS) {
            self.broken = true;
            return None;
        }
        if let Some(text) = says {
            self.texts += 1;
            return Some(shown(text));
        }
        match (line, line.strip_prefix("unable ")) {
            ("yes", _) => self.answer = Some(Answer::Yes),
            ("no", _) => self.answer = Some(Answer::No),
            (_, Some(why)) => self.answer = Some(Answer::Unable(shown(why))),
            _ => self.broken = true,
        }
        None
    }

    pub fn is_broken(&self) -> bool {
        self.broken
    }

    pub fn ended(self, well: bool) -> Answer {
        match self.answer {
            Some(answer) if well && !self.broken && self.line.is_empty() => answer,
            _ => Answer::Broken,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(output: &str, well: bool) -> (Vec<String>, Answer) {
        let mut listened = Listened::default();
        let said = output
            .as_bytes()
            .chunks(3)
            .flat_map(|part| listened.hears(part))
            .collect();
        (said, listened.ended(well))
    }

    #[test]
    fn a_text_is_one_short_line() {
        assert_eq!(shown(" a\nb\u{1b}[1mc\u{85}d\r\n"), "a b [1mc d");
        assert_eq!(shown(&"ü".repeat(500)).chars().count(), LETTERS);
    }

    #[test]
    fn each_answer_is_taken_as_it_was_given() {
        assert_eq!(told("yes\n", true), (vec![], Answer::Yes));
        assert_eq!(told("no\n", true), (vec![], Answer::No));
        assert_eq!(
            told("says one\nsays two\u{7}\nno\n", true),
            (vec!["one".to_string(), "two".to_string()], Answer::No)
        );
        assert_eq!(
            told("unable no such file\n", true).1,
            Answer::Unable("no such file".to_string())
        );
    }

    #[test]
    fn only_one_clean_yes_from_a_checker_that_ended_well_is_a_yes() {
        assert_eq!(told("yes\n", false).1, Answer::Broken);
        for output in [
            "",
            "yes",
            "yes\nyes\n",
            "no\nyes\n",
            "yes\nno\n",
            "yes\n ",
            "yes\n\n",
            "yes\nsays more\n",
            "YES\n",
            " yes\n",
            "yes \n",
            "yes\r\n",
            "garbage\nyes\n",
            "\nyes\n",
            "says\nyes\n",
            &format!("{}yes\n", "says a\n".repeat(TEXTS + 1)),
            &format!("says {}\nyes\n", "x".repeat(LONGEST_LINE)),
        ] {
            assert_eq!(told(output, true).1, Answer::Broken, "{output:?}");
        }
        let mut listened = Listened::default();
        listened.hears(b"says \xff\nyes\n");
        assert_eq!(listened.ended(true), Answer::Broken);
    }
}
