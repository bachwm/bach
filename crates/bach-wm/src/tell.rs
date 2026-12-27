use std::collections::BTreeSet;
use std::fmt::{self, Write};
use std::path::PathBuf;

use bach_wm_model::geometry::Rect;
use bach_wm_model::rules::Rule;
use bach_wm_model::state::{MonitorState, RuledWindow, State, WindowState, WorkspaceState};
use bach_wm_model::{
    Animations, Border, Halo, Layout, Motion, Pace, PassStyle, Settings, Showing, Style, keys,
};

use crate::json::Json;
use crate::talk::{Answer, MAX_ANSWER};

pub const JSON: &str = "--json";
pub const QUESTIONS: [(&str, Question); 6] = [
    ("windows", Question::Windows),
    ("workspaces", Question::Workspaces),
    ("monitors", Question::Monitors),
    ("mode", Question::Mode),
    ("settings", Question::Settings),
    ("rules", Question::Rules),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    Windows,
    Workspaces,
    Monitors,
    Mode,
    Settings,
    Rules,
}

pub fn question(words: &[String]) -> Option<(Question, bool)> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (name, json) = match words.as_slice() {
        [name] => (*name, false),
        [JSON, name] | [name, JSON] => (*name, true),
        _ => return None,
    };
    named(name).map(|question| (question, json))
}

pub fn named(name: &str) -> Option<Question> {
    QUESTIONS
        .iter()
        .find(|(written, _)| *written == name)
        .map(|(_, question)| *question)
}

fn field(state: &State, topic: Question) -> Option<(&'static str, Json)> {
    match topic {
        Question::Windows => Some(("windows", Json::list(&state.windows, window_json))),
        Question::Workspaces => Some(("workspaces", Json::list(&state.workspaces, workspace_json))),
        Question::Monitors => Some(("monitors", Json::list(&state.monitors, monitor_json))),
        Question::Mode => Some(("mode", state.mode.as_str().into())),
        Question::Settings | Question::Rules => None,
    }
}

pub fn watched(state: &State, topics: &[Question]) -> Answer {
    let fields = topics.iter().filter_map(|topic| field(state, *topic));
    let json = Json::Object(fields.collect());
    bounded(|line| writeln!(line, "{json}"))
}

