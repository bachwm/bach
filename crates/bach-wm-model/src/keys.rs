pub use bach_config::wm::{
    ALT, Action, CTRL, DEFAULT_MODE, OVERVIEW_MODE, SHIFT, SUPER as LOGO, Way,
};

use crate::Layout;
use crate::geometry::Dir;

pub const KEY_TAB: u32 = 0xff09;
pub const KEY_PRINT: u32 = 0xff61;
pub const KEY_RETURN: u32 = 0xff0d;
pub const KEY_ESCAPE: u32 = 0xff1b;
pub const KEY_LEFT: u32 = 0xff51;
pub const KEY_UP: u32 = 0xff52;
pub const KEY_RIGHT: u32 = 0xff53;
pub const KEY_DOWN: u32 = 0xff54;
pub const KEY_SPACE: u32 = 0x20;
pub const KEY_MINUS: u32 = 0x2d;
pub const KEY_SEMICOLON: u32 = 0x3b;
pub const KEY_0: u32 = 0x30;

pub const BUTTON_LEFT: u32 = 0x110;
pub const BUTTON_RIGHT: u32 = 0x111;

pub const KEY_ENTER: u32 = 0xff8d;

pub const RESIZE_MODE: &str = "resize";
pub const RESIZE_STEP: i32 = 40;
pub const FLOAT_STEP: i32 = 40;

const PICKS: Button = Button {
    button: BUTTON_LEFT,
    modifiers: 0,
    drag: Drag::Pick,
};

const fn types(keysym: u32) -> bool {
    matches!(keysym, 0x20..=0x20ff | 0x0100_0100..=0x0110_ffff)
}

fn is_typed(key: &Key) -> bool {
    types(key.keysym) && key.modifiers & !SHIFT == 0
}

const fn letter(c: u8) -> u32 {
    c as u32
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Named(Action),
    OverviewStep(Dir),
    OverviewGoes,
    OverviewBack,
}

