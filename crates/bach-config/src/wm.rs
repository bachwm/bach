use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

use crate::syntax::{Entry, Node, Value};
use crate::{Command, Error, Errors, command, examine_as, examine_partly, leaf, version_first};

pub const SHIFT: u32 = 1;
pub const CTRL: u32 = 4;
pub const ALT: u32 = 8;
pub const SUPER: u32 = 64;
pub const GAP_RANGE: RangeInclusive<u64> = 0..=200;
pub const BORDER_RANGE: RangeInclusive<u32> = 0..=32;
pub const HALO_RANGE: RangeInclusive<u32> = 0..=100;
pub const OPACITY_RANGE: RangeInclusive<u32> = 10..=100;
pub const DIM_RANGE: RangeInclusive<u32> = 0..=90;
pub const BLUR_RANGE: RangeInclusive<u32> = 1..=64;
pub const MOTION_RANGE: RangeInclusive<u32> = 1..=2000;
pub const STYLE_RANGE: RangeInclusive<u32> = 0..=100;
pub const BOUNCE_RANGE: RangeInclusive<u32> = 0..=50;
pub const EASE_ACROSS: RangeInclusive<i32> = 0..=1000;
pub const EASE_UP: RangeInclusive<i32> = -1000..=2000;
pub const HALO_MOVES: RangeInclusive<i32> = -100..=100;
pub const ANGLE_RANGE: RangeInclusive<u32> = 0..=359;
pub const CORNERS_RANGE: RangeInclusive<u32> = 0..=64;
pub const WORKSPACE_RANGE: RangeInclusive<u64> = 1..=256;
pub const MAX_KEY_LINES: usize = 400;
pub const MAX_MODES: usize = 32;
pub const MAX_MODE_NAME_BYTES: usize = 32;
pub const MAX_WORKSPACE_NAME_BYTES: usize = 64;
pub const DEFAULT_MODE: &str = "default";
pub const OVERVIEW_MODE: &str = "overview";
pub const MAX_RULES: usize = 256;
pub const MAX_AUTOSTART: usize = 64;
pub const MAX_SCRATCHPADS: usize = 64;
pub const MAX_RULE_LINES: usize = 32;
pub const MAX_PATTERN_BYTES: usize = 256;
pub const RULE_LENGTH_RANGE: RangeInclusive<u32> = 1..=16_384;
pub const RULE_PERCENT_RANGE: RangeInclusive<u32> = 1..=100;
pub const RULE_EDGE_RANGE: RangeInclusive<u32> = 0..=16_384;
const KEY_BACKSPACE: u32 = 0xff08;
const KEY_RETURN: u32 = 0xff0d;
const KEY_R: u32 = 0x72;
const F12: u32 = 0xffc9;

