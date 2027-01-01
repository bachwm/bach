use std::time::{Duration, Instant};

use bach_kit::keys::{Goes, Keys, Pressed, Stands};

#[derive(Clone, Copy)]
pub struct Repeats {
    pub after: Duration,
    pub every: Duration,
}

struct Held {
    code: u32,
    again: Instant,
    every: Duration,
}

#[derive(Default)]
pub struct Board {
    keys: Option<Keys>,
    repeats: Option<Repeats>,
    held: Option<Held>,
}

impl Board {
    pub fn has_keys(&mut self, keys: Option<Keys>) {
        self.keys = keys;
        self.stops_repeating();
    }

    pub fn keys_stand(&mut self, stand: [u32; 4]) {
        if let Some(keys) = &mut self.keys {
            keys.stand(stand);
        }
    }

    pub fn stands(&self) -> Option<Stands> {
        self.keys.as_ref().map(Keys::stands)
    }

    pub const fn repeats(&mut self, repeats: Option<Repeats>) {
        self.repeats = repeats;
    }

    pub fn stops_repeating(&mut self) {
        self.held = None;
    }

    pub fn is_let_go(&mut self, code: u32) {
        self.held.take_if(|held| held.code == code);
    }

    pub fn pressed(&mut self, code: u32, takes: impl FnMut(char)) -> Pressed {
        self.stops_repeating();
        let keys = self.keys.as_mut();
        keys.map_or(Pressed::Nothing, |keys| keys.pressed(code, takes))
    }

    pub fn goes(&self, code: u32) -> Option<Goes> {
        self.keys.as_ref().and_then(|keys| keys.goes(code))
    }

    pub fn holds(&mut self, code: u32, now: Instant) {
        self.held = self.repeats.map(|repeats| Held {
            code,
            again: now + repeats.after,
            every: repeats.every,
        });
    }

    pub fn again_at(&self) -> Option<Instant> {
        self.held.as_ref().map(|held| held.again)
    }

    pub fn is_pressed_again(&mut self, now: Instant) -> bool {
        let held = self.held.as_mut().filter(|held| now >= held.again);
        let again = held.is_some();
        if let Some(held) = held {
            held.again = now + held.every;
        }
        again
    }

    pub fn starts_anew(&mut self) {
        if let Some(keys) = &mut self.keys {
            keys.starts_anew();
        }
    }

    pub fn is_composing(&self) -> bool {
        self.keys.as_ref().is_some_and(Keys::is_composing)
    }
}
