use std::ffi::OsString;
use std::path::{Path, PathBuf};

use bach_config::Error;
use bach_config::wm::{
    self, AnimationsSetting, CardLayouts, Focus, KeyLine, Modifier, PaceSetting, PopStyle,
    StyledSetting, Swipe, ToastSetting, WmSettings,
};
use bach_wm_model::keys::{Bindings, Broken, Key};
use bach_wm_model::{
    Animations, Dress, Halo, Look, Pace, Settings, Shade, Showing, Stage, Style, Toast, rules,
};

use bach_file::told;
use bach_theme::{Colour, Colours, between};

use crate::tell::{How, Standing};
use crate::usual::Usual;

const IN_LIGHT: u32 = 75;
pub const GAPS_INNER: u32 = 5;
pub const GAPS_OUTER: u32 = 10;
pub const FILE: &str = "bach/wm.kdl";

pub fn path(named: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(bach_file::of_settings(named)?.join(FILE))
}

fn bound_at(
    file: &WmSettings,
    modifier: Modifier,
    mode: &str,
    keysym: u32,
    modifiers: u32,
) -> Option<usize> {
    file.modes
        .iter()
        .filter(|block| block.name == mode)
        .flat_map(|block| block.lines.iter())
        .filter(|line| match &line.key {
            KeyLine::Bind { chord, .. } => {
                chord.keysym == keysym && chord.modifiers_with(modifier) == modifiers
            }
            KeyLine::Unbind(_) => false,
        })
        .map(|line| line.at)
        .next_back()
}

fn declared_at(file: &WmSettings, mode: &str) -> Option<usize> {
    file.modes
        .iter()
        .find(|block| block.name == mode)
        .map(|block| block.at)
}

pub fn settings(
    file: &WmSettings,
    bytes: &[u8],
    terminal: Vec<String>,
) -> Result<Settings, Vec<Error>> {
    let modifier = file.modifier.unwrap_or(Modifier::Super);
    let bits = modifier.bits();
    let terminal = file.terminal.clone().unwrap_or(terminal);
    let mut bindings = if file.no_default_keys {
        Bindings::buttons_only(bits)
    } else {
        Bindings::i3(bits, terminal)
    };
    let mut problems: Vec<(usize, String)> = Vec::new();
    for mode in &file.modes {
        bindings.add_mode(&mode.name);
        for line in &mode.lines {
            match &line.key {
                KeyLine::Bind {
                    chord,
                    action,
                    repeat,
                } => bindings.bind(
                    &mode.name,
                    Key {
                        keysym: chord.keysym,
                        modifiers: chord.modifiers_with(modifier),
                        action: action.clone().into(),
                        repeat: *repeat,
                    },
                ),
                KeyLine::Unbind(chord) => {
                    if !bindings.unbind(&mode.name, chord.keysym, chord.modifiers_with(modifier)) {
                        problems.push((
                            line.at,
                            format!(
                                "`unbind` names a key that mode `{}` does not have",
                                mode.name
                            ),
                        ));
                    }
                }
            }
        }
    }
    for why in bindings.broken() {
        let at = match &why {
            Broken::NoSuchMode {
                mode,
                keysym,
                modifiers,
                ..
            } => bound_at(file, modifier, mode, *keysym, *modifiers),
            Broken::NoWayBack { mode } => declared_at(file, mode),
        };
        problems.push((at.unwrap_or(0), why.to_string()));
    }
    if !problems.is_empty() {
        problems.sort_by_key(|(at, _)| *at);
        return Err(problems
            .into_iter()
            .take(bach_config::MAX_ERRORS)
            .map(|(at, message)| bach_config::error_at(bytes, at, message))
            .collect());
    }
    let gaps = file.gaps.unwrap_or_default();
    let inner = gaps.inner.unwrap_or(GAPS_INNER);
    let outer = gaps.outer.unwrap_or(GAPS_OUTER);
    Ok(Settings {
        modifier: bits,
        gaps_inner: i32::try_from(inner).unwrap_or(i32::MAX),
        gaps_outer: i32::try_from(outer).unwrap_or(i32::MAX),
        look: rules::over(&file.looks, Look::I3, Halo::GLOW),
        looks: file.looks,
        usual_glow: Halo::GLOW,
        stage: Stage::DARK,
        motion: file.motion.unwrap_or_default(),
        animations: animations(file.animations.unwrap_or_default()),
        focus_follows_mouse: file.focus != Some(Focus::Click),
        mouse_follows_focus: file.mouse_follows_focus.unwrap_or(true),
        layout: file.layout.unwrap_or_default(),
        layouts: file.layouts.clone(),
        ties: file.ties.clone(),
        back_and_forth: file.back_and_forth.unwrap_or(false),
        workspace_swipe: fingers(file.workspace_swipe, file.overview_swipe, 3),
        overview_swipe: fingers(file.overview_swipe, file.workspace_swipe, 4),
        overview_layouts: match file.overview_layouts {
            Some(CardLayouts::Off) => None,
            Some(CardLayouts::Shown(showing)) => Some(showing),
            None => Some(Showing::default()),
        },
        toast: toast(file.layout_toast.unwrap_or_default()),
        rules: file.rules.clone(),
        autostart: file.autostart.clone(),
        autostart_always: file.autostart_always.clone(),
        scratchpads: file.scratchpads.clone(),
        bindings,
    })
}

pub fn dress(colours: Colours) -> Dress {
    Dress {
        focused: Shade {
            from: solid(colours.accent),
            to: solid(colours.accent_end),
        },
        other: Shade::plain(solid(colours.chosen)),
        glow: solid(colours.glow) & (Halo::GLOW.color | 0x00ff_ffff),
        stage: stage(colours),
    }
}