impl From<Action> for Act {
    fn from(action: Action) -> Act {
        Act::Named(action)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub keysym: u32,
    pub modifiers: u32,
    pub action: Act,
    pub repeat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mode {
    pub name: String,
    pub keys: Vec<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    Move,
    Resize,
    Pick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub button: u32,
    pub modifiers: u32,
    pub drag: Drag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingId(pub usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    modes: Vec<Mode>,
    overview: Vec<Key>,
    buttons: Vec<Button>,
}

impl Bindings {
    pub fn new(modes: Vec<Mode>, buttons: Vec<Button>) -> Bindings {
        let mut modes = modes;
        if !modes.iter().any(|mode| mode.name == DEFAULT_MODE) {
            modes.insert(
                0,
                Mode {
                    name: DEFAULT_MODE.to_string(),
                    keys: Vec::new(),
                },
            );
        }
        let mut buttons = buttons;
        buttons.push(PICKS);
        Bindings {
            modes,
            overview: overview_keys(),
            buttons,
        }
    }

    pub fn i3(modifier: u32, terminal: Vec<String>) -> Bindings {
        Bindings::new(i3_modes(modifier, terminal), i3_buttons(modifier))
    }

    pub fn buttons_only(modifier: u32) -> Bindings {
        Bindings::new(Vec::new(), i3_buttons(modifier))
    }

    pub fn bind(&mut self, mode: &str, key: Key) {
        self.add_mode(mode);
        if let Some(keys) = self.keys_in(mode) {
            match keys
                .iter_mut()
                .find(|old| old.keysym == key.keysym && old.modifiers == key.modifiers)
            {
                Some(old) => *old = key,
                None => keys.push(key),
            }
        }
    }

    fn keys_in(&mut self, mode: &str) -> Option<&mut Vec<Key>> {
        if mode == OVERVIEW_MODE {
            return Some(&mut self.overview);
        }
        let mut modes = self.modes.iter_mut();
        let found = modes.find(|found| found.name == mode)?;
        Some(&mut found.keys)
    }

    pub fn add_mode(&mut self, mode: &str) {
        if mode != OVERVIEW_MODE && !self.has_mode(mode) {
            self.modes.push(Mode {
                name: mode.to_string(),
                keys: Vec::new(),
            });
        }
    }

    pub fn unbind(&mut self, mode: &str, keysym: u32, modifiers: u32) -> bool {
        let Some(keys) = self.keys_in(mode) else {
            return false;
        };
        let before = keys.len();
        keys.retain(|key| key.keysym != keysym || key.modifiers != modifiers);
        keys.len() != before
    }

    pub fn broken(&self) -> Vec<Broken> {
        let mut found = Vec::new();
        for (_, mode, key) in self.keys() {
            if let Act::Named(Action::Mode(name)) = &key.action
                && !self.has_mode(name)
            {
                found.push(Broken::NoSuchMode {
                    mode: mode.to_string(),
                    keysym: key.keysym,
                    modifiers: key.modifiers,
                    target: name.clone(),
                });
            }
        }
        let mut back: Vec<&str> = vec![DEFAULT_MODE];
        let mut grew = true;
        while grew {
            grew = false;
            for mode in &self.modes {
                if back.contains(&mode.name.as_str()) {
                    continue;
                }
                let returns = mode.keys.iter().any(
                    |key| matches!(&key.action, Act::Named(Action::Mode(name)) if back.contains(&name.as_str())),
                );
                if returns {
                    back.push(&mode.name);
                    grew = true;
                }
            }
        }
        for mode in &self.modes {
            if !back.contains(&mode.name.as_str()) {
                found.push(Broken::NoWayBack {
                    mode: mode.name.clone(),
                });
            }
        }
        found
    }

    pub fn keys(&self) -> impl Iterator<Item = (BindingId, &str, &Key)> {
        self.modes
            .iter()
            .flat_map(|mode| mode.keys.iter().map(move |key| (mode.name.as_str(), key)))
            .chain(self.overview.iter().map(|key| (OVERVIEW_MODE, key)))
            .enumerate()
            .map(|(at, (mode, key))| (BindingId(at), mode, key))
    }

    pub fn key(&self, id: BindingId) -> Option<(&str, &Key)> {
        self.keys()
            .find(|(at, _, _)| *at == id)
            .map(|(_, mode, key)| (mode, key))
    }

    pub fn search_waits(&self) -> bool {
        self.overview.iter().any(is_typed)
    }

    pub fn while_open(&self, mode: &str, typing: bool) -> impl Iterator<Item = BindingId> {
        let of_modes: usize = self.modes.iter().map(|mode| mode.keys.len()).sum();
        let taken = |key: &Key| {
            let mut overview = self.overview.iter();
            let own =
                overview.any(|own| own.keysym == key.keysym && own.modifiers == key.modifiers);
            own || is_typed(key)
        };
        self.keys()
            .filter(move |(id, of, key)| match id.0 >= of_modes {
                true => !(typing && is_typed(key)),
                false => *of == mode && !taken(key),
            })
            .map(|(id, _, _)| id)
    }

    pub fn is_of_overview(&self, id: BindingId) -> bool {
        id.0 >= self.modes.iter().map(|mode| mode.keys.len()).sum()
    }

    pub fn buttons(&self) -> &[Button] {
        &self.buttons
    }

    pub fn modes(&self) -> impl Iterator<Item = &str> {
        self.modes.iter().map(|mode| mode.name.as_str())
    }

    pub fn has_mode(&self, name: &str) -> bool {
        self.modes.iter().any(|mode| mode.name == name)
    }

    pub fn of_mode<'a>(&'a self, name: &'a str) -> impl Iterator<Item = BindingId> + 'a {
        self.keys()
            .filter(move |(_, mode, _)| *mode == name)
            .map(|(id, _, _)| id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Broken {
    NoSuchMode {
        mode: String,
        keysym: u32,
        modifiers: u32,
        target: String,
    },
    NoWayBack {
        mode: String,
    },
}

impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Broken::NoSuchMode { mode, target, .. } => write!(
                f,
                "a key in mode `{mode}` goes to mode `{target}`, which is not given"
            ),
            Broken::NoWayBack { mode } => write!(
                f,
                "mode `{mode}` has no keys that lead back to mode `{DEFAULT_MODE}`"
            ),
        }
    }
}

fn key(keysym: u32, modifiers: u32, action: impl Into<Act>) -> Key {
    Key {
        keysym,
        modifiers,
        action: action.into(),
        repeat: false,
    }
}

fn repeating(keysym: u32, modifiers: u32, action: impl Into<Act>) -> Key {
    Key {
        repeat: true,
        ..key(keysym, modifiers, action)
    }
}

fn arrows() -> [(u32, u32, Dir); 4] {
    [
        (letter(b'j'), KEY_LEFT, Dir::Left),
        (letter(b'k'), KEY_DOWN, Dir::Down),
        (letter(b'l'), KEY_UP, Dir::Up),
        (KEY_SEMICOLON, KEY_RIGHT, Dir::Right),
    ]
}

const SCREENSHOT: &str = "bach-screenshot";
const LOGOUT: &str = "bach-logout";

fn i3_modes(m: u32, terminal: Vec<String>) -> Vec<Mode> {
    let mut keys = vec![
        key(KEY_RETURN, m, Action::Run(terminal)),
        key(letter(b'q'), m | SHIFT, Action::Close),
        key(letter(b'x'), m | SHIFT, Action::Kill),
        key(letter(b'f'), m, Action::Fullscreen),
        key(letter(b'f'), m | SHIFT, Action::FakeFullscreen),
        key(letter(b'm'), m, Action::Maximize),
        key(letter(b's'), m | SHIFT, Action::Pin),
        key(letter(b'u'), m, Action::FocusUrgent),
        key(KEY_SPACE, m | SHIFT, Action::Float),
        key(KEY_SPACE, m, Action::FocusLayer),
        key(KEY_TAB, m, Action::PreviousWorkspace),
        key(
            KEY_MINUS,
            m | SHIFT,
            Action::SendToScratchpad(String::new()),
        ),
        key(KEY_MINUS, m, Action::Scratchpad(String::new())),
        key(letter(b'e'), m, Action::Layout(Layout::Dwindle)),
        key(letter(b's'), m, Action::Layout(Layout::Master)),
        key(letter(b'w'), m, Action::Layout(Layout::Scrolling)),
        key(letter(b'w'), m | SHIFT, Action::NextWidth),
        key(letter(b'w'), m | CTRL, Action::CenterWindow),
        key(letter(b'o'), m, Action::Overview),
        key(letter(b'v'), m, Action::FlipSplit),
        key(KEY_RETURN, m | SHIFT, Action::SwapMaster),
        key(letter(b'r'), m, Action::Mode(RESIZE_MODE.to_string())),
        key(KEY_PRINT, 0, Action::Run(vec![SCREENSHOT.to_string()])),
        key(KEY_ESCAPE, m, Action::Run(vec![LOGOUT.to_string()])),
    ];
    if m != ALT {
        keys.push(key(KEY_TAB, ALT, Action::SwitchWindow(Way::Next)));
        keys.push(key(
            KEY_TAB,
            ALT | SHIFT,
            Action::SwitchWindow(Way::Previous),
        ));
    }
    for (letter_key, arrow, dir) in arrows() {
        keys.push(key(letter_key, m, Action::Focus(dir)));
        keys.push(key(arrow, m, Action::Focus(dir)));
        keys.push(key(letter_key, m | SHIFT, Action::Move(dir)));
        keys.push(key(arrow, m | SHIFT, Action::Move(dir)));
        keys.push(key(letter_key, m | CTRL, Action::MoveWorkspace(dir)));
        keys.push(key(arrow, m | CTRL, Action::MoveWorkspace(dir)));
    }
    for number in 1..=10_u32 {
        let keysym = KEY_0 + number % 10;
        keys.push(key(keysym, m, Action::Workspace(number)));
        keys.push(key(keysym, m | SHIFT, Action::SendToWorkspace(number)));
    }
    let mut resize = Vec::new();
    for (letter_key, arrow, dir) in arrows() {
        resize.push(repeating(letter_key, 0, Action::Resize(dir)));
        resize.push(repeating(arrow, 0, Action::Resize(dir)));
    }
    for leave in [KEY_RETURN, KEY_ESCAPE] {
        resize.push(key(leave, 0, Action::Mode(DEFAULT_MODE.to_string())));
    }
    resize.push(key(letter(b'r'), m, Action::Mode(DEFAULT_MODE.to_string())));
    vec![
        Mode {
            name: DEFAULT_MODE.to_string(),
            keys,
        },
        Mode {
            name: RESIZE_MODE.to_string(),
            keys: resize,
        },
    ]
}

fn overview_keys() -> Vec<Key> {
    let mut keys = vec![
        key(KEY_RETURN, 0, Act::OverviewGoes),
        key(KEY_ENTER, 0, Act::OverviewGoes),
        key(KEY_ESCAPE, 0, Act::OverviewBack),
    ];
    for (_, arrow, dir) in arrows() {
        keys.push(repeating(arrow, 0, Act::OverviewStep(dir)));
    }
    keys
}

fn i3_buttons(m: u32) -> Vec<Button> {
    vec![
        Button {
            button: BUTTON_LEFT,
            modifiers: m,
            drag: Drag::Move,
        },
        Button {
            button: BUTTON_RIGHT,
            modifiers: m,
            drag: Drag::Resize,
        },
    ]
}

#[cfg(test)]
pub mod tests;
