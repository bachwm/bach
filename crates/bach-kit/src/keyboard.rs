use std::env;
use std::time::{Duration, Instant};

use wayland_client::WEnum;
use wayland_client::protocol::wl_keyboard::{Event, KeyState, KeymapFormat};

use crate::keys::{Goes, Keys, Pressed, Stands, handed, locale};

const MOST_A_SECOND: u64 = 100;
const LONGEST_DELAY: u64 = 10_000;

#[derive(Default)]
pub struct Keyboard {
    pub keys: Option<Keys>,
    repeats: Option<Repeats>,
    held: Option<(u32, Instant)>,
}

#[derive(Clone, Copy)]
struct Repeats {
    after: Duration,
    every: Duration,
}

impl Keyboard {
    pub fn hears(&mut self, event: Event) -> Option<u32> {
        match event {
            Event::Keymap { format, fd, size } => {
                let known = format == WEnum::Value(KeymapFormat::XkbV1);
                let keymap = handed(&fd, size).filter(|_| known);
                let locale = locale(|name| env::var_os(name));
                self.has_keys(keymap.and_then(|keymap| Keys::read(keymap, &locale)));
            }
            Event::Enter { .. } | Event::Leave { .. } => self.stops_repeating(),
            Event::Key {
                key,
                state: WEnum::Value(KeyState::Pressed),
                ..
            } => {
                self.stops_repeating();
                return Some(key);
            }
            Event::Key {
                key,
                state: WEnum::Value(KeyState::Released),
                ..
            } => self.is_let_go(key),
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(keys) = &mut self.keys {
                    keys.stand([mods_depressed, mods_latched, mods_locked, group]);
                }
            }
            Event::RepeatInfo { rate, delay } => self.repeats(rate, delay),
            _ => {}
        }
        None
    }

    pub fn has_keys(&mut self, keys: Option<Keys>) {
        self.keys = keys;
        self.stops_repeating();
    }

    pub fn repeats(&mut self, rate: i32, delay: i32) {
        let rate = u64::try_from(rate).unwrap_or(0).min(MOST_A_SECOND);
        let delay = u64::try_from(delay).unwrap_or(0).min(LONGEST_DELAY);
        self.repeats = 1_000_u64.checked_div(rate).map(|every| Repeats {
            after: Duration::from_millis(delay),
            every: Duration::from_millis(every),
        });
        if self.repeats.is_none() {
            self.stops_repeating();
        }
    }

    pub fn holds(&mut self, code: u32, now: Instant) {
        self.held = self.repeats.map(|repeats| (code, now + repeats.after));
    }

    pub fn is_let_go(&mut self, code: u32) {
        self.held.take_if(|(held, _)| *held == code);
    }

    pub fn stops_repeating(&mut self) {
        self.held = None;
    }

    pub fn again_at(&self) -> Option<Instant> {
        self.held.map(|(_, at)| at)
    }

    pub fn again(&mut self, now: Instant) -> Option<u32> {
        let every = self.repeats?.every;
        let (code, at) = self.held.as_mut().filter(|(_, at)| now >= *at)?;
        *at = now + every;
        Some(*code)
    }

    pub fn pressed(&mut self, code: u32, takes: impl FnMut(char)) -> Pressed {
        let keys = self.keys.as_mut();
        keys.map_or(Pressed::Nothing, |keys| keys.pressed(code, takes))
    }

    pub fn goes(&self, code: u32) -> Option<Goes> {
        self.keys.as_ref().and_then(|keys| keys.goes(code))
    }

    pub fn stands(&self) -> Option<Stands> {
        self.keys.as_ref().map(Keys::stands)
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

#[cfg(test)]
mod tests {
    use std::os::fd::OwnedFd;

    use rustix::fs::{MemfdFlags, memfd_create};

    use super::*;
    use crate::keys::trying::{KEY_A, KEY_BACKSPACE, KEY_ENTER, keymap, keys};

    const DELAY: Duration = Duration::from_millis(600);
    const EVERY: Duration = Duration::from_millis(40);

    fn keyboard() -> Keyboard {
        let mut keyboard = Keyboard::default();
        keyboard.has_keys(keys("us", "", ""));
        keyboard.hears(Event::RepeatInfo {
            rate: 25,
            delay: 600,
        });
        keyboard
    }

    fn key(key: u32, state: KeyState) -> Event {
        Event::Key {
            serial: 1,
            time: 1,
            key,
            state: WEnum::Value(state),
        }
    }

    fn comes(format: KeymapFormat, holds: &[u8], size: usize) -> Event {
        let fd: OwnedFd = memfd_create("keymap", MemfdFlags::CLOEXEC).unwrap();
        assert_eq!(rustix::io::write(&fd, holds), Ok(holds.len()));
        Event::Keymap {
            format: WEnum::Value(format),
            fd,
            size: u32::try_from(size).unwrap(),
        }
    }

    #[test]
    fn a_held_key_comes_again_until_it_is_let_go_or_another_one_is_pressed() {
        let now = Instant::now();
        let mut keyboard = keyboard();
        assert_eq!(keyboard.hears(key(KEY_A, KeyState::Pressed)), Some(KEY_A));
        assert_eq!(keyboard.again_at(), None);
        keyboard.holds(KEY_A, now);
        assert_eq!(keyboard.again_at(), Some(now + DELAY));
        assert_eq!(keyboard.again(now), None);
        let then = now + DELAY;
        assert_eq!(keyboard.again(then), Some(KEY_A));
        assert_eq!(keyboard.again(then), None);
        assert_eq!(keyboard.again(then + EVERY), Some(KEY_A));
        assert_eq!(keyboard.hears(key(KEY_ENTER, KeyState::Released)), None);
        assert_eq!(keyboard.again_at(), Some(then + EVERY * 2));
        assert_eq!(keyboard.hears(key(KEY_A, KeyState::Released)), None);
        assert_eq!(keyboard.again_at(), None);
        keyboard.holds(KEY_A, now);
        keyboard.hears(key(KEY_BACKSPACE, KeyState::Pressed));
        assert_eq!(keyboard.again_at(), None);
    }

    #[test]
    fn a_key_comes_again_no_more_than_a_hundred_times_a_second_and_not_at_all_when_told_so() {
        let now = Instant::now();
        let mut keyboard = Keyboard::default();
        keyboard.holds(KEY_A, now);
        assert_eq!(keyboard.again_at(), None);
        keyboard.repeats(i32::MAX, i32::MAX);
        keyboard.holds(KEY_A, now);
        let then = now + Duration::from_secs(10);
        assert_eq!(keyboard.again_at(), Some(then));
        assert_eq!(keyboard.again(then), Some(KEY_A));
        assert_eq!(keyboard.again_at(), Some(then + Duration::from_millis(10)));
        for rate in [0, -1, i32::MIN] {
            keyboard.repeats(25, -1);
            keyboard.holds(KEY_A, now);
            assert_eq!(keyboard.again_at(), Some(now));
            keyboard.repeats(rate, 600);
            assert_eq!(keyboard.again_at(), None, "{rate}");
        }
    }

    #[test]
    fn a_new_keymap_stops_a_held_key_and_one_that_cannot_be_read_leaves_no_keys() {
        let text = keymap("us", "", "").unwrap().into_bytes();
        let whole = text.len();
        for (format, holds, size, reads) in [
            (KeymapFormat::XkbV1, &text[..], whole, true),
            (KeymapFormat::NoKeymap, &text, whole, false),
            (KeymapFormat::XkbV1, b"", 0, false),
            (KeymapFormat::XkbV1, b"nonsense", 8, false),
            (KeymapFormat::XkbV1, b"\xff\xfe", 2, false),
            (KeymapFormat::XkbV1, &text, 100, false),
            (KeymapFormat::XkbV1, &text, u32::MAX as usize, false),
        ] {
            let mut keyboard = keyboard();
            keyboard.holds(KEY_A, Instant::now());
            assert_eq!(keyboard.hears(comes(format, holds, size)), None);
            assert_eq!(keyboard.again_at(), None);
            let enter = keyboard.pressed(KEY_ENTER, |_| {});
            assert_eq!(enter == Pressed::Enter, reads, "{format:?} {size}");
            assert_eq!(keyboard.stands().is_some(), reads);
        }
    }
}
