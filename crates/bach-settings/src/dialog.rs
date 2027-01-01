use crate::page::{Does, Key, Spot};

const LONGEST: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    New,
    Rename(String),
    Delete(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub about: About,
    pub text: String,
    pub caret: usize,
    pub refused: Option<String>,
    pub sent: bool,
    pub back: Option<Spot>,
}

impl Dialog {
    pub fn new(about: About, back: Option<Spot>) -> Self {
        let text = match &about {
            About::Rename(name) => name.clone(),
            About::New | About::Delete(_) => String::new(),
        };
        Self {
            about,
            caret: text.chars().count(),
            text,
            refused: None,
            sent: false,
            back,
        }
    }

    pub fn names(&self) -> bool {
        !matches!(self.about, About::Delete(_))
    }

    pub fn first(&self) -> Spot {
        if self.names() { Spot::Name } else { Spot::No }
    }

    pub fn does(&self) -> Option<Does> {
        if self.sent {
            return None;
        }
        let name = Some(self.text.as_str()).filter(|name| !name.trim().is_empty());
        Some(match &self.about {
            About::New => Does::Save(name?.to_owned()),
            About::Rename(from) => {
                let to = name.filter(|name| name != from)?;
                Does::Rename(from.clone(), to.to_owned())
            }
            About::Delete(name) => Does::Delete(name.clone()),
        })
    }

    pub fn before_the_caret(&self) -> &str {
        self.text.get(..self.at(self.caret)).unwrap_or_default()
    }

    fn at(&self, letter: usize) -> usize {
        let mut starts = self.text.char_indices().map(|(at, _)| at);
        starts.nth(letter).unwrap_or(self.text.len())
    }

    fn takes_out(&mut self, letter: usize) {
        let at = self.at(letter);
        if at < self.text.len() {
            self.text.remove(at);
            self.refused = None;
        }
    }

    pub fn edits(&mut self, key: Key) -> bool {
        let count = self.text.chars().count();
        match key {
            Key::Typed(_) | Key::Rub | Key::Erase if self.sent => {}
            Key::Typed(letter) if count < LONGEST => {
                self.text.insert(self.at(self.caret), letter);
                self.caret += 1;
                self.refused = None;
            }
            Key::Typed(_) => {}
            Key::Rub => {
                if let Some(before) = self.caret.checked_sub(1) {
                    self.takes_out(before);
                    self.caret = before;
                }
            }
            Key::Erase => self.takes_out(self.caret),
            Key::Left | Key::Right => {
                self.caret = if (key == Key::Left) == bach_kit::look::runs_leftwards(&self.text) {
                    (self.caret + 1).min(count)
                } else {
                    self.caret.saturating_sub(1)
                };
            }
            Key::First => self.caret = 0,
            Key::Last => self.caret = count,
            Key::Next | Key::Before | Key::Up | Key::Down | Key::Press | Key::Escape => {
                return false;
            }
        }
        true
    }
}