pub fn refusal(words: &[String], why: String) -> String {
    let first = words.iter().find(|word| *word != JSON);
    let name = first.map_or("", String::as_str);
    if bach_config::wm::is_action(name) {
        return why;
    }
    if named(name).is_some() {
        return format!("`{name}` is a question and takes nothing but `{JSON}`");
    }
    let questions: Vec<String> = QUESTIONS
        .iter()
        .map(|(written, _)| format!("`{written}`"))
        .collect();
    format!(
        "{why}; the questions are {}, and `watch` follows what changes",
        questions.join(", ")
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    BuiltIn,
    Usual,
    UsualRefused {
        problems: Vec<String>,
    },
    Read,
    Gone,
    Refused {
        kept: bool,
        problems: Vec<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub file: Option<PathBuf>,
    pub usual: Option<PathBuf>,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Windows(Vec<WindowState>),
    Workspaces(Vec<WorkspaceState>),
    Monitors(Vec<MonitorState>),
    Mode(String),
    Settings(Box<Settings>, Standing),
    Rules(Vec<RuledWindow>, Vec<Rule>),
}

struct Bounded {
    text: String,
    most: usize,
}

impl Write for Bounded {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        if part.len() > self.most.saturating_sub(self.text.len()) {
            return Err(fmt::Error);
        }
        self.text.push_str(part);
        Ok(())
    }
}

fn bounded(write: impl FnOnce(&mut Bounded) -> fmt::Result) -> Answer {
    let mut answer = Bounded {
        text: String::new(),
        most: MAX_ANSWER,
    };
    match write(&mut answer) {
        Ok(()) => Ok(answer.text),
        Err(_) => Err(format!("the answer is longer than {MAX_ANSWER} bytes")),
    }
}

impl Told {
    pub fn written(&self, json: bool) -> Answer {
        bounded(|answer| {
            if json {
                writeln!(answer, "{}", self.json())
            } else {
                self.text(answer)
            }
        })
    }

    pub fn json(&self) -> Json {
        match self {
            Told::Windows(windows) => Json::list(windows, window_json),
            Told::Workspaces(workspaces) => Json::list(workspaces, workspace_json),
            Told::Monitors(monitors) => Json::list(monitors, monitor_json),
            Told::Mode(mode) => mode.as_str().into(),
            Told::Settings(settings, standing) => settings_json(settings, standing),
            Told::Rules(windows, rules) => Json::list(windows, |window| ruled_json(window, rules)),
        }
    }

    fn text(&self, text: &mut impl Write) -> fmt::Result {
        match self {
            Told::Windows(windows) => in_lines(windows_text(windows), text),
            Told::Workspaces(workspaces) => in_lines(workspaces.iter().map(workspace_text), text),
            Told::Monitors(monitors) => in_lines(monitors.iter().flat_map(monitor_text), text),
            Told::Mode(mode) => in_lines([mode.clone()], text),
            Told::Settings(settings, standing) => in_lines(settings_text(settings, standing), text),
            Told::Rules(windows, rules) => in_lines(rules_text(windows, rules), text),
        }
    }
}

fn in_lines(lines: impl IntoIterator<Item = String>, text: &mut impl Write) -> fmt::Result {
    let clean = |line: String| line.replace(char::is_control, "\u{FFFD}");
    lines
        .into_iter()
        .try_for_each(|line| writeln!(text, "{}", clean(line)))
}

fn rect_json(rect: Rect) -> Json {
    Json::object([
        ("x", rect.x.into()),
        ("y", rect.y.into()),
        ("width", rect.width.into()),
        ("height", rect.height.into()),
    ])
}

fn window_json(window: &WindowState) -> Json {
    Json::object([
        ("id", window.number.into()),
        ("app_id", window.app_id.as_str().into()),
        ("title", window.title.as_str().into()),
        ("parent", window.parent.into()),
        ("workspace", window.workspace.into()),
        ("monitor", window.monitor.as_deref().into()),
        ("shown", window.shown.into()),
        ("focused", window.focused.into()),
        ("floating", window.floating.into()),
        ("fullscreen", window.fullscreen.into()),
        ("fake_fullscreen", window.fake_fullscreen.into()),
        ("maximized", window.maximized.into()),
        ("pinned", window.pinned.into()),
        ("urgent", window.urgent.into()),
        ("x11", window.x11.into()),
        ("scratchpad", window.scratchpad.as_deref().into()),
        ("behind", window.behind.into()),
        ("rect", window.rect.map_or(Json::Null, rect_json)),
        ("spot", window.spot.map_or(Json::Null, rect_json)),
        ("stack", window.stack.into()),
        ("process", window.process.into()),
    ])
}

fn workspace_json(workspace: &WorkspaceState) -> Json {
    Json::object([
        ("number", workspace.number.into()),
        ("name", workspace.name.as_deref().into()),
        ("given_name", workspace.given_name.as_deref().into()),
        ("monitor", workspace.monitor.as_deref().into()),
        ("monitor_index", workspace.monitor_index.into()),
        ("shown", workspace.shown.into()),
        ("focused", workspace.focused.into()),
        ("urgent", workspace.urgent.into()),
        ("layout", layout_word(workspace.layout).into()),
        ("windows", workspace.windows.into()),
    ])
}

fn monitor_json(monitor: &MonitorState) -> Json {
    Json::object([
        ("name", monitor.name.as_deref().into()),
        ("own_name", monitor.own_name.as_deref().into()),
        ("workspace", monitor.workspace.into()),
        ("focused", monitor.focused.into()),
        ("held", monitor.held.into()),
        ("rect", rect_json(monitor.rect)),
        ("free", rect_json(monitor.free)),
    ])
}

fn ruled_json(window: &RuledWindow, rules: &[Rule]) -> Json {
    Json::object([
        ("id", window.number.into()),
        ("app_id", window.app_id.as_str().into()),
        ("title", window.title.as_str().into()),
        ("dialog", window.dialog.into()),
        ("at_startup", window.at_startup.into()),
        ("x11", window.x11.into()),
        (
            "lines",
            Json::list(&window.lines(rules), |line| (*line).into()),
        ),
    ])
}

fn settings_json(settings: &Settings, standing: &Standing) -> Json {
    let (state, problems) = match &standing.how {
        How::BuiltIn => ("built-in", [].as_slice()),
        How::Usual => ("default", [].as_slice()),
        How::UsualRefused { problems } => ("built-in", problems.as_slice()),
        How::Read => ("read", [].as_slice()),
        How::Gone => ("gone", [].as_slice()),
        How::Refused { problems, .. } => ("refused", problems.as_slice()),
    };
    let before = matches!(standing.how, How::Gone | How::Refused { kept: true, .. });
    let border = &settings.look.border;
    let hex = |argb: u32| Json::from(colour(argb).as_str());
    let written = |file: &Option<PathBuf>| file.as_ref().map(|file| file.display().to_string());
    let (file, usual) = (written(&standing.file), written(&standing.usual));
    let ties = settings.ties.iter().map(|(number, monitor)| {
        Json::object([
            ("workspace", (*number).into()),
            ("monitor", monitor.as_str().into()),
        ])
    });
    let layouts = settings.layouts.iter().map(|(number, layout)| {
        Json::object([
            ("workspace", (*number).into()),
            ("layout", layout_word(*layout).into()),
        ])
    });
    let scratchpads = settings.scratchpads.iter().map(|(name, program)| {
        Json::object([
            ("name", name.as_str().into()),
            ("program", Json::list(program, |word| word.as_str().into())),
        ])
    });
    let modes = modes(settings)
        .into_iter()
        .map(|(name, keys)| Json::object([("name", name.as_str().into()), ("keys", keys.into())]));
    Json::object([
        ("file", file.as_deref().into()),
        ("default", usual.as_deref().into()),
        ("state", state.into()),
        ("kept", before.into()),
        (
            "problems",
            Json::list(problems, |line| line.as_str().into()),
        ),
        ("modifier", modifier_word(settings.modifier).into()),
        ("layout", layout_word(settings.layout).into()),
        ("focus_follows_mouse", settings.focus_follows_mouse.into()),
        ("mouse_follows_focus", settings.mouse_follows_focus.into()),
        (
            "gaps",
            Json::object([
                ("inner", settings.gaps_inner.into()),
                ("outer", settings.gaps_outer.into()),
            ]),
        ),
        (
            "border",
            Json::object([
                ("width", border.width.into()),
                ("focused", hex(border.focused.from)),
                ("focused_to", hex(border.focused.to)),
                ("other", hex(border.other.from)),
                ("other_to", hex(border.other.to)),
                ("angle", border.angle.into()),
            ]),
        ),
        ("corners", settings.look.corners.into()),
        ("shadow", halo_json(&settings.look.shadow, true)),
        ("glow", halo_json(&settings.look.glow, false)),
        (
            "opacity",
            Json::object([
                ("focused", settings.look.opacity.focused.into()),
                ("unfocused", settings.look.opacity.other.into()),
            ]),
        ),
        (
            "dim",
            Json::object([("unfocused", settings.look.dimming.into())]),
        ),
        (
            "blur",
            Json::object([
                ("behind", behind_word(settings).into()),
                ("size", settings.look.blur.into()),
            ]),
        ),
        ("motion", motion_word(settings.motion).into()),
        ("animations", animations_json(&settings.animations)),
        ("back_and_forth", settings.back_and_forth.into()),
        (
            "workspace_swipe",
            settings.workspace_swipe.unwrap_or(0).into(),
        ),
        (
            "overview_swipe",
            settings.overview_swipe.unwrap_or(0).into(),
        ),
        (
            "overview_layouts",
            settings
                .overview_layouts
                .map_or("off", Showing::word)
                .into(),
        ),
        (
            "layout_toast",
            settings.toast.map_or(Json::Null, |toast| {
                Json::object([
                    ("show", toast.show.word().into()),
                    ("all", toast.all.into()),
                    ("at", toast.at.word().into()),
                    ("ms", toast.ms.into()),
                ])
            }),
        ),
        ("ties", Json::List(ties.collect())),
        ("layouts", Json::List(layouts.collect())),
        ("modes", Json::List(modes.collect())),
        ("rules", settings.rules.len().into()),
        ("autostart", programs_json(&settings.autostart)),
        (
            "autostart_always",
            programs_json(&settings.autostart_always),
        ),
        ("scratchpads", Json::List(scratchpads.collect())),
    ])
}

fn behind_word(settings: &Settings) -> &'static str {
    match (settings.look.blur, settings.look.real_blur) {
        (0, _) => "nothing",
        (_, false) => "wallpaper",
        (_, true) => "everything",
    }
}

