use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use rustix::io::Errno;
use xkbcommon::xkb::{self, Keycode, Keymap, State, keysyms};

use crate::page::Key;

const LARGEST: usize = 4 << 20;
const EVDEV: u32 = 8;
const FASTEST: Duration = Duration::from_millis(20);

struct Held {
    code: u32,
    key: Key,
    next: Instant,
}

#[derive(Default)]
pub struct Keys {
    state: Option<State>,
    repeats: Option<(Duration, Duration)>,
    held: Option<Held>,
}

fn handed(from: &OwnedFd, size: u32) -> Option<String> {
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
    pub fn are(&mut self, keymap: &OwnedFd, size: u32) {
        self.held = None;
        self.state = handed(keymap, size).and_then(|keymap| {
            let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
            let format = xkb::KEYMAP_FORMAT_TEXT_V1;
            let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
            let keymap = Keymap::new_from_string(&context, keymap, format, flags)?;
            Some(State::new(&keymap))
        });
    }

    pub fn stand(&mut self, [depressed, latched, locked, layout]: [u32; 4]) {
        if let Some(state) = &mut self.state {
            state.update_mask(depressed, latched, locked, 0, 0, layout);
        }
    }

    pub fn repeat(&mut self, rate: i32, delay: i32) {
        let whole = |number: i32| u64::try_from(number).ok().filter(|number| *number > 0);
        self.repeats = whole(rate).map(|rate| {
            let after = Duration::from_millis(whole(delay).unwrap_or(1));
            let every = Duration::from_millis(1000 / rate).max(FASTEST);
            (after, every)
        });
        if self.repeats.is_none() {
            self.held = None;
        }
    }

    pub fn pressed(&mut self, code: u32, now: Instant, typing: bool) -> Option<Key> {
        self.held = None;
        let state = self.state.as_ref()?;
        let keycode = Keycode::new(code.saturating_add(EVDEV));
        let on = |name: &str| state.mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE);
        if [xkb::MOD_NAME_CTRL, xkb::MOD_NAME_ALT, xkb::MOD_NAME_LOGO]
            .into_iter()
            .any(on)
        {
            return None;
        }
        let key = match state.key_get_one_sym(keycode).raw() {
            keysyms::KEY_ISO_Left_Tab => Key::Before,
            keysyms::KEY_Tab if on(xkb::MOD_NAME_SHIFT) => Key::Before,
            keysyms::KEY_Tab => Key::Next,
            keysyms::KEY_Right | keysyms::KEY_KP_Right => Key::Right,
            keysyms::KEY_Left | keysyms::KEY_KP_Left => Key::Left,
            keysyms::KEY_Down | keysyms::KEY_KP_Down => Key::Down,
            keysyms::KEY_Up | keysyms::KEY_KP_Up => Key::Up,
            keysyms::KEY_Return | keysyms::KEY_KP_Enter | keysyms::KEY_ISO_Enter => Key::Press,
            keysyms::KEY_Escape => Key::Escape,
            keysyms::KEY_space if !typing => Key::Press,
            _ if !typing => return None,
            keysyms::KEY_Home | keysyms::KEY_KP_Home => Key::First,
            keysyms::KEY_End | keysyms::KEY_KP_End => Key::Last,
            keysyms::KEY_BackSpace => Key::Rub,
            keysyms::KEY_Delete | keysyms::KEY_KP_Delete => Key::Erase,
            _ => {
                let text = state.key_get_utf8(keycode);
                Key::Typed(text.chars().next().filter(|letter| !letter.is_control())?)
            }
        };
        if !matches!(key, Key::Press | Key::Escape) {
            self.held = self.repeats.map(|(after, _)| Held {
                code,
                key,
                next: now + after,
            });
        }
        Some(key)
    }

    pub fn is_let_go(&mut self, code: u32) {
        self.held.take_if(|held| held.code == code);
    }

    pub fn stop(&mut self) {
        self.held = None;
    }

    pub fn repeated(&mut self, now: Instant) -> Option<Key> {
        let (_, every) = self.repeats?;
        let held = self.held.as_mut().filter(|held| now >= held.next)?;
        held.next = now + every;
        Some(held.key)
    }

    pub fn wakes_at(&self) -> Option<Instant> {
        self.held.as_ref().map(|held| held.next)
    }
}

#[cfg(test)]
mod tests;
