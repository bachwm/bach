use xkbcommon::xkb::compose::{self, Table};
use xkbcommon::xkb::{self, Keymap};

use super::Keys;

pub const KEY_ESCAPE: u32 = 1;
pub const KEY_BACKSPACE: u32 = 14;
pub const KEY_TAB: u32 = 15;
pub const KEY_E: u32 = 18;
pub const KEY_ENTER: u32 = 28;
pub const KEY_A: u32 = 30;
pub const KEY_QUOTE: u32 = 40;
pub const KEY_SHIFT: u32 = 42;
pub const KEY_SPACE: u32 = 57;
pub const KEY_UP: u32 = 103;
pub const KEY_DOWN: u32 = 108;

pub fn keymap(layouts: &str, variants: &str, options: &str) -> Option<String> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let options = Some(options.to_string());
    let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
    Keymap::new_from_names(&context, "", "", layouts, variants, options, flags)
        .map(|keymap| keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1))
}

pub fn keys(layouts: &str, variants: &str, options: &str) -> Option<Keys> {
    Keys::with(keymap(layouts, variants, options)?, |context| {
        let sequences = "<dead_acute> <e> : \"é\" eacute\n<dead_acute> <a> : \"a\u{301}\"\n<dead_acute> <space> : \"'\"\n";
        let format = compose::FORMAT_TEXT_V1;
        Table::new_from_buffer(context, sequences, "C", format, compose::COMPILE_NO_FLAGS).ok()
    })
}