const MODIFIERS: [(&str, Modifier); 3] = [
    ("super", Modifier::Super),
    ("alt", Modifier::Alt),
    ("ctrl", Modifier::Ctrl),
];
const KINDS: [(&str, bool); 2] = [("dialog", true), ("main", false)];
struct Styled {
    styles: [(&'static str, PopStyle); 2],
    share: &'static str,
    takes: &'static str,
}

const OPENS: Styled = Styled {
    styles: [("pop-in", PopStyle::Pop), ("fade", PopStyle::Fade)],
    share: "from",
    takes: OPEN_TAKES,
};
const CLOSES: Styled = Styled {
    styles: [("pop-out", PopStyle::Pop), ("fade", PopStyle::Fade)],
    share: "to",
    takes: CLOSE_TAKES,
};
const PASSES: [(&str, PassStyle); 2] = [("slide", PassStyle::Slide), ("fade", PassStyle::Fade)];
const MOTIONS: [(&str, Motion); 3] = [
    ("full", Motion::Full),
    ("reduced", Motion::Reduced),
    ("off", Motion::Off),
];
const LAYOUTS: [(&str, Layout); 3] = [
    ("dwindle", Layout::Dwindle),
    ("master", Layout::Master),
    ("scrolling", Layout::Scrolling),
];
const SHOWINGS: [(&str, Showing); 3] = [
    ("both", Showing::Both),
    ("picture", Showing::Picture),
    ("name", Showing::Name),
];
const PLACES: [(&str, ToastPlace); 4] = [
    ("bottom-left", ToastPlace::BottomLeft),
    ("bottom", ToastPlace::Bottom),
    ("bottom-right", ToastPlace::BottomRight),
    ("center", ToastPlace::Center),
];
const TOAST_MS: RangeInclusive<u32> = 200..=10_000;
const FOCUSES: [(&str, Focus); 2] = [
    ("follows-mouse", Focus::FollowsMouse),
    ("click", Focus::Click),
];
const WAYS: [(&str, Way); 2] = [("next", Way::Next), ("previous", Way::Previous)];
const DIRS: [(&str, Dir); 4] = [
    ("left", Dir::Left),
    ("down", Dir::Down),
    ("up", Dir::Up),
    ("right", Dir::Right),
];
const CHORD_MODIFIERS: [(&str, Option<u32>); 5] = [
    ("Mod", None),
    ("Super", Some(SUPER)),
    ("Shift", Some(SHIFT)),
    ("Ctrl", Some(CTRL)),
    ("Alt", Some(ALT)),
];
const NAMED_KEYS: [(&str, u32); 51] = [
    ("space", 0x20),
    ("apostrophe", 0x27),
    ("comma", 0x2c),
    ("minus", 0x2d),
    ("period", 0x2e),
    ("slash", 0x2f),
    ("semicolon", 0x3b),
    ("equal", 0x3d),
    ("bracketleft", 0x5b),
    ("backslash", 0x5c),
    ("bracketright", 0x5d),
    ("grave", 0x60),
    ("BackSpace", 0xff08),
    ("Tab", 0xff09),
    ("Return", 0xff0d),
    ("Pause", 0xff13),
    ("Escape", 0xff1b),
    ("Home", 0xff50),
    ("Left", 0xff51),
    ("Up", 0xff52),
    ("Right", 0xff53),
    ("Down", 0xff54),
    ("Prior", 0xff55),
    ("Page_Up", 0xff55),
    ("Next", 0xff56),
    ("Page_Down", 0xff56),
    ("End", 0xff57),
    ("Print", 0xff61),
    ("Insert", 0xff63),
    ("Menu", 0xff67),
    ("Delete", 0xffff),
    ("XF86MonBrightnessUp", 0x1008_ff02),
    ("XF86MonBrightnessDown", 0x1008_ff03),
    ("XF86KbdBrightnessUp", 0x1008_ff05),
    ("XF86KbdBrightnessDown", 0x1008_ff06),
    ("XF86AudioLowerVolume", 0x1008_ff11),
    ("XF86AudioMute", 0x1008_ff12),
    ("XF86AudioRaiseVolume", 0x1008_ff13),
    ("XF86AudioPlay", 0x1008_ff14),
    ("XF86AudioStop", 0x1008_ff15),
    ("XF86AudioPrev", 0x1008_ff16),
    ("XF86AudioNext", 0x1008_ff17),
    ("XF86Mail", 0x1008_ff19),
    ("XF86Search", 0x1008_ff1b),
    ("XF86Calculator", 0x1008_ff1d),
    ("XF86ScreenSaver", 0x1008_ff2d),
    ("XF86Explorer", 0x1008_ff5d),
    ("XF86AudioPause", 0x1008_ff31),
    ("XF86AudioMicMute", 0x1008_ffb2),
    ("XF86Display", 0x1008_ff59),
    ("XF86WLAN", 0x1008_ff95),
];
const WHILE_LOCKED: [&str; 13] = [
    "XF86AudioLowerVolume",
    "XF86AudioRaiseVolume",
    "XF86AudioMute",
    "XF86AudioMicMute",
    "XF86AudioPlay",
    "XF86AudioPause",
    "XF86AudioStop",
    "XF86AudioPrev",
    "XF86AudioNext",
    "XF86MonBrightnessUp",
    "XF86MonBrightnessDown",
    "XF86KbdBrightnessUp",
    "XF86KbdBrightnessDown",
];
const F1: u32 = 0xffbe;
const MOST_F: u32 = 24;

const KEYS_BLOCK: &str =
    "`keys` takes a block and no value, as in `keys { bind \"Mod+h\" focus left }`";
const MODE_BLOCK: &str = "`mode` takes the mode's name in quotes and a block, as in `mode \"resize\" { bind \"Escape\" mode \"default\" }`: the name is 1 to 32 bytes of letters, digits, `_` and `-`, and not `default`, whose keys are in `keys`";
const MODIFIER_TAKES: &str =
    "`modifier` takes one of the words `super`, `alt` and `ctrl`, without quotes";
const LAYOUT_TAKES: &str =
    "`layout` takes one of the words `dwindle`, `master` and `scrolling`, without quotes";
const LAYOUT_TOAST_TAKES: &str = "`layout-toast` takes the word `off`, or `show=`, one of the words `both`, `picture` and `name`, `all=`, one of the words `yes` and `no`, `at=`, one of the words `bottom-left`, `bottom`, `bottom-right` and `center`, and `ms=`, how long it stays, a whole number from 200 to 10000, as in `layout-toast show=both all=no at=bottom-left ms=1200`; any may be left out";
const OVERVIEW_LAYOUTS_TAKES: &str =
    "`overview-layouts` takes one of the words `both`, `picture`, `name` and `off`, without quotes";
const FOCUS_TAKES: &str =
    "`focus` takes one of the words `follows-mouse` and `click`, without quotes";
const MOUSE_FOLLOWS_FOCUS_TAKES: &str =
    "`mouse-follows-focus` takes one of the words `yes` and `no`, without quotes";
const GAPS_TAKES: &str = "`gaps` takes `inner=` and `outer=`, each one whole number from 0 to 200, as in `gaps inner=5 outer=10`; either may be left out";
const BORDER_TAKES: &str = "`border` takes `width=`, a whole number from 0 to 32, `focused=` and `other=`, each a colour written `\"#rrggbb\"`, `focused-to=` and `other-to=`, the colours these fade to, and `angle=`, the way they fade, a whole number of degrees from 0 to 359, as in `border width=2 focused=\"#4c7899\" focused-to=\"#88c0d0\" angle=45 other=\"#333333\"`; any may be left out";
const SHADOW_TAKES: &str = "`shadow` takes `size=`, a whole number from 0 to 100, `color=`, a colour written `\"#rrggbb\"`, `strength=`, a percentage from 0 to 100, and `x=` and `y=`, how far it is moved, whole numbers from -100 to 100, as in `shadow size=20 color=\"#000000\" strength=40 x=0 y=4`; any may be left out";
const GLOW_TAKES: &str = "`glow` takes `size=`, a whole number from 0 to 100, `color=`, a colour written `\"#rrggbb\"`, and `strength=`, a percentage from 0 to 100, as in `glow size=12 color=\"#4c7899\" strength=60`; any may be left out";
const OPACITY_TAKES: &str = "`opacity` takes `focused=` and `unfocused=`, each a percentage from 10 to 100, as in `opacity focused=100 unfocused=95`; either may be left out, and 100 keeps the app's own opacity";
const BLUR_TAKES: &str = "`blur` takes `behind=`, one of the words `wallpaper`, `everything` and `nothing`, without quotes, and `size=`, a whole number from 1 to 64, as in `blur behind=wallpaper size=8`; either may be left out";
const MOTION_TAKES: &str = "`motion` takes one of the words `full`, `reduced` and `off`, without quotes; `reduced` lets windows and colours only fade, `off` lets nothing move, whatever `animations` says";
const ANIMATIONS_BLOCK: &str =
    "`animations` takes a block and no value, as in `animations { move spring ms=300 bounce=10; }`";
const OPEN_TAKES: &str = "after its pace, `open` also takes `style=`, one of the words `pop-in` and `fade`, and with `pop-in` also `from=`, the percentage of its size from 0 to 100 at which the window starts, as in `open spring ms=300 style=pop-in from=80`";
const CLOSE_TAKES: &str = "after its pace, `close` also takes `style=`, one of the words `pop-out` and `fade`, and with `pop-out` also `to=`, the percentage of its size from 0 to 100 to which the window shrinks, as in `close spring ms=300 style=pop-out to=80`";
const PASS_TAKES: &str = "after its pace, `workspace` also takes `style=`, one of the words `slide` and `fade`, as in `workspace spring ms=300 style=slide`";
const ANIMATION_TAKES: &str = "an animation takes the word `spring` with `ms=`, a whole number from 1 to 2000, and `bounce=`, a percentage from 0 to 50, or the word `curve` with `ms=` and `ease=`, or the word `off`, as in `move spring ms=300 bounce=10` or `move curve ms=300 ease=\"0.05 0.9 0.1 1.05\"`; `ease` is the four numbers of a Bezier curve with one space between, the first and third from 0 to 1, the others from -1 to 2, with at most three digits after the point; everything after the word may be left out";
const DIM_TAKES: &str = "`dim` takes `unfocused=`, a percentage from 0 to 90, as in `dim unfocused=15`; 0 does not darken";
const CORNERS_TAKE: &str = "`corners` takes `radius=`, a whole number from 0 to 64, as in `corners radius=8`; 0 draws square corners";
const WORKSPACES_TAKE: &str = "`workspaces` takes one or more workspace numbers from 1 to 256 and then `monitor=` with the monitor's name in quotes, 1 to 128 bytes, `layout=` with one of the words `dwindle`, `master` and `scrolling`, or both, as in `workspaces 1 2 3 monitor=\"big\" layout=scrolling`";
const BACK_AND_FORTH_TAKES: &str =
    "`back-and-forth` takes one of the words `yes` and `no`, without quotes";
const OVERVIEW_SWIPE_TAKES: &str = "`overview-swipe` takes the number of fingers, 3 or 4, or the word `off`, as in `overview-swipe 4`";
const SWIPES_DIFFER: &str =
    "`workspace-swipe` and `overview-swipe` need different numbers of fingers";
const WORKSPACE_SWIPE_TAKES: &str = "`workspace-swipe` takes the number of fingers, 3 or 4, or the word `off`, as in `workspace-swipe 3`";
const RULE_BLOCK: &str =
    "`rule` takes a block and no value, as in `rule { match app-id=\"mpv\"; float yes; }`";
const RULE_HOLDS: &str = "a `rule` block holds `match`, `exclude`, `float`, `size`, `position`, `workspace`, `monitor`, `scratchpad`, `fullscreen`, `maximize`, `pin`, `focus`, `remember`, `swallow`, `swallowed`, `border`, `corners`, `shadow`, `glow`, `opacity`, `dim` and `blur`";
const MATCH_TAKES: &str = "`match` and `exclude` take one or more of `app-id=` and `title=`, each a pattern in quotes of at most 256 bytes in which `*` stands for any text and `?` for any one character, `window=`, one of the words `dialog` and `main`, and `x11=` and `at-startup=`, each one of the words `yes` and `no`, as in `match app-id=\"firefox\" title=\"*Picture*\"`";
const SIZE_TAKES: &str = "`size` takes `width=` and `height=`, each a whole number from 1 to 16384 or a share of the screen from \"1%\" to \"100%\" in quotes, as in `size width=800 height=\"50%\"`";
const POSITION_TAKES: &str = "`position` takes the word `center`, or `left=` or `right=` and `top=` or `bottom=`, each a whole number from 0 to 16384 that says how far from that edge of the screen, as in `position right=20 bottom=20`; one of the two may be left out, and the window is then in the middle that way";
const RULE_WORKSPACE_TAKES: &str = "`workspace` takes one workspace number from 1 to 256";
const RULE_MONITOR_TAKES: &str =
    "`monitor` takes the monitor's name in quotes, 1 to 128 bytes, as in `monitor \"big\"`";
const RULE_SCRATCHPAD_TAKES: &str = "`scratchpad` takes nothing, or the name of a scratchpad in quotes, as in `scratchpad \"music\"`";
const SCRATCHPAD_TAKES: &str = "`scratchpad` takes the name of a scratchpad and the program that starts when it is empty, with its arguments, each in quotes, as in `scratchpad \"music\" \"spotify\"`";
const NO_DEFAULT_KEYS_TAKES: &str = "`no-default-keys` takes no value and no block";
const KEYS_TAKE: &str = "a key is written as modifiers and one key name joined with `+`, in quotes, as in \"Mod+Shift+h\" or \"XF86AudioMute\": the modifiers are `Mod` (the `modifier` setting), `Super`, `Shift`, `Ctrl` and `Alt`, each at most once, and the key is a lower-case letter, a digit, F1 to F24 or an XKB name such as `Return`, `space`, `semicolon` or `Left`";
const WHILE_LOCKED_KEYS: &str = "`while-locked=yes` works only with the keys for volume, sound, media and brightness, such as `XF86AudioMute` and `XF86MonBrightnessUp`: every other key belongs to the lock screen while the session is locked";
const WHILE_LOCKED_RUNS: &str = "`while-locked=yes` works only with the action `run`: nothing else can be done with a window while the session is locked";
const ACTIONS: &str = "`run`, `close`, `kill`, `focus`, `move`, `workspace`, `send-to-workspace`, `move-workspace`, `previous-workspace`, `switch-window`, `send-to-scratchpad`, `scratchpad`, `fullscreen`, `fake-fullscreen`, `maximize`, `pin`, `unswallow`, `name-workspace`, `focus-urgent`, `focus-window`, `float`, `focus-layer`, `flip-split`, `layout`, `swap-master`, `next-width`, `center-window`, `overview`, `search`, `mode` and `resize`";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Super,
    Alt,
    Ctrl,
}

impl Modifier {
    pub fn bits(self) -> u32 {
        match self {
            Modifier::Super => SUPER,
            Modifier::Alt => ALT,
            Modifier::Ctrl => CTRL,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    FollowsMouse,
    Click,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Dwindle,
    Master,
    Scrolling,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Showing {
    #[default]
    Both,
    Picture,
    Name,
}

impl Showing {
    pub fn picture(self) -> bool {
        self != Showing::Name
    }

    pub fn name(self) -> bool {
        self != Showing::Picture
    }

    pub fn word(self) -> &'static str {
        written(&SHOWINGS, self)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToastPlace {
    #[default]
    BottomLeft,
    Bottom,
    BottomRight,
    Center,
}

impl ToastPlace {
    pub fn word(self) -> &'static str {
        written(&PLACES, self)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToastSetting {
    pub off: bool,
    pub show: Option<Showing>,
    pub all: Option<bool>,
    pub at: Option<ToastPlace>,
    pub ms: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardLayouts {
    Off,
    Shown(Showing),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Down,
    Up,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
    pub keysym: u32,
    pub modifiers: u32,
    pub with_mod: bool,
}

impl Chord {
    pub fn modifiers_with(self, modifier: Modifier) -> u32 {
        if self.with_mod {
            self.modifiers | modifier.bits()
        } else {
            self.modifiers
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Next,
    Previous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Run(Vec<String>),
    RunWhileLocked(Vec<String>),
    Close,
    Kill,
    Focus(Dir),
    Move(Dir),
    Workspace(u32),
    SendToWorkspace(u32),
    MoveWorkspace(Dir),
    PreviousWorkspace,
    StepWorkspace(Way),
    SwitchWindow(Way),
    SendToScratchpad(String),
    Scratchpad(String),
    Fullscreen,
    FakeFullscreen,
    Maximize,
    Pin,
    Unswallow,
    NameWorkspace(String),
    FocusUrgent,
    FocusWindow(u64),
    Float,
    FocusLayer,
    FlipSplit,
    Layout(Layout),
    SwapMaster,
    NextWidth,
    CenterWindow,
    Overview,
    Search(Option<Way>),
    Mode(String),
    Resize(Dir),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyLine {
    Bind {
        chord: Chord,
        action: Action,
        repeat: bool,
    },
    Unbind(Chord),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub at: usize,
    pub key: KeyLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeKeys {
    pub name: String,
    pub at: usize,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gaps {
    pub inner: Option<u32>,
    pub outer: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BorderSetting {
    pub width: Option<u32>,
    pub focused: Option<u32>,
    pub focused_to: Option<u32>,
    pub other: Option<u32>,
    pub other_to: Option<u32>,
    pub angle: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HaloSetting {
    pub size: Option<u32>,
    pub color: Option<u32>,
    pub strength: Option<u32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behind {
    Wallpaper,
    Everything,
    Nothing,
}

const BEHINDS: [(&str, Behind); 3] = [
    ("wallpaper", Behind::Wallpaper),
    ("everything", Behind::Everything),
    ("nothing", Behind::Nothing),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlurSetting {
    pub behind: Option<Behind>,
    pub size: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpacitySetting {
    pub focused: Option<u32>,
    pub unfocused: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Match {
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub dialog: Option<bool>,
    pub x11: Option<bool>,
    pub at_startup: Option<bool>,
}

#[derive(Clone, Copy)]
enum Fact<'a> {
    AppId(&'a str),
    Title(&'a str),
    X11(bool),
    AtStartup(bool),
}

#[derive(Clone, Default)]
struct Guess<'a> {
    app_id: Vec<(&'a str, bool)>,
    title: Vec<(&'a str, bool)>,
    x11: Option<bool>,
    at_startup: Option<bool>,
}

impl Match {
    fn facts(&self) -> Option<Vec<Fact<'_>>> {
        if self.dialog == Some(true) {
            return None;
        }
        let told = |text: &&String| text.is_empty() || text.bytes().any(|b| b != b'*');
        let mut facts = Vec::new();
        facts.extend(self.x11.map(Fact::X11));
        facts.extend(self.at_startup.map(Fact::AtStartup));
        let app_id = self.app_id.as_ref().filter(told);
        facts.extend(app_id.map(|text| Fact::AppId(text)));
        let title = self.title.as_ref().filter(told);
        facts.extend(title.map(|text| Fact::Title(text)));
        Some(facts)
    }
}

impl<'a> Guess<'a> {
    fn known(&self, fact: Fact<'a>) -> Option<bool> {
        let text = |known: &[(&str, bool)], text: &str| {
            let plain = |text: &str| !text.contains(['*', '?']);
            known.iter().find_map(|(other, holds)| {
                if *other == text {
                    Some(*holds)
                } else {
                    (*holds && plain(other) && plain(text)).then_some(false)
                }
            })
        };
        match fact {
            Fact::AppId(pattern) => text(&self.app_id, pattern),
            Fact::Title(pattern) => text(&self.title, pattern),
            Fact::X11(yes) => self.x11.map(|known| known == yes),
            Fact::AtStartup(yes) => self.at_startup.map(|known| known == yes),
        }
    }

    fn with(mut self, fact: Fact<'a>, holds: bool) -> Option<Guess<'a>> {
        if let Some(known) = self.known(fact) {
            return (known == holds).then_some(self);
        }
        match fact {
            Fact::AppId(pattern) => self.app_id.push((pattern, holds)),
            Fact::Title(pattern) => self.title.push((pattern, holds)),
            Fact::X11(yes) => self.x11 = Some(yes == holds),
            Fact::AtStartup(yes) => self.at_startup = Some(yes == holds),
        }
        Some(self)
    }

    fn fitting(self, one: &'a Match) -> Option<Guess<'a>> {
        one.facts()?
            .into_iter()
            .try_fold(self, |guess, fact| guess.with(fact, true))
    }

    fn fits(&self, one: &'a Match) -> bool {
        one.facts()
            .is_some_and(|facts| facts.iter().all(|fact| self.known(*fact) == Some(true)))
    }
}

const GUESSES_MOST: usize = 4000;

impl Rule {
    fn places_a_main_window<'a>(&'a self, later: &'a [Rule]) -> bool {
        let start = |guess: Guess<'a>| (guess, self.excludes.iter().collect::<Vec<_>>(), later);
        let mut open: Vec<_> = if self.matches.is_empty() {
            vec![start(Guess::default())]
        } else {
            self.matches
                .iter()
                .filter_map(|one| Guess::default().fitting(one))
                .map(start)
                .collect()
        };
        for _ in 0..GUESSES_MOST {
            let Some((guess, mut missed, later)) = open.pop() else {
                return false;
            };
            if let Some(one) = missed.pop() {
                let Some(facts) = one.facts() else {
                    open.push((guess, missed, later));
                    continue;
                };
                if facts.iter().any(|fact| guess.known(*fact) == Some(false)) {
                    open.push((guess, missed, later));
                    continue;
                }
                for fact in facts {
                    if let Some(guess) = guess.clone().with(fact, false) {
                        open.push((guess, missed.clone(), later));
                    }
                }
                continue;
            }
            let Some((rule, later)) = later.split_first() else {
                return true;
            };
            if rule.wanted.place.is_none() || rule.excludes.iter().any(|one| guess.fits(one)) {
                open.push((guess, missed, later));
                continue;
            }
            for one in &rule.excludes {
                if let Some(guess) = guess.clone().fitting(one) {
                    open.push((guess, Vec::new(), later));
                }
            }
            if !rule.matches.is_empty() {
                open.push((guess, rule.matches.iter().collect(), later));
            }
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    Units(i32),
    Percent(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start(i32),
    Middle,
    End(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Workspace(u32),
    Monitor(String),
    Scratchpad(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub float: Option<bool>,
    pub size: Option<(Length, Length)>,
    pub position: Option<(Edge, Edge)>,
    pub place: Option<Place>,
    pub fullscreen: Option<bool>,
    pub maximize: Option<bool>,
    pub pin: Option<bool>,
    pub focus: Option<bool>,
    pub remember: Option<bool>,
    pub swallow: Option<bool>,
    pub swallowed: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Looks {
    pub border: Option<BorderSetting>,
    pub corners: Option<u32>,
    pub shadow: Option<HaloSetting>,
    pub glow: Option<HaloSetting>,
    pub opacity: Option<OpacitySetting>,
    pub dim: Option<u32>,
    pub blur: Option<BlurSetting>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rule {
    pub line: usize,
    pub matches: Vec<Match>,
    pub excludes: Vec<Match>,
    pub wanted: Wanted,
    pub looks: Looks,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Full,
    Reduced,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopStyle {
    Fade,
    Pop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassStyle {
    Slide,
    Fade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaceSetting {
    Off,
    Spring {
        ms: Option<u32>,
        bounce: Option<u32>,
    },
    Curve {
        ms: Option<u32>,
        ease: Option<[i32; 4]>,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StyledSetting {
    pub pace: Option<PaceSetting>,
    pub style: Option<PopStyle>,
    pub share: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PassSetting {
    pub pace: Option<PaceSetting>,
    pub style: Option<PassStyle>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnimationsSetting {
    pub moves: Option<PaceSetting>,
    pub open: StyledSetting,
    pub close: StyledSetting,
    pub fade: Option<PaceSetting>,
    pub border_color: Option<PaceSetting>,
    pub workspace: PassSetting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swipe {
    Off,
    Fingers(u32),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WmSettings {
    pub modifier: Option<Modifier>,
    pub terminal: Option<Vec<String>>,
    pub gaps: Option<Gaps>,
    pub looks: Looks,
    pub motion: Option<Motion>,
    pub animations: Option<AnimationsSetting>,
    pub focus: Option<Focus>,
    pub mouse_follows_focus: Option<bool>,
    pub layout: Option<Layout>,
    pub back_and_forth: Option<bool>,
    pub workspace_swipe: Option<Swipe>,
    pub overview_swipe: Option<Swipe>,
    pub overview_layouts: Option<CardLayouts>,
    pub layout_toast: Option<ToastSetting>,
    pub ties: BTreeMap<u32, String>,
    pub layouts: BTreeMap<u32, Layout>,
    pub rules: Vec<Rule>,
    pub autostart: Vec<Vec<String>>,
    pub autostart_always: Vec<Vec<String>>,
    pub scratchpads: BTreeMap<String, Vec<String>>,
    pub no_default_keys: bool,
    pub modes: Vec<ModeKeys>,
}

pub fn read(bytes: &[u8]) -> Result<WmSettings, Vec<Error>> {
    examine_as(bytes, settings).0
}

pub fn read_partly(bytes: &[u8]) -> (Option<WmSettings>, Vec<Error>) {
    let (settings, errors, _) = examine_partly(bytes, settings);
    (settings, errors)
}

pub fn bach_s_own(keysym: u32, modifiers: u32) -> Option<&'static str> {
    let ctrl_alt = modifiers & (CTRL | ALT) == CTRL | ALT;
    match keysym {
        KEY_BACKSPACE if ctrl_alt => Some("Ctrl+Alt+BackSpace, which stops Bach"),
        F1..=F12 if ctrl_alt => Some("Ctrl+Alt with F1 to F12, which switch the console"),
        KEY_RETURN | KEY_R if ctrl_alt && modifiers & SHIFT != 0 && modifiers & SUPER == 0 => Some(
            "Ctrl+Alt+Shift with Return or r, the emergency terminal and the restart of the window manager",
        ),
        _ => None,
    }
}

pub fn works_while_locked(wanted: u32) -> bool {
    WHILE_LOCKED.iter().any(|name| keysym(name) == Some(wanted))
}

pub fn chord(text: &str) -> Option<Chord> {
    let mut parts = text.split('+').rev();
    let keysym = keysym(parts.next()?)?;
    let mut modifiers = 0;
    let mut with_mod = false;
    let mut seen = Vec::new();
    for part in parts {
        if seen.contains(&part) {
            return None;
        }
        seen.push(part);
        match CHORD_MODIFIERS.iter().find(|(name, _)| *name == part)?.1 {
            Some(bits) => modifiers |= bits,
            None => with_mod = true,
        }
    }
    Some(Chord {
        keysym,
        modifiers,
        with_mod,
    })
}

impl fmt::Display for Chord {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, bits) in [
            ("Super", SUPER),
            ("Ctrl", CTRL),
            ("Alt", ALT),
            ("Shift", SHIFT),
        ] {
            if self.modifiers & bits != 0 {
                write!(out, "{name}+")?;
            }
        }
        if self.with_mod {
            out.write_str("Mod+")?;
        }
        let named = NAMED_KEYS.iter().find(|(_, keysym)| *keysym == self.keysym);
        match (named, char::from_u32(self.keysym)) {
            (Some((name, _)), _) => out.write_str(name),
            (None, Some(letter)) if letter.is_ascii_graphic() => write!(out, "{letter}"),
            _ => match self.keysym.checked_sub(F1) {
                Some(number) if number < MOST_F => write!(out, "F{}", number + 1),
                _ => write!(out, "{:#x}", self.keysym),
            },
        }
    }
}

pub fn keysym(name: &str) -> Option<u32> {
    let mut letters = name.chars();
    if let (Some(c), None) = (letters.next(), letters.next())
        && (c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return Some(u32::from(c));
    }
    if let Some(number) = name.strip_prefix('F')
        && !number.starts_with('0')
        && let Ok(number) = number.parse::<u32>()
        && (1..=MOST_F).contains(&number)
    {
        return Some(F1 + number - 1);
    }
    NAMED_KEYS
        .iter()
        .find(|(written, _)| *written == name)
        .map(|(_, keysym)| *keysym)
}

fn word<T: Copy>(table: &[(&str, T)]) -> impl Fn(&Value) -> Option<T> {
    move |value| match value {
        Value::Word(word) => table
            .iter()
            .find(|(written, _)| written == word)
            .map(|(_, found)| *found),
        _ => None,
    }
}

fn written<T: PartialEq>(table: &[(&'static str, T)], wanted: T) -> &'static str {
    let found = table.iter().find(|(_, known)| *known == wanted);
    found.map_or("", |(word, _)| word)
}

fn card_layouts(value: &Value) -> Option<CardLayouts> {
    match value {
        Value::Word(word) if word == "off" => Some(CardLayouts::Off),
        value => word(&SHOWINGS)(value).map(CardLayouts::Shown),
    }
}

fn layout_toast(node: &Node, errors: &mut Errors<'_>) -> Option<ToastSetting> {
    let before = errors.count;
    let mut toast = ToastSetting::default();
    if node.entries.is_empty() || node.children.is_some() {
        errors.add(node.at, LAYOUT_TOAST_TAKES);
    }
    for entry in &node.entries {
        let value = &entry.value;
        let taken = match entry.key.as_deref() {
            None => {
                toast.off = *value == Value::Word("off".to_string());
                toast.off && node.entries.len() == 1
            }
            Some("show") => fills(&mut toast.show, word(&SHOWINGS)(value)),
            Some("all") => fills(&mut toast.all, word(&crate::FLIPS)(value)),
            Some("at") => fills(&mut toast.at, word(&PLACES)(value)),
            Some("ms") => fills(&mut toast.ms, whole(value, &TOAST_MS)),
            _ => false,
        };
        if !taken {
            errors.add(entry.at, LAYOUT_TOAST_TAKES);
        }
    }
    (errors.count == before).then_some(toast)
}

fn swipe(value: &Value) -> Option<Swipe> {
    match value {
        Value::Word(word) if word == "off" => Some(Swipe::Off),
        Value::Number(text) if text == "3" => Some(Swipe::Fingers(3)),
        Value::Number(text) if text == "4" => Some(Swipe::Fingers(4)),
        _ => None,
    }
}

fn gap(value: &Value) -> Option<u32> {
    match value {
        Value::Number(text) => text
            .parse::<u64>()
            .ok()
            .filter(|gap| GAP_RANGE.contains(gap))
            .and_then(|gap| u32::try_from(gap).ok()),
        _ => None,
    }
}

fn gaps(node: &Node, errors: &mut Errors<'_>) -> Option<Gaps> {
    let before = errors.count;
    let mut gaps = Gaps::default();
    if node.entries.is_empty() {
        errors.add(node.at, GAPS_TAKES);
    }
    for entry in &node.entries {
        let slot = match entry.key.as_deref() {
            Some("inner") => &mut gaps.inner,
            Some("outer") => &mut gaps.outer,
            _ => {
                errors.add(entry.at, GAPS_TAKES);
                continue;
            }
        };
        if slot.is_some() {
            errors.add(entry.at, GAPS_TAKES);
            continue;
        }
        match gap(&entry.value) {
            Some(value) => *slot = Some(value),
            None => errors.add(entry.at, GAPS_TAKES),
        }
    }
    if node.children.is_some() {
        errors.add(node.at, "`gaps` takes no block");
    }
    (errors.count == before).then_some(gaps)
}

pub(crate) fn colour(value: &Value) -> Option<u32> {
    let Value::Text(text) = value else {
        return None;
    };
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16)
        .ok()
        .map(|rgb| 0xff00_0000 | rgb)
}

fn border(node: &Node, errors: &mut Errors<'_>) -> Option<BorderSetting> {
    let before = errors.count;
    let mut border = BorderSetting::default();
    if node.entries.is_empty() {
        errors.add(node.at, BORDER_TAKES);
    }
    for entry in &node.entries {
        let (slot, value) = match entry.key.as_deref() {
            Some("width") => (&mut border.width, whole(&entry.value, &BORDER_RANGE)),
            Some("angle") => (&mut border.angle, whole(&entry.value, &ANGLE_RANGE)),
            Some("focused") => (&mut border.focused, colour(&entry.value)),
            Some("focused-to") => (&mut border.focused_to, colour(&entry.value)),
            Some("other") => (&mut border.other, colour(&entry.value)),
            Some("other-to") => (&mut border.other_to, colour(&entry.value)),
            _ => {
                errors.add(entry.at, BORDER_TAKES);
                continue;
            }
        };
        match (slot.is_some(), value) {
            (false, Some(value)) => *slot = Some(value),
            _ => errors.add(entry.at, BORDER_TAKES),
        }
    }
    if node.children.is_some() {
        errors.add(node.at, "`border` takes no block");
    }
    (errors.count == before).then_some(border)
}

fn halo(node: &Node, moves: bool, errors: &mut Errors<'_>) -> Option<HaloSetting> {
    let takes = if moves { SHADOW_TAKES } else { GLOW_TAKES };
    let before = errors.count;
    let mut halo = HaloSetting::default();
    if node.entries.is_empty() {
        errors.add(node.at, takes);
    }
    for entry in &node.entries {
        let value = &entry.value;
        let taken = match entry.key.as_deref() {
            Some("size") => fills(&mut halo.size, whole(value, &HALO_RANGE)),
            Some("color") => fills(&mut halo.color, colour(value)),
            Some("strength") => fills(&mut halo.strength, whole(value, &HALO_RANGE)),
            Some("x") if moves => fills(&mut halo.x, moved(value)),
            Some("y") if moves => fills(&mut halo.y, moved(value)),
            _ => false,
        };
        if !taken {
            errors.add(entry.at, takes);
        }
    }
    if node.children.is_some() {
        let name = if moves { "shadow" } else { "glow" };
        errors.add(node.at, format!("`{name}` takes no block"));
    }
    (errors.count == before).then_some(halo)
}

fn opacity(node: &Node, errors: &mut Errors<'_>) -> Option<OpacitySetting> {
    let before = errors.count;
    let mut opacity = OpacitySetting::default();
    if node.entries.is_empty() || node.children.is_some() {
        errors.add(node.at, OPACITY_TAKES);
    }
    for entry in &node.entries {
        let share = whole(&entry.value, &OPACITY_RANGE);
        let taken = match entry.key.as_deref() {
            Some("focused") => fills(&mut opacity.focused, share),
            Some("unfocused") => fills(&mut opacity.unfocused, share),
            _ => false,
        };
        if !taken {
            errors.add(entry.at, OPACITY_TAKES);
        }
    }
    (errors.count == before).then_some(opacity)
}

fn blur(node: &Node, errors: &mut Errors<'_>) -> Option<BlurSetting> {
    let before = errors.count;
    let mut blur = BlurSetting::default();
    if node.entries.is_empty() || node.children.is_some() {
        errors.add(node.at, BLUR_TAKES);
    }
    for entry in &node.entries {
        let taken = match entry.key.as_deref() {
            Some("behind") => fills(&mut blur.behind, word(&BEHINDS)(&entry.value)),
            Some("size") => fills(&mut blur.size, whole(&entry.value, &BLUR_RANGE)),
            _ => false,
        };
        if !taken {
            errors.add(entry.at, BLUR_TAKES);
        }
    }
    (errors.count == before).then_some(blur)
}

fn thousandths(text: &str) -> Option<i32> {
    let (minus, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = |text: &str, most: usize| {
        (1..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
    };
    if !plain(whole, 1) || !plain(part, 3) {
        return None;
    }
    let number = format!("{whole}{part:0<3}").parse::<i32>().ok()?;
    Some(minus * number)
}

fn ease(value: &Value) -> Option<[i32; 4]> {
    let Value::Text(text) = value else {
        return None;
    };
    let numbers: Option<Vec<i32>> = text.splitn(5, ' ').map(thousandths).collect();
    let ease: [i32; 4] = numbers?.try_into().ok()?;
    let [x1, y1, x2, y2] = ease;
    let fits = EASE_ACROSS.contains(&x1)
        && EASE_ACROSS.contains(&x2)
        && EASE_UP.contains(&y1)
        && EASE_UP.contains(&y2);
    fits.then_some(ease)
}

fn pace(node: &Node, errors: &mut Errors<'_>) -> Option<PaceSetting> {
    let before = errors.count;
    let mut entries = node.entries.iter();
    let mut pace = entries
        .next()
        .filter(|entry| entry.key.is_none() && node.children.is_none())
        .and_then(|entry| match &entry.value {
            Value::Word(word) => match word.as_str() {
                "off" => Some(PaceSetting::Off),
                "spring" => Some(PaceSetting::Spring {
                    ms: None,
                    bounce: None,
                }),
                "curve" => Some(PaceSetting::Curve {
                    ms: None,
                    ease: None,
                }),
                _ => None,
            },
            _ => None,
        });
    let Some(set) = &mut pace else {
        errors.add(node.at, ANIMATION_TAKES);
        return None;
    };
    for entry in entries {
        let value = &entry.value;
        let taken = match (entry.key.as_deref(), &mut *set) {
            (Some("ms"), PaceSetting::Spring { ms, .. } | PaceSetting::Curve { ms, .. }) => {
                fills(ms, whole(value, &MOTION_RANGE))
            }
            (Some("bounce"), PaceSetting::Spring { bounce, .. }) => {
                fills(bounce, whole(value, &BOUNCE_RANGE))
            }
            (Some("ease"), PaceSetting::Curve { ease: slot, .. }) => fills(slot, ease(value)),
            _ => false,
        };
        if !taken {
            errors.add(entry.at, ANIMATION_TAKES);
        }
    }
    pace.filter(|_| errors.count == before)
}

fn apart(node: &Node, keys: &[&str]) -> (Node, Vec<Entry>) {
    let mut own = Vec::new();
    let mut rest = node.clone();
    let first = node.entries.first().map(|entry| entry.at);
    rest.entries.retain(|entry| {
        let styled = entry.key.as_deref().is_some_and(|key| keys.contains(&key));
        let styled = styled && Some(entry.at) != first;
        if styled {
            own.push(entry.clone());
        }
        !styled
    });
    (rest, own)
}

fn passed(node: &Node, errors: &mut Errors<'_>) -> PassSetting {
    let (rest, own) = apart(node, &["style"]);
    let mut found = PassSetting {
        pace: pace(&rest, errors),
        style: None,
    };
    for entry in own {
        let taken = fills(&mut found.style, word(&PASSES)(&entry.value));
        if !taken || found.pace == Some(PaceSetting::Off) {
            errors.add(entry.at, PASS_TAKES);
            return PassSetting::default();
        }
    }
    found
}

fn styled(node: &Node, kind: &Styled, errors: &mut Errors<'_>) -> StyledSetting {
    let (rest, own) = apart(node, &["style", kind.share]);
    let mut found = StyledSetting {
        pace: pace(&rest, errors),
        ..StyledSetting::default()
    };
    for entry in own {
        let taken = if entry.key.as_deref() == Some("style") {
            fills(&mut found.style, word(&kind.styles)(&entry.value))
        } else {
            fills(&mut found.share, whole(&entry.value, &STYLE_RANGE))
        };
        let moves = !matches!(found.pace, Some(PaceSetting::Off));
        let whence = found.share.is_none() || found.style != Some(PopStyle::Fade);
        if !(taken && moves && whence) {
            errors.add(entry.at, kind.takes);
            return StyledSetting::default();
        }
    }
    found
}

fn animations(node: &Node, errors: &mut Errors<'_>) -> Option<AnimationsSetting> {
    let mut found = AnimationsSetting::default();
    let Some(children) = node.children.as_ref().filter(|_| node.entries.is_empty()) else {
        errors.add(node.at, ANIMATIONS_BLOCK);
        return None;
    };
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for child in children {
        let name = child.name.as_str();
        if let Some(first) = seen.get(name) {
            errors.again(child.at, *first, |earlier| {
                format!(
                    "`{name}` is set twice in `animations`; the first time is on line {earlier}"
                )
            });
            continue;
        }
        match name {
            "move" => found.moves = pace(child, errors),
            "open" => found.open = styled(child, &OPENS, errors),
            "close" => found.close = styled(child, &CLOSES, errors),
            "fade" => found.fade = pace(child, errors),
            "border-color" => found.border_color = pace(child, errors),
            "workspace" => found.workspace = passed(child, errors),
            _ => {
                errors.add(
                    child.at,
                    format!(
                        "an `animations` block holds `move`, `open`, `close`, `fade`, `border-color` and `workspace`, not `{name}`"
                    ),
                );
                continue;
            }
        }
        seen.insert(name, child.at);
    }
    Some(found)
}

fn dim(node: &Node, errors: &mut Errors<'_>) -> Option<u32> {
    let share = match node.entries.as_slice() {
        [entry] if entry.key.as_deref() == Some("unfocused") && node.children.is_none() => {
            whole(&entry.value, &DIM_RANGE)
        }
        _ => None,
    };
    if share.is_none() {
        errors.add(node.at, DIM_TAKES);
    }
    share
}

fn fills<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    let fits = slot.is_none() && value.is_some();
    if fits {
        *slot = value;
    }
    fits
}

fn moved(value: &Value) -> Option<i32> {
    match value {
        Value::Number(text) => text.parse().ok().filter(|by| HALO_MOVES.contains(by)),
        _ => None,
    }
}

fn corners(node: &Node, errors: &mut Errors<'_>) -> Option<u32> {
    let radius = match node.entries.as_slice() {
        [entry] if entry.key.as_deref() == Some("radius") && node.children.is_none() => {
            whole(&entry.value, &CORNERS_RANGE)
        }
        _ => None,
    };
    if radius.is_none() {
        errors.add(node.at, CORNERS_TAKE);
    }
    radius
}

fn workspace(value: &Value) -> Option<u32> {
    match value {
        Value::Number(text) => text
            .parse::<u64>()
            .ok()
            .filter(|number| WORKSPACE_RANGE.contains(number))
            .and_then(|number| u32::try_from(number).ok()),
        _ => None,
    }
}

fn workspaces(
    node: &Node,
    given: &mut BTreeMap<u32, usize>,
    settings: &mut WmSettings,
    errors: &mut Errors<'_>,
) {
    let before = errors.count;
    let mut numbers = Vec::new();
    let mut monitor = None;
    let mut layout = None;
    for entry in &node.entries {
        match (entry.key.as_deref(), &entry.value) {
            (Some("monitor"), Value::Text(name))
                if monitor.is_none()
                    && (1..=crate::MAX_OUTPUT_NAME_BYTES).contains(&name.len()) =>
            {
                monitor = Some(name);
            }
            (Some("layout"), value) if layout.is_none() => match word(&LAYOUTS)(value) {
                Some(found) => layout = Some(found),
                None => errors.add(entry.at, WORKSPACES_TAKE),
            },
            (None, value) => match workspace(value) {
                Some(number) => match given.get(&number) {
                    Some(first) => errors.again(entry.at, *first, |earlier| {
                        format!(
                            "workspace {number} is named twice in `workspaces` lines; the first time is on line {earlier}, and its monitor and its layout belong in one line"
                        )
                    }),
                    None => {
                        given.insert(number, entry.at);
                        numbers.push(number);
                    }
                },
                None => errors.add(entry.at, WORKSPACES_TAKE),
            },
            _ => errors.add(entry.at, WORKSPACES_TAKE),
        }
    }
    if errors.count == before
        && (numbers.is_empty()
            || (monitor.is_none() && layout.is_none())
            || node.children.is_some())
    {
        errors.add(node.at, WORKSPACES_TAKE);
    }
    if errors.count != before {
        return;
    }
    for number in numbers {
        if let Some(monitor) = monitor {
            settings.ties.insert(number, monitor.clone());
        }
        if let Some(layout) = layout {
            settings.layouts.insert(number, layout);
        }
    }
}

fn whole(value: &Value, range: &RangeInclusive<u32>) -> Option<u32> {
    match value {
        Value::Number(text) => text
            .parse::<u32>()
            .ok()
            .filter(|number| range.contains(number)),
        _ => None,
    }
}

fn units(value: &Value, range: &RangeInclusive<u32>) -> Option<i32> {
    i32::try_from(whole(value, range)?).ok()
}

fn pattern(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) if text.len() <= MAX_PATTERN_BYTES => Some(text.clone()),
        _ => None,
    }
}

fn length(value: &Value) -> Option<Length> {
    match value {
        Value::Text(text) => {
            let digits = text.strip_suffix('%')?;
            let number = Value::Number(digits.to_string());
            digits
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| units(&number, &RULE_PERCENT_RANGE))
                .flatten()
                .map(Length::Percent)
        }
        _ => units(value, &RULE_LENGTH_RANGE).map(Length::Units),
    }
}

fn matching(node: &Node, errors: &mut Errors<'_>) -> Option<Match> {
    let before = errors.count;
    let mut found = Match::default();
    if node.entries.is_empty() || node.children.is_some() {
        errors.add(node.at, MATCH_TAKES);
    }
    for entry in &node.entries {
        let taken = match entry.key.as_deref() {
            Some("app-id") if found.app_id.is_none() => {
                found.app_id = pattern(&entry.value);
                found.app_id.is_some()
            }
            Some("title") if found.title.is_none() => {
                found.title = pattern(&entry.value);
                found.title.is_some()
            }
            Some("window") if found.dialog.is_none() => {
                found.dialog = word(&KINDS)(&entry.value);
                found.dialog.is_some()
            }
            Some("x11") if found.x11.is_none() => {
                found.x11 = word(&crate::FLIPS)(&entry.value);
                found.x11.is_some()
            }
            Some("at-startup") if found.at_startup.is_none() => {
                found.at_startup = word(&crate::FLIPS)(&entry.value);
                found.at_startup.is_some()
            }
            _ => false,
        };
        if !taken {
            errors.add(entry.at, MATCH_TAKES);
        }
    }
    (errors.count == before).then_some(found)
}

fn size(node: &Node, errors: &mut Errors<'_>) -> Option<(Length, Length)> {
    let before = errors.count;
    let mut width = None;
    let mut height = None;
    for entry in &node.entries {
        let slot = match entry.key.as_deref() {
            Some("width") => &mut width,
            Some("height") => &mut height,
            _ => {
                errors.add(entry.at, SIZE_TAKES);
                continue;
            }
        };
        match (slot.is_some(), length(&entry.value)) {
            (false, Some(value)) => *slot = Some(value),
            _ => errors.add(entry.at, SIZE_TAKES),
        }
    }
    let found = width.zip(height).filter(|_| node.children.is_none());
    if found.is_none() && errors.count == before {
        errors.add(node.at, SIZE_TAKES);
    }
    found.filter(|_| errors.count == before)
}

fn position(node: &Node, errors: &mut Errors<'_>) -> Option<(Edge, Edge)> {
    if let [entry] = node.entries.as_slice()
        && entry.key.is_none()
        && node.children.is_none()
        && matches!(&entry.value, Value::Word(word) if word == "center")
    {
        return Some((Edge::Middle, Edge::Middle));
    }
    let before = errors.count;
    let mut across = None;
    let mut down = None;
    for entry in &node.entries {
        let by = units(&entry.value, &RULE_EDGE_RANGE);
        let (slot, edge) = match (entry.key.as_deref(), by) {
            (Some("left"), Some(by)) => (&mut across, Edge::Start(by)),
            (Some("right"), Some(by)) => (&mut across, Edge::End(by)),
            (Some("top"), Some(by)) => (&mut down, Edge::Start(by)),
            (Some("bottom"), Some(by)) => (&mut down, Edge::End(by)),
            _ => {
                errors.add(entry.at, POSITION_TAKES);
                continue;
            }
        };
        if slot.replace(edge).is_some() {
            errors.add(entry.at, POSITION_TAKES);
        }
    }
    if errors.count == before && (node.entries.is_empty() || node.children.is_some()) {
        errors.add(node.at, POSITION_TAKES);
    }
    (errors.count == before).then(|| (across.unwrap_or(Edge::Middle), down.unwrap_or(Edge::Middle)))
}

fn yes_or_no(node: &Node, errors: &mut Errors<'_>) -> Option<bool> {
    let takes = format!(
        "`{}` in a rule takes one of the words `yes` and `no`, without quotes",
        node.name
    );
    leaf(node, &takes, errors, word(&crate::FLIPS))
}

impl Looks {
    fn takes(&mut self, node: &Node, errors: &mut Errors<'_>) -> bool {
        match node.name.as_str() {
            "border" => self.border = border(node, errors),
            "corners" => self.corners = corners(node, errors),
            "shadow" => self.shadow = halo(node, true, errors),
            "glow" => self.glow = halo(node, false, errors),
            "opacity" => self.opacity = opacity(node, errors),
            "dim" => self.dim = dim(node, errors),
            "blur" => self.blur = blur(node, errors),
            _ => return false,
        }
        true
    }
}

fn rule(node: &Node, errors: &mut Errors<'_>) -> Rule {
    let mut rule = Rule {
        line: crate::line_of(errors.bytes, node.at),
        ..Rule::default()
    };
    let wanted = &mut rule.wanted;
    let Some(children) = node.children.as_ref().filter(|_| node.entries.is_empty()) else {
        errors.add(node.at, RULE_BLOCK);
        return rule;
    };
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut lines = 0;
    for child in children {
        let name = child.name.as_str();
        if name == "match" || name == "exclude" {
            lines += 1;
            if lines > MAX_RULE_LINES {
                errors.add(
                    child.at,
                    format!("the rule has more than {MAX_RULE_LINES} `match` and `exclude` lines"),
                );
                return rule;
            }
            let found = matching(child, errors);
            if name == "match" {
                rule.matches.extend(found);
            } else {
                rule.excludes.extend(found);
            }
            continue;
        }
        if let Some(first) = seen.get(name) {
            errors.again(child.at, *first, |earlier| {
                format!("`{name}` is set twice in this rule; the first time is on line {earlier}")
            });
            continue;
        }
        match name {
            "float" => wanted.float = yes_or_no(child, errors),
            "fullscreen" => wanted.fullscreen = yes_or_no(child, errors),
            "maximize" => wanted.maximize = yes_or_no(child, errors),
            "pin" => wanted.pin = yes_or_no(child, errors),
            "focus" => wanted.focus = yes_or_no(child, errors),
            "remember" => wanted.remember = yes_or_no(child, errors),
            "swallow" => wanted.swallow = yes_or_no(child, errors),
            "swallowed" => wanted.swallowed = yes_or_no(child, errors),
            "size" => wanted.size = size(child, errors),
            "position" => wanted.position = position(child, errors),
            "workspace" => {
                let number = leaf(child, RULE_WORKSPACE_TAKES, errors, workspace);
                wanted.place = number.map(Place::Workspace).or(wanted.place.take());
            }
            "monitor" => {
                let monitor = leaf(child, RULE_MONITOR_TAKES, errors, |value| match value {
                    Value::Text(name)
                        if (1..=crate::MAX_OUTPUT_NAME_BYTES).contains(&name.len()) =>
                    {
                        Some(name.clone())
                    }
                    _ => None,
                });
                wanted.place = monitor.map(Place::Monitor).or(wanted.place.take());
            }
            "scratchpad" => match (child.entries.as_slice(), &child.children) {
                ([], None) => wanted.place = Some(Place::Scratchpad(String::new())),
                ([entry], None) if entry.key.is_none() => match &entry.value {
                    Value::Text(text) if mode_name(text) => {
                        wanted.place = Some(Place::Scratchpad(text.clone()));
                    }
                    _ => errors.add(child.at, RULE_SCRATCHPAD_TAKES),
                },
                _ => errors.add(child.at, RULE_SCRATCHPAD_TAKES),
            },
            _ if rule.looks.takes(child, errors) => {}
            _ => {
                errors.add(child.at, format!("{RULE_HOLDS}, not `{name}`"));
                continue;
            }
        }
        seen.insert(name, child.at);
    }
    let mut places: Vec<usize> = ["workspace", "monitor", "scratchpad"]
        .iter()
        .filter_map(|name| seen.get(name).copied())
        .collect();
    places.sort_unstable();
    if let [_, .., last] = places.as_slice() {
        errors.add(
            *last,
            "a rule gives one place, a `workspace`, a `monitor` or a `scratchpad`",
        );
    }
    if seen.is_empty() {
        errors.add(
            node.at,
            "this rule says nothing about its windows; give it a line such as `float yes`",
        );
    }
    rule
}

fn program(values: &[&Value]) -> Option<Vec<String>> {
    let words: Option<Vec<String>> = values
        .iter()
        .map(|value| match value {
            Value::Text(text)
                if (1..=crate::MAX_COMMAND_WORD_BYTES).contains(&text.len())
                    && !text.contains('\0') =>
            {
                Some(text.clone())
            }
            _ => None,
        })
        .collect();
    words.filter(|words| (1..=crate::MAX_COMMAND_WORDS).contains(&words.len()))
}

fn started_pad(node: &Node) -> Option<(&str, Vec<String>)> {
    if node.children.is_some() || node.entries.iter().any(|entry| entry.key.is_some()) {
        return None;
    }
    let values: Vec<&Value> = node.entries.iter().map(|entry| &entry.value).collect();
    match values.split_first()? {
        (Value::Text(name), rest) if mode_name(name) => Some((name, program(rest)?)),
        _ => None,
    }
}

fn mode_name(text: &str) -> bool {
    (1..=MAX_MODE_NAME_BYTES).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    File,
    Command,
}

fn action_named(name: &str, rest: &[&Value], written: Written) -> Result<Action, String> {
    let none = |action: Action| {
        if rest.is_empty() {
            Ok(action)
        } else {
            Err(format!("`{name}` takes nothing after it"))
        }
    };
    let dir = |make: fn(Dir) -> Action| {
        match rest {
            [value] => word(&DIRS)(value).map(make),
            _ => None,
        }
        .ok_or_else(|| format!("`{name}` takes one of the words `left`, `down`, `up` and `right`"))
    };
    let number = |make: fn(u32) -> Action| {
        match rest {
            [value] => workspace(value).map(make),
            _ => None,
        }
        .ok_or_else(|| format!("`{name}` takes one workspace number from 1 to 256"))
    };
    let pad = |make: fn(String) -> Action| match rest {
        [] => Ok(make(String::new())),
        [Value::Text(text)] if mode_name(text) => Ok(make(text.clone())),
        _ => Err(match written {
            Written::File => format!(
                "`{name}` takes nothing, or the name of a scratchpad in quotes, as in `{name} \"music\"`"
            ),
            Written::Command => {
                format!("`{name}` takes nothing, or the name of a scratchpad, as in `{name} music`")
            }
        }),
    };
    match name {
        "run" => {
            program(rest)
                .map(Action::Run)
                .ok_or_else(|| {
                    let quoted = match written {
                        Written::File => ", each in quotes",
                        Written::Command => "",
                    };
                    format!(
                        "`run` takes a program and its arguments{quoted}, 1 to {} of them, each 1 to {} bytes with no NUL",
                        crate::MAX_COMMAND_WORDS,
                        crate::MAX_COMMAND_WORD_BYTES
                    )
                })
        }
        "close" => none(Action::Close),
        "kill" => none(Action::Kill),
        "previous-workspace" => none(Action::PreviousWorkspace),
        "send-to-scratchpad" => pad(Action::SendToScratchpad),
        "scratchpad" => pad(Action::Scratchpad),
        "fullscreen" => none(Action::Fullscreen),
        "fake-fullscreen" => none(Action::FakeFullscreen),
        "maximize" => none(Action::Maximize),
        "pin" => none(Action::Pin),
        "unswallow" => none(Action::Unswallow),
        "name-workspace" => match rest {
            [] => Ok(Action::NameWorkspace(String::new())),
            [Value::Text(text)] if (1..=MAX_WORKSPACE_NAME_BYTES).contains(&text.len()) => {
                Ok(Action::NameWorkspace(text.clone()))
            }
            _ => {
                let (quoted, example) = match written {
                    Written::File => (" in quotes", "\"mail\""),
                    Written::Command => ("", "mail"),
                };
                Err(format!(
                    "`name-workspace` takes a name{quoted}, 1 to {MAX_WORKSPACE_NAME_BYTES} bytes, as in `name-workspace {example}`, or nothing to take the name back"
                ))
            }
        },
        "focus-urgent" => none(Action::FocusUrgent),
        "focus-window" => match rest {
            [Value::Number(text)] => text.parse().ok().map(Action::FocusWindow),
            _ => None,
        }
        .ok_or_else(|| {
            "`focus-window` takes the number of a window, the `id` that `bach-wm msg windows` tells"
                .to_string()
        }),
        "float" => none(Action::Float),
        "focus-layer" => none(Action::FocusLayer),
        "flip-split" => none(Action::FlipSplit),
        "swap-master" => none(Action::SwapMaster),
        "next-width" => none(Action::NextWidth),
        "center-window" => none(Action::CenterWindow),
        "overview" => none(Action::Overview),
        "search" => match rest {
            [] => Some(Action::Search(None)),
            [value] => word(&WAYS)(value).map(|way| Action::Search(Some(way))),
            _ => None,
        }
        .ok_or_else(|| {
            "`search` takes nothing, or one of the words `next` and `previous`".to_string()
        }),
        "layout" => match rest {
            [value] => word(&LAYOUTS)(value).map(Action::Layout),
            _ => None,
        }
        .ok_or_else(|| match written {
            Written::File => LAYOUT_TAKES.to_string(),
            Written::Command => "`layout` takes one of the words `dwindle`, `master` and `scrolling`".to_string(),
        }),
        "focus" => dir(Action::Focus),
        "move" => dir(Action::Move),
        "move-workspace" => dir(Action::MoveWorkspace),
        "resize" => dir(Action::Resize),
        "workspace" => match rest {
            [value] => workspace(value)
                .map(Action::Workspace)
                .or_else(|| word(&WAYS)(value).map(Action::StepWorkspace)),
            _ => None,
        }
        .ok_or_else(|| {
            "`workspace` takes one workspace number from 1 to 256, or one of the words `next` and `previous`"
                .to_string()
        }),
        "switch-window" => match rest {
            [value] => word(&WAYS)(value).map(Action::SwitchWindow),
            _ => None,
        }
        .ok_or_else(|| {
            "`switch-window` takes one of the words `next` and `previous`".to_string()
        }),
        "send-to-workspace" => number(Action::SendToWorkspace),
        "mode" => match rest {
            [Value::Text(text)] if text == OVERVIEW_MODE => Err(
                "`mode` does not open the overview, whose keys are always those of `mode \"overview\"`; the action `overview` opens it"
                    .to_string(),
            ),
            [Value::Text(text)] if mode_name(text) => Ok(Action::Mode(text.clone())),
            _ => Err(match written {
                Written::File => "`mode` takes the name of a mode in quotes, as in `mode \"resize\"` or `mode \"default\"`",
                Written::Command => "`mode` takes the name of a mode, as in `mode resize` or `mode default`",
            }
            .to_string()),
        },
        _ => Err(format!(
            "bach-wm has no action `{name}`; the actions are {ACTIONS}"
        )),
    }
}

pub fn is_action(name: &str) -> bool {
    ACTIONS.contains(&format!("`{name}`"))
}

pub fn action_written(words: &[String]) -> Result<Action, String> {
    let Some((name, rest)) = words.split_first() else {
        return Err(format!("an action is one of {ACTIONS}"));
    };
    let values: Vec<Value> = rest
        .iter()
        .map(|word| match name.as_str() {
            "run" | "mode" | "name-workspace" | "send-to-scratchpad" | "scratchpad" => {
                Value::Text(word.clone())
            }
            _ if crate::syntax::is_number(word) => Value::Number(word.clone()),
            _ => Value::Word(word.clone()),
        })
        .collect();
    let values: Vec<&Value> = values.iter().collect();
    action_named(name, &values, Written::Command)
}

struct Bound {
    action: Action,
    repeat: bool,
    while_locked: Option<usize>,
}

fn action(node: &Node, errors: &mut Errors<'_>) -> Option<Bound> {
    let before = errors.count;
    let mut arguments = node.entries.iter().filter(|entry| entry.key.is_none());
    let named = arguments.nth(1);
    let rest: Vec<&Value> = arguments.map(|entry| &entry.value).collect();
    let Some(named) = named else {
        errors.add(
            node.at,
            format!("`bind` takes a key in quotes and then an action: one of {ACTIONS}"),
        );
        return None;
    };
    let Value::Word(name) = &named.value else {
        errors.add(
            named.at,
            format!("after the key, `bind` takes an action without quotes: one of {ACTIONS}"),
        );
        return None;
    };
    let action = action_named(name, &rest, Written::File)
        .map_err(|why| errors.add(named.at, why))
        .ok();
    let mut given: [(&str, Option<(usize, bool)>); 2] = [("repeat", None), ("while-locked", None)];
    for entry in &node.entries {
        let Some(key) = entry.key.as_deref() else {
            continue;
        };
        let Some((_, seen)) = given.iter_mut().find(|(name, _)| *name == key) else {
            errors.add(entry.at, format!("`bind` has no property `{key}`"));
            continue;
        };
        if let Some((first, _)) = seen {
            errors.again(entry.at, *first, |earlier| {
                format!("`{key}` is given twice; the first time is on line {earlier}")
            });
            continue;
        }
        let yes = word(&crate::FLIPS)(&entry.value);
        if yes.is_none() {
            errors.add(
                entry.at,
                format!("`{key}` takes one of the words `yes` and `no`, without quotes"),
            );
        }
        *seen = Some((entry.at, yes.unwrap_or(false)));
    }
    let [(_, repeat), (_, while_locked)] = given;
    let while_locked = while_locked.filter(|(_, yes)| *yes).map(|(at, _)| at);
    let action = match (action, while_locked) {
        (Some(Action::Run(argv)), Some(_)) => Some(Action::RunWhileLocked(argv)),
        (Some(_), Some(at)) => {
            errors.add(at, WHILE_LOCKED_RUNS);
            None
        }
        (action, _) => action,
    };
    if node.children.is_some() {
        errors.add(node.at, "`bind` takes no block");
    }
    if errors.count == before {
        action.map(|action| Bound {
            action,
            repeat: repeat.is_some_and(|(_, yes)| yes),
            while_locked,
        })
    } else {
        None
    }
}

fn key_of(node: &Node, errors: &mut Errors<'_>) -> Option<Chord> {
    match node.entries.first() {
        Some(entry) if entry.key.is_none() => match &entry.value {
            Value::Text(text) => {
                let found = chord(text);
                if found.is_none() {
                    errors.add(entry.at, KEYS_TAKE);
                }
                found
            }
            _ => {
                errors.add(entry.at, KEYS_TAKE);
                None
            }
        },
        _ => {
            errors.add(node.at, KEYS_TAKE);
            None
        }
    }
}

fn key_lines(node: &Node, lines: &mut usize, errors: &mut Errors<'_>) -> Vec<Line> {
    let mut found = Vec::new();
    let Some(children) = &node.children else {
        return found;
    };
    for child in children {
        *lines += 1;
        if *lines > MAX_KEY_LINES {
            errors.add(
                child.at,
                format!("the file has more than {MAX_KEY_LINES} `bind` and `unbind` lines"),
            );
            return found;
        }
        let line = match child.name.as_str() {
            "bind" => {
                let chord = key_of(child, errors);
                let action = action(child, errors);
                let bound = chord.zip(action);
                if let Some((chord, bound)) = &bound
                    && let Some(at) = bound.while_locked
                    && !works_while_locked(chord.keysym)
                {
                    errors.add(at, WHILE_LOCKED_KEYS);
                }
                bound.map(|(chord, bound)| KeyLine::Bind {
                    chord,
                    action: bound.action,
                    repeat: bound.repeat,
                })
            }
            "unbind" => {
                let chord = key_of(child, errors);
                if child.entries.len() != 1 || child.children.is_some() {
                    errors.add(
                        child.at,
                        "`unbind` takes one key in quotes and nothing else",
                    );
                    None
                } else {
                    chord.map(KeyLine::Unbind)
                }
            }
            _ => {
                errors.add(
                    child.at,
                    format!(
                        "a `{}` block holds only `bind` and `unbind` lines, not `{}`",
                        node.name, child.name
                    ),
                );
                None
            }
        };
        if let Some(key) = line {
            found.push(Line { at: child.at, key });
        }
    }
    found
}

fn resolved(settings: &WmSettings, errors: &mut Errors<'_>) {
    let modifier = settings.modifier.unwrap_or(Modifier::Super);
    for mode in &settings.modes {
        let mut seen: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for line in &mode.lines {
            let chord = match &line.key {
                KeyLine::Bind { chord, .. } | KeyLine::Unbind(chord) => *chord,
            };
            let keys = (chord.keysym, chord.modifiers_with(modifier));
            if let KeyLine::Bind { .. } = &line.key
                && let Some(why) = bach_s_own(keys.0, keys.1)
            {
                errors.add(
                    line.at,
                    format!("Bach keeps this key for itself and never gives it to bach-wm: {why}"),
                );
            }
            match seen.get(&keys) {
                Some(first) => errors.again(line.at, *first, |earlier| {
                    format!(
                        "this key is given twice in this block, once Mod is read as the modifier; the first time is on line {earlier}"
                    )
                }),
                None => {
                    seen.insert(keys, line.at);
                }
            }
        }
    }
}

fn argv(command: Command) -> Vec<String> {
    std::iter::once(command.program)
        .chain(command.args)
        .collect()
}

fn settings(nodes: &[Node], errors: &mut Errors<'_>) -> WmSettings {
    let mut settings = WmSettings::default();
    let nodes = version_first(nodes, errors);
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut modes: BTreeMap<&str, usize> = BTreeMap::new();
    let mut tied: BTreeMap<u32, usize> = BTreeMap::new();
    let mut pads: BTreeMap<&str, usize> = BTreeMap::new();
    let mut lines = 0;
    for node in nodes {
        if node.name == "workspaces" {
            workspaces(node, &mut tied, &mut settings, errors);
            continue;
        }
        if node.name == "rule" {
            if settings.rules.len() >= MAX_RULES {
                errors.add(node.at, format!("the file has more than {MAX_RULES} rules"));
                continue;
            }
            settings.rules.push(rule(node, errors));
            continue;
        }
        if let "autostart" | "autostart-always" = node.name.as_str() {
            if settings.autostart.len() + settings.autostart_always.len() >= MAX_AUTOSTART {
                errors.add(
                    node.at,
                    format!("the file starts more than {MAX_AUTOSTART} programs by itself"),
                );
                continue;
            }
            let list = if node.name == "autostart" {
                &mut settings.autostart
            } else {
                &mut settings.autostart_always
            };
            list.push(command(node, errors).map(argv).unwrap_or_default());
            continue;
        }
        if node.name == "scratchpad" {
            let Some((name, program)) = started_pad(node) else {
                errors.add(node.at, SCRATCHPAD_TAKES);
                continue;
            };
            if let Some(first) = pads.get(name) {
                errors.again(node.at, *first, |earlier| {
                    format!("the scratchpad `{name}` is given twice; the first time is on line {earlier}")
                });
                continue;
            }
            if pads.len() >= MAX_SCRATCHPADS {
                errors.add(
                    node.at,
                    format!("the file has more than {MAX_SCRATCHPADS} `scratchpad` lines"),
                );
                continue;
            }
            pads.insert(name, node.at);
            settings.scratchpads.insert(name.to_string(), program);
            continue;
        }
        if node.name == "mode" {
            let name = match (node.entries.as_slice(), &node.children) {
                ([entry], Some(_)) if entry.key.is_none() => match &entry.value {
                    Value::Text(text) if mode_name(text) && text != DEFAULT_MODE => Some(text),
                    _ => None,
                },
                _ => None,
            };
            let Some(name) = name else {
                errors.add(node.at, MODE_BLOCK);
                continue;
            };
            if let Some(first) = modes.get(name.as_str()) {
                errors.again(node.at, *first, |earlier| {
                    format!("mode `{name}` is given twice; the first time is on line {earlier}")
                });
                continue;
            }
            if modes.len() >= MAX_MODES {
                errors.add(node.at, format!("the file has more than {MAX_MODES} modes"));
                continue;
            }
            modes.insert(name.as_str(), node.at);
            let found = key_lines(node, &mut lines, errors);
            settings.modes.push(ModeKeys {
                name: name.clone(),
                at: node.at,
                lines: found,
            });
            continue;
        }
        if let Some(first) = seen.get(node.name.as_str()) {
            errors.again(node.at, *first, |earlier| {
                format!(
                    "`{}` is set twice; the first time is on line {earlier}",
                    node.name
                )
            });
            continue;
        }
        match node.name.as_str() {
            "version" => {
                errors.add(node.at, "`version` is the first setting and is given once");
                continue;
            }
            "modifier" => settings.modifier = leaf(node, MODIFIER_TAKES, errors, word(&MODIFIERS)),
            "terminal" => {
                settings.terminal = command(node, errors).map(argv);
            }
            "gaps" => settings.gaps = gaps(node, errors),
            "motion" => settings.motion = leaf(node, MOTION_TAKES, errors, word(&MOTIONS)),
            "animations" => settings.animations = animations(node, errors),
            "focus" => settings.focus = leaf(node, FOCUS_TAKES, errors, word(&FOCUSES)),
            "layout" => settings.layout = leaf(node, LAYOUT_TAKES, errors, word(&LAYOUTS)),
            "mouse-follows-focus" => {
                settings.mouse_follows_focus =
                    leaf(node, MOUSE_FOLLOWS_FOCUS_TAKES, errors, word(&crate::FLIPS));
            }
            "back-and-forth" => {
                settings.back_and_forth =
                    leaf(node, BACK_AND_FORTH_TAKES, errors, word(&crate::FLIPS));
            }
            "workspace-swipe" => {
                settings.workspace_swipe = leaf(node, WORKSPACE_SWIPE_TAKES, errors, swipe);
            }
            "overview-swipe" => {
                settings.overview_swipe = leaf(node, OVERVIEW_SWIPE_TAKES, errors, swipe);
            }
            "overview-layouts" => {
                settings.overview_layouts =
                    leaf(node, OVERVIEW_LAYOUTS_TAKES, errors, card_layouts);
            }
            "layout-toast" => settings.layout_toast = layout_toast(node, errors),
            "no-default-keys" => {
                if node.entries.is_empty() && node.children.is_none() {
                    settings.no_default_keys = true;
                } else {
                    errors.add(node.at, NO_DEFAULT_KEYS_TAKES);
                }
            }
            "keys" => {
                if node.children.is_none() || !node.entries.is_empty() {
                    errors.add(node.at, KEYS_BLOCK);
                } else {
                    let found = key_lines(node, &mut lines, errors);
                    settings.modes.insert(
                        0,
                        ModeKeys {
                            name: DEFAULT_MODE.to_string(),
                            at: node.at,
                            lines: found,
                        },
                    );
                }
            }
            _ if settings.looks.takes(node, errors) => {}
            _ => {
                errors.add(node.at, format!("bach-wm has no setting `{}`", node.name));
                continue;
            }
        }
        seen.insert(node.name.as_str(), node.at);
    }
    let mut pads: Vec<(&str, usize)> = pads.into_iter().collect();
    pads.sort_by_key(|(_, at)| *at);
    for (name, at) in pads {
        let used = settings.rules.iter().enumerate().any(|(at, rule)| {
            let later = settings.rules.get(at + 1..).unwrap_or_default();
            matches!(&rule.wanted.place, Some(Place::Scratchpad(ruled)) if ruled == name)
                && rule.places_a_main_window(later)
        });
        if !used {
            errors.add(
                at,
                format!(
                    "no rule leaves a window that is no dialog in the scratchpad `{name}`, so its program would start anew with each press; add one such as `rule {{ match app-id=\"spotify\"; scratchpad \"{name}\"; }}`"
                ),
            );
        }
    }
    if let Some(Swipe::Fingers(_)) = settings.overview_swipe
        && settings.overview_swipe == settings.workspace_swipe
    {
        let lines = ["workspace-swipe", "overview-swipe"].map(|name| seen.get(name).copied());
        errors.add(
            lines.into_iter().flatten().max().unwrap_or(0),
            SWIPES_DIFFER,
        );
    }
    resolved(&settings, errors);
    settings
}

#[cfg(test)]
mod templates;
#[cfg(test)]
mod tests;