fn motion_word(motion: Motion) -> &'static str {
    match motion {
        Motion::Full => "full",
        Motion::Reduced => "reduced",
        Motion::Off => "off",
    }
}

fn animations_json(all: &Animations) -> Json {
    let open = styled_fields(all.open, all.opens, "pop-in", "from");
    let close = styled_fields(all.close, all.closes, "pop-out", "to");
    let mut workspace = pace_fields(all.workspace);
    if all.workspace.is_some() {
        workspace.push(("style", passing_word(all.passes).into()));
    }
    Json::object([
        ("move", Json::Object(pace_fields(all.moves))),
        ("open", Json::Object(open)),
        ("close", Json::Object(close)),
        ("fade", Json::Object(pace_fields(all.fade))),
        ("border_color", Json::Object(pace_fields(all.border_color))),
        ("workspace", Json::Object(workspace)),
    ])
}

fn styled_fields(
    pace: Option<Pace>,
    style: Style,
    pops: &'static str,
    key: &'static str,
) -> Vec<(&'static str, Json)> {
    let mut fields = pace_fields(pace);
    if pace.is_some() {
        match style {
            Style::Fade => fields.push(("style", "fade".into())),
            Style::Pop { share } => {
                fields.push(("style", pops.into()));
                fields.push((key, share.into()));
            }
        }
    }
    fields
}