fn stage(colours: Colours) -> Stage {
    let seen = |steps| solid(between(colours.background, colours.quiet_text, steps));
    let usual = Stage {
        in_view: solid(colours.text),
        out_of_view: seen(9),
        empty: seen(6),
        mark: solid(colours.accent),
        ..Stage::DARK
    };
    if colours.is_dark() {
        return usual;
    }
    Stage {
        covered: IN_LIGHT,
        color: solid(colours.background),
        ..usual
    }
}

fn solid([red, green, blue]: Colour) -> u32 {
    u32::from_be_bytes([0xff, red, green, blue])
}

fn fingers(own: Option<Swipe>, other: Option<Swipe>, usual: u32) -> Option<u32> {
    match own {
        None if other == Some(Swipe::Fingers(usual)) => Some(7 - usual),
        None => Some(usual),
        Some(Swipe::Off) => None,
        Some(Swipe::Fingers(fingers)) => Some(fingers),
    }
}

fn toast(set: ToastSetting) -> Option<Toast> {
    let usual = Toast::USUAL;
    (!set.off).then(|| Toast {
        show: set.show.unwrap_or(usual.show),
        all: set.all.unwrap_or(usual.all),
        at: set.at.unwrap_or(usual.at),
        ms: set.ms.unwrap_or(usual.ms),
    })
}

fn animations(set: AnimationsSetting) -> Animations {
    let usual = Animations::USUAL;
    Animations {
        moves: pace(set.moves, usual.moves),
        open: pace(set.open.pace, usual.open),
        opens: style(set.open),
        close: pace(set.close.pace, usual.close),
        closes: style(set.close),
        fade: pace(set.fade, usual.fade),
        border_color: pace(set.border_color, usual.border_color),
        workspace: pace(set.workspace.pace, usual.workspace),
        passes: set.workspace.style.unwrap_or(usual.passes),
    }
}

fn style(set: StyledSetting) -> Style {
    match set.style {
        Some(PopStyle::Fade) => Style::Fade,
        Some(PopStyle::Pop) | None => Style::Pop {
            share: set.share.unwrap_or(Animations::POPS),
        },
    }
}

fn pace(set: Option<PaceSetting>, usual: Option<Pace>) -> Option<Pace> {
    let (usual_ms, usual_bounce) = match usual {
        Some(Pace::Spring { ms, bounce }) => (ms, bounce),
        Some(Pace::Curve { ms, .. }) => (ms, 0),
        None => (300, 0),
    };
    match set {
        None => usual,
        Some(PaceSetting::Off) => None,
        Some(PaceSetting::Spring { ms, bounce }) => Some(Pace::Spring {
            ms: ms.unwrap_or(usual_ms),
            bounce: bounce.unwrap_or(usual_bounce),
        }),
        Some(PaceSetting::Curve { ms, ease }) => Some(Pace::Curve {
            ms: ms.unwrap_or(usual_ms),
            ease: ease.unwrap_or(Pace::EASE),
        }),
    }
}

pub fn from_bytes(bytes: &[u8], terminal: Vec<String>) -> Result<Settings, Vec<Error>> {
    let (file, mut errors) = wm::read_partly(bytes);
    let Some(file) = file else {
        return Err(errors);
    };
    match settings(&file, bytes, terminal) {
        Ok(settings) if errors.is_empty() => return Ok(settings),
        Ok(_) => {}
        Err(more) => errors.extend(more),
    }
    errors.sort_by_key(|error| (error.line, error.column));
    errors.truncate(bach_config::MAX_ERRORS);
    Err(errors)
}

pub fn examine(
    path: &Path,
    read: &bach_file::Read,
    terminal: Vec<String>,
) -> Result<Option<Settings>, Vec<String>> {
    bach_file::understood(path, read, |bytes| from_bytes(bytes, terminal))
}

pub fn of_the_default(usual: &Usual, terminal: Vec<String>) -> Result<Settings, Vec<String>> {
    from_bytes(&usual.bytes, terminal).map_err(|errors| told(&usual.file, &errors))
}

pub fn load(
    file: Option<(&Path, &bach_file::Read)>,
    usual: Option<&Usual>,
    terminal: Vec<String>,
) -> (Settings, Standing) {
    let read = match file {
        Some((path, read)) => examine(path, read, terminal.clone()),
        None => Ok(None),
    };
    let by_default = || usual.map(|usual| of_the_default(usual, terminal.clone()));
    let (settings, how) = match read {
        Ok(Some(settings)) => (Some(settings), How::Read),
        Ok(None) => match by_default() {
            None => (None, How::BuiltIn),
            Some(Ok(settings)) => (Some(settings), How::Usual),
            Some(Err(problems)) => (None, How::UsualRefused { problems }),
        },
        Err(mut problems) => {
            let settings = match by_default() {
                None => None,
                Some(Ok(settings)) => Some(settings),
                Some(Err(more)) => {
                    problems.extend(more);
                    None
                }
            };
            let kept = false;
            (settings, How::Refused { kept, problems })
        }
    };
    let by_default = settings.is_some() && how != How::Read;
    let standing = Standing {
        file: file.map(|(path, _)| path.to_path_buf()),
        usual: usual.filter(|_| by_default).map(|usual| usual.file.clone()),
        how,
    };
    (settings.unwrap_or_else(|| Settings::i3(terminal)), standing)
}

#[cfg(test)]
mod desktop;
#[cfg(test)]
mod templates;
#[cfg(test)]
mod tests;
