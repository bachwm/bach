use bach_kit::keys::{Goes, Keys, Moves, Pressed};

use crate::page::Key;

pub fn read(keys: &mut Keys, code: u32, typing: bool) -> Option<Key> {
    if keys.is_a_command(code) {
        return None;
    }
    if let Some(goes) = keys.goes(code) {
        return Some(match goes {
            Goes::On => Key::Next,
            Goes::Back => Key::Before,
            Goes::Up => Key::Up,
            Goes::Down => Key::Down,
        });
    }
    match keys.moves(code) {
        Some(Moves::Left) => return Some(Key::Left),
        Some(Moves::Right) => return Some(Key::Right),
        Some(Moves::First) => return typing.then_some(Key::First),
        Some(Moves::Last) => return typing.then_some(Key::Last),
        None if keys.is_delete(code) => return typing.then_some(Key::Erase),
        None => {}
    }
    let mut typed = None;
    match keys.pressed(code, |letter| typed = typed.or(Some(letter))) {
        Pressed::Enter => Some(Key::Press),
        Pressed::Escape => Some(Key::Escape),
        Pressed::Backspace => typing.then_some(Key::Rub),
        Pressed::Letters if typing => typed.map(Key::Typed),
        Pressed::Letters if typed == Some(' ') => Some(Key::Press),
        Pressed::Letters | Pressed::Nothing => None,
    }
}

#[cfg(test)]
mod tests;