fn passing_word(style: PassStyle) -> &'static str {
    match style {
        PassStyle::Slide => "slide",
        PassStyle::Fade => "fade",
    }
}

fn animations_text(all: &Animations) -> String {
    let mut workspace = pace_text(all.workspace);
    if all.workspace.is_some() {
        workspace = format!("{workspace} style={}", passing_word(all.passes));
    }
    format!(
        "animations {{ move {}; open {}; close {}; fade {}; border-color {}; workspace {workspace}; }}",
        pace_text(all.moves),
        styled_text(all.open, all.opens, "pop-in from"),
        styled_text(all.close, all.closes, "pop-out to"),
        pace_text(all.fade),
        pace_text(all.border_color)
    )
}

fn styled_text(pace: Option<Pace>, style: Style, pops: &str) -> String {
    let text = pace_text(pace);
    match style {
        _ if pace.is_none() => text,
        Style::Fade => format!("{text} style=fade"),
        Style::Pop { share } => format!("{text} style={pops}={share}"),
    }
}

fn pace_fields(pace: Option<Pace>) -> Vec<(&'static str, Json)> {
    match pace {
        None => vec![("pace", "off".into())],
        Some(Pace::Spring { ms, bounce }) => vec![
            ("pace", "spring".into()),
            ("ms", ms.into()),
            ("bounce", bounce.into()),
        ],
        Some(Pace::Curve { ms, ease }) => vec![
            ("pace", "curve".into()),
            ("ms", ms.into()),
            ("ease", ease_text(ease).as_str().into()),
        ],
    }
}

fn pace_text(pace: Option<Pace>) -> String {
    match pace {
        None => "off".to_string(),
        Some(Pace::Spring { ms, bounce }) => format!("spring ms={ms} bounce={bounce}"),
        Some(Pace::Curve { ms, ease }) => {
            format!("curve ms={ms} ease=\"{}\"", ease_text(ease))
        }
    }
}

fn ease_text(ease: [i32; 4]) -> String {
    ease.map(|share| {
        let minus = if share < 0 { "-" } else { "" };
        let share = share.unsigned_abs();
        let part = format!("{:03}", share % 1000);
        match part.trim_end_matches('0') {
            "" => format!("{minus}{}", share / 1000),
            part => format!("{minus}{}.{part}", share / 1000),
        }
    })
    .join(" ")
}

