use std::time::Instant;

use bach_kit::keyboard::Keyboard;
use bach_kit::keys::{Goes, Keys, Moves, Pressed};

use crate::page::{Front, Key};

#[derive(Default)]
pub struct Hits {
    pub keyboard: Keyboard,
    mean: Vec<Key>,
    front: Front,
}

impl Hits {
    pub fn hit(&mut self, code: u32, front: Front, now: Instant) -> Vec<Key> {
        self.turns(front);
        let keys = self.keyboard.keys.as_mut();
        self.mean = keys.map_or_else(Vec::new, |keys| read(keys, code, front == Front::Name));
        if !matches!(self.mean.as_slice(), [] | [Key::Press | Key::Escape]) {
            self.keyboard.holds(code, now);
        }
        self.mean.clone()
    }

    pub fn again(&mut self, front: Front, now: Instant) -> Vec<Key> {
        self.turns(front);
        if self.keyboard.again(now) {
            self.mean.clone()
        } else {
            Vec::new()
        }
    }

    fn turns(&mut self, front: Front) {
        if self.front != front {
            self.front = front;
            self.keyboard.stops_repeating();
            self.keyboard.starts_anew();
        }
    }
}

fn read(keys: &mut Keys, code: u32, typing: bool) -> Vec<Key> {
    if keys.is_a_command(code) {
        return Vec::new();
    }
    if !typing {
        keys.starts_anew();
    }
    let mut letters = Vec::new();
    let key = if let Some(goes) = keys.goes(code) {
        Some(match goes {
            Goes::On => Key::Next,
            Goes::Back => Key::Before,
            Goes::Up => Key::Up,
            Goes::Down => Key::Down,
        })
    } else if let Some(moves) = keys.moves(code) {
        match moves {
            Moves::Left => Some(Key::Left),
            Moves::Right => Some(Key::Right),
            Moves::First => typing.then_some(Key::First),
            Moves::Last => typing.then_some(Key::Last),
        }
    } else if keys.is_delete(code) {
        typing.then_some(Key::Erase)
    } else {
        match keys.pressed(code, |letter| letters.push(letter)) {
            Pressed::Enter => Some(Key::Press),
            Pressed::Escape => Some(Key::Escape),
            Pressed::Backspace => typing.then_some(Key::Rub),
            Pressed::Letters if typing => return letters.into_iter().map(Key::Typed).collect(),
            Pressed::Letters => (letters == [' ']).then_some(Key::Press),
            Pressed::Nothing => None,
        }
    };
    key.into_iter().collect()
}

#[cfg(test)]
mod tests;