fn blur_text(settings: &Settings) -> String {
    let behind = behind_word(settings);
    match settings.look.blur {
        0 => format!("blur behind={behind}"),
        size => format!("blur behind={behind} size={size}"),
    }
}

fn modifier_word(modifier: u32) -> &'static str {
    match modifier {
        keys::ALT => "alt",
        keys::CTRL => "ctrl",
        _ => "super",
    }
}

fn programs_json(programs: &[Vec<String>]) -> Json {
    Json::list(programs, |argv| {
        Json::list(argv, |word| word.as_str().into())
    })
}

fn layout_word(layout: Layout) -> &'static str {
    match layout {
        Layout::Dwindle => "dwindle",
        Layout::Master => "master",
        Layout::Scrolling => "scrolling",
    }
}

fn colour(argb: u32) -> String {
    format!("#{:06x}", argb & 0x00ff_ffff)
}

fn strength(halo: &Halo) -> u32 {
    ((halo.color >> 24) * 100 + 127) / 255
}

fn halo_json(halo: &Halo, moves: bool) -> Json {
    let mut entries = vec![
        ("size", halo.size.into()),
        ("color", Json::from(colour(halo.color).as_str())),
        ("strength", strength(halo).into()),
    ];
    if moves {
        entries.extend([("x", halo.x.into()), ("y", halo.y.into())]);
    }
    Json::Object(entries)
}

fn halo_text(name: &str, halo: &Halo, moves: bool) -> String {
    let mut text = format!("{name} size={}", halo.size);
    if halo.size != 0 {
        let _ = write!(
            text,
            " color=\"{}\" strength={}",
            colour(halo.color),
            strength(halo)
        );
        if moves {
            let _ = write!(text, " x={} y={}", halo.x, halo.y);
        }
    }
    text
}

fn border_text(border: &Border) -> String {
    let mut text = format!("border width={}", border.width);
    for (name, shade) in [("focused", border.focused), ("other", border.other)] {
        let _ = write!(text, " {name}=\"{}\"", colour(shade.from));
        if shade.to != shade.from {
            let _ = write!(text, " {name}-to=\"{}\"", colour(shade.to));
        }
    }
    let _ = write!(text, " angle={}", border.angle);
    text
}

fn swipe_text(name: &str, fingers: Option<u32>) -> String {
    let fingers = fingers.map_or("off".to_string(), |fingers| fingers.to_string());
    format!("{name} {fingers}")
}

fn modes(settings: &Settings) -> Vec<(String, usize)> {
    let mut modes: Vec<(String, usize)> = settings
        .bindings
        .modes()
        .map(|name| (name.to_string(), 0))
        .collect();
    for (_, mode, _) in settings.bindings.keys() {
        if let Some((_, keys)) = modes.iter_mut().find(|(name, _)| name == mode) {
            *keys += 1;
        }
    }
    modes
}

fn rect_text(rect: Rect) -> String {
    format!("{}x{} at {},{}", rect.width, rect.height, rect.x, rect.y)
}

fn id_text(number: Option<u64>) -> String {
    number.map_or("-".to_string(), |number| number.to_string())
}

fn joined(first: &str, flags: &[(bool, &str)], last: Option<String>) -> String {
    let flags = flags.iter().filter(|(on, _)| *on).map(|(_, word)| *word);
    let mut words: Vec<String> = std::iter::once(first)
        .chain(flags)
        .map(ToString::to_string)
        .collect();
    words.extend(last);
    words.join(", ")
}

fn on(monitor: Option<&String>) -> String {
    monitor.map_or(String::new(), |monitor| format!(" on {monitor}"))
}

fn stands_in(window: &WindowState) -> (Option<u32>, Option<&str>) {
    let pad = window.scratchpad.as_deref();
    (window.workspace, pad.filter(|_| window.workspace.is_none()))
}

fn pad_text(pad: &str) -> String {
    if pad.is_empty() {
        "scratchpad".to_string()
    } else {
        format!("scratchpad {pad}")
    }
}

fn windows_text(windows: &[WindowState]) -> impl Iterator<Item = String> {
    let before = windows.iter().map(|window| Some(stands_in(window)));
    let before = std::iter::once(None).chain(before);
    windows.iter().zip(before).flat_map(|(window, before)| {
        let begins = before != Some(stands_in(window));
        let head = begins.then(|| match window.workspace {
            Some(number) => {
                let mut here = windows.iter().filter(|one| one.workspace == Some(number));
                let shown = here.any(|one| one.shown);
                let hidden = if shown { "" } else { ", not shown" };
                let monitor = on(window.monitor.as_ref());
                format!("workspace {number}{monitor}{hidden}")
            }
            None => pad_text(window.scratchpad.as_deref().unwrap_or_default()),
        });
        head.into_iter().chain([window_text(window)])
    })
}

fn window_text(window: &WindowState) -> String {
    let dialog = window.parent.map(|parent| format!("a dialog of {parent}"));
    let pad = window.scratchpad.as_deref().map(pad_text);
    let pad = pad.filter(|_| window.workspace.is_some());
    let pad = pad.map(|pad| format!("of the {pad}"));
    let behind = window.behind.map(|front| format!("behind {front}"));
    let flags = [
        (window.focused, "focused"),
        (behind.is_some(), behind.as_deref().unwrap_or_default()),
        (dialog.is_some(), dialog.as_deref().unwrap_or_default()),
        (window.fullscreen, "fullscreen"),
        (window.fake_fullscreen, "fake fullscreen"),
        (window.maximized, "maximized"),
        (window.pinned, "pinned"),
        (pad.is_some(), pad.as_deref().unwrap_or_default()),
        (window.urgent, "asks for attention"),
        (window.x11, "X11"),
    ];
    let first = if window.floating { "floating" } else { "tiled" };
    format!(
        "  {}  {:?}  {:?}  {}",
        id_text(window.number),
        window.app_id,
        window.title,
        joined(first, &flags, window.rect.map(rect_text))
    )
}

fn workspace_text(workspace: &WorkspaceState) -> String {
    let flags = [
        (workspace.shown, "shown"),
        (workspace.focused, "focused"),
        (workspace.urgent, "asks for attention"),
    ];
    let windows = match workspace.windows {
        1 => "1 window".to_string(),
        count => format!("{count} windows"),
    };
    let name = workspace.name.as_ref();
    format!(
        "{}{}{}: {}",
        workspace.number,
        name.map(|name| format!(" {name:?}")).unwrap_or_default(),
        on(workspace.monitor.as_ref()),
        joined(layout_word(workspace.layout), &flags, Some(windows))
    )
}

fn monitor_text(monitor: &MonitorState) -> Vec<String> {
    let mut line = monitor.name.clone().unwrap_or("a monitor".to_string());
    if let Some(own) = monitor.own_name.as_ref().filter(|own| **own != line) {
        let _ = write!(line, " ({own})");
    }
    let shows = monitor
        .workspace
        .map(|number| format!("shows workspace {number}"));
    let flags = [
        (monitor.focused, "focused"),
        (monitor.held, "unplugged a moment ago"),
    ];
    let mut lines = vec![format!(
        "{line}: {}",
        joined(&rect_text(monitor.rect), &flags, shows)
    )];
    if monitor.free != monitor.rect {
        lines.push(format!("  free of bars: {}", rect_text(monitor.free)));
    }
    lines
}

fn settings_text(settings: &Settings, standing: &Standing) -> Vec<String> {
    let file = match &standing.file {
        Some(file) => file.display().to_string(),
        None => "the settings file".to_string(),
    };
    let usual = match &standing.usual {
        Some(usual) => format!("the default settings of {}", usual.display()),
        None => "the built-in settings".to_string(),
    };
    let with = |line: String, problems: &[String]| {
        let mut lines = vec![line];
        lines.extend(problems.iter().map(|problem| format!("  {problem}")));
        lines
    };
    let mut lines = match &standing.how {
        How::BuiltIn | How::Usual if standing.file.is_none() => {
            vec![format!("{usual} are used: there is no folder for a file")]
        }
        How::BuiltIn | How::Usual => vec![format!("{usual} are used: {file} does not exist")],
        How::UsualRefused { problems } => with(
            format!(
                "{usual} are used: {file} does not exist, and the default settings have mistakes"
            ),
            problems,
        ),
        How::Read => vec![format!("the settings of {file} are used")],
        How::Gone => vec![format!("{file} is gone; the settings from before are used")],
        How::Refused { kept, problems } => {
            let used = if *kept && standing.usual.is_none() {
                "the settings from before"
            } else {
                &usual
            };
            with(format!("{file} was not taken; {used} are used"), problems)
        }
    };
    let yes = |on: bool| if on { "yes" } else { "no" };
    let focus = if settings.focus_follows_mouse {
        "follows-mouse"
    } else {
        "click"
    };
    lines.extend([
        format!("modifier {}", modifier_word(settings.modifier)),
        format!("layout {}", layout_word(settings.layout)),
        format!("focus {focus}"),
        format!("mouse-follows-focus {}", yes(settings.mouse_follows_focus)),
        format!(
            "gaps inner={} outer={}",
            settings.gaps_inner, settings.gaps_outer
        ),
        border_text(&settings.look.border),
        format!("corners radius={}", settings.look.corners),
        halo_text("shadow", &settings.look.shadow, true),
        halo_text("glow", &settings.look.glow, false),
        format!(
            "opacity focused={} unfocused={}",
            settings.look.opacity.focused, settings.look.opacity.other
        ),
        format!("dim unfocused={}", settings.look.dimming),
        blur_text(settings),
        format!("motion {}", motion_word(settings.motion)),
        animations_text(&settings.animations),
        format!("back-and-forth {}", yes(settings.back_and_forth)),
        swipe_text("workspace-swipe", settings.workspace_swipe),
        swipe_text("overview-swipe", settings.overview_swipe),
        format!(
            "overview-layouts {}",
            settings.overview_layouts.map_or("off", Showing::word)
        ),
        settings
            .toast
            .map_or("layout-toast off".to_string(), |toast| {
                format!(
                    "layout-toast show={} all={} at={} ms={}",
                    toast.show.word(),
                    yes(toast.all),
                    toast.at.word(),
                    toast.ms
                )
            }),
    ]);
    let numbers: BTreeSet<&u32> = settings
        .ties
        .keys()
        .chain(settings.layouts.keys())
        .collect();
    for number in numbers {
        let mut line = format!("workspaces {number}");
        if let Some(monitor) = settings.ties.get(number) {
            line.push_str(&format!(" monitor={monitor:?}"));
        }
        if let Some(layout) = settings.layouts.get(number) {
            line.push_str(&format!(" layout={}", layout_word(*layout)));
        }
        lines.push(line);
    }
    for (name, keys) in modes(settings) {
        lines.push(format!("mode {name:?}: {keys} keys"));
    }
    lines.push(match settings.rules.len() {
        1 => "1 rule".to_string(),
        count => format!("{count} rules"),
    });
    for (name, programs) in [
        ("autostart", &settings.autostart),
        ("autostart-always", &settings.autostart_always),
    ] {
        for argv in programs {
            lines.push(format!("{name} {}", quoted(argv)));
        }
    }
    for (name, program) in &settings.scratchpads {
        lines.push(format!("scratchpad {name:?} {}", quoted(program)));
    }
    lines
}

fn quoted(words: &[String]) -> String {
    let words: Vec<String> = words.iter().map(|word| format!("{word:?}")).collect();
    words.join(" ")
}

fn rules_text(windows: &[RuledWindow], rules: &[Rule]) -> impl Iterator<Item = String> {
    let told = windows.iter().map(move |window| {
        let kind = if window.dialog { "dialog" } else { "main" };
        let startup = if window.at_startup {
            " at-startup=yes"
        } else {
            ""
        };
        let x11 = if window.x11 { " x11=yes" } else { "" };
        let lines = window.lines(rules);
        let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
        let fits = match lines.as_slice() {
            [] => "no rule".to_string(),
            [line] => format!("the rule on line {line}"),
            _ => format!("the rules on lines {}", lines.join(", ")),
        };
        format!(
            "{}  app-id={:?} title={:?} window={kind}{startup}{x11}: {fits}",
            id_text(window.number),
            window.app_id,
            window.title
        )
    });
    let none = rules.is_empty();
    none.then(|| "the settings have no rules".to_string())
        .into_iter()
        .chain(told)
}

#[cfg(test)]
mod tests;
