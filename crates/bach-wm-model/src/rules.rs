pub use bach_config::wm::{Behind, Edge, Length, Looks, Match, Place, Rule, Wanted};
use bach_config::wm::{BlurSetting, HaloSetting};

use crate::geometry::Rect;
use crate::{BLUR, Border, Halo, Look, Opacity, Settings, Shade};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen<'a> {
    pub app_id: &'a str,
    pub title: &'a str,
    pub dialog: bool,
    pub x11: bool,
    pub at_startup: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    pub size: Option<(Length, Length)>,
    pub position: Option<(Edge, Edge)>,
}

fn is_like(wanted: &Match, seen: Seen<'_>) -> bool {
    let named = |pattern: &Option<String>, text| {
        let pattern = pattern.as_ref();
        pattern.is_none_or(|pattern| like(pattern, text))
    };
    named(&wanted.app_id, seen.app_id)
        && named(&wanted.title, seen.title)
        && wanted.dialog.is_none_or(|wanted| wanted == seen.dialog)
        && wanted.x11.is_none_or(|wanted| wanted == seen.x11)
        && (wanted.at_startup).is_none_or(|wanted| wanted == seen.at_startup)
}

pub fn fits(rule: &Rule, seen: Seen<'_>) -> bool {
    (rule.matches.is_empty() || rule.matches.iter().any(|wanted| is_like(wanted, seen)))
        && !rule.excludes.iter().any(|not| is_like(not, seen))
}

fn then(before: Wanted, later: &Wanted) -> Wanted {
    Wanted {
        float: later.float.or(before.float),
        size: later.size.or(before.size),
        position: later.position.or(before.position),
        place: later.place.clone().or(before.place),
        fullscreen: later.fullscreen.or(before.fullscreen),
        maximize: later.maximize.or(before.maximize),
        pin: later.pin.or(before.pin),
        focus: later.focus.or(before.focus),
        remember: later.remember.or(before.remember),
        swallow: later.swallow.or(before.swallow),
        swallowed: later.swallowed.or(before.swallowed),
    }
}

pub fn wanted(rules: &[Rule], seen: Seen<'_>) -> Wanted {
    rules
        .iter()
        .filter(|rule| fits(rule, seen))
        .fold(Wanted::default(), |wanted, rule| then(wanted, &rule.wanted))
}

fn shade(from: Option<u32>, to: Option<u32>, before: Shade) -> Shade {
    Shade {
        from: from.unwrap_or(before.from),
        to: to.or(from).unwrap_or(before.to),
    }
}

fn halo(set: Option<HaloSetting>, halo: Halo, usual: Halo) -> Halo {
    let set = set.unwrap_or_default();
    if set == HaloSetting::default() {
        return halo;
    }
    let before = if halo.size == 0 { usual } else { halo };
    let size = set.size.unwrap_or(before.size);
    if size == 0 {
        return Halo::NONE;
    }
    let color = set.color.unwrap_or(before.color) & 0x00ff_ffff;
    let of_255 = |strength: u32| (strength.min(100) * 255 + 50) / 100;
    let alpha = set.strength.map_or(before.color >> 24, of_255);
    Halo {
        size,
        color: (alpha << 24) | color,
        x: set.x.unwrap_or(before.x),
        y: set.y.unwrap_or(before.y),
    }
}

fn blur(set: Option<BlurSetting>, blur: u32, real: bool) -> (u32, bool) {
    let set = set.unwrap_or_default();
    if set == BlurSetting::default() {
        return (blur, real);
    }
    let usual = if blur == 0 { BLUR } else { blur };
    let size = set.size.unwrap_or(usual);
    match set.behind {
        Some(Behind::Nothing) => (0, false),
        Some(Behind::Wallpaper) => (size, false),
        Some(Behind::Everything) => (size, true),
        None => (size, real),
    }
}

pub fn over(looks: &Looks, look: Look, usual_glow: Halo) -> Look {
    let border = looks.border.unwrap_or_default();
    let opacity = looks.opacity.unwrap_or_default();
    let (blur, real_blur) = blur(looks.blur, look.blur, look.real_blur);
    Look {
        border: Border {
            width: border.width.unwrap_or(look.border.width),
            focused: shade(border.focused, border.focused_to, look.border.focused),
            other: shade(border.other, border.other_to, look.border.other),
            angle: border.angle.unwrap_or(look.border.angle),
        },
        corners: looks.corners.unwrap_or(look.corners),
        shadow: halo(looks.shadow, look.shadow, Halo::SHADOW),
        glow: halo(looks.glow, look.glow, usual_glow),
        opacity: Opacity {
            focused: opacity.focused.unwrap_or(look.opacity.focused),
            other: opacity.unfocused.unwrap_or(look.opacity.other),
        },
        dimming: looks.dim.unwrap_or(look.dimming),
        blur,
        real_blur,
    }
}

pub fn look(settings: &Settings, seen: Seen<'_>) -> Look {
    settings
        .rules
        .iter()
        .filter(|rule| rule.looks != Looks::default() && fits(rule, seen))
        .fold(settings.look(), |look, rule| {
            over(&rule.looks, look, settings.usual_glow)
        })
}

pub fn like(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut at = 0;
    let mut read = 0;
    let mut star = None;
    while let Some(letter) = text.get(read) {
        match pattern.get(at) {
            Some('*') => {
                star = Some((at, read));
                at += 1;
            }
            Some(wanted) if *wanted == '?' || wanted == letter => {
                at += 1;
                read += 1;
            }
            _ => {
                let Some((held, from)) = star else {
                    return false;
                };
                star = Some((held, from + 1));
                at = held + 1;
                read = from + 1;
            }
        }
    }
    pattern.iter().skip(at).all(|rest| *rest == '*')
}

fn units(length: Length, room: i32, border: i32) -> i32 {
    match length {
        Length::Units(units) => units,
        Length::Percent(percent) => {
            let part = i64::from(room) * i64::from(percent) / 100;
            i32::try_from(part)
                .unwrap_or(i32::MAX)
                .saturating_sub(border.saturating_mul(2))
        }
    }
}

fn stands(edge: Edge, from: i32, room: i32, length: i32) -> i32 {
    let spare = room.saturating_sub(length);
    match edge {
        Edge::Start(by) => from.saturating_add(by),
        Edge::Middle => from.saturating_add(spare / 2),
        Edge::End(by) => from.saturating_add(spare).saturating_sub(by),
    }
}

fn length_written(length: Length) -> String {
    match length {
        Length::Units(units) => units.to_string(),
        Length::Percent(percent) => format!("{percent}%"),
    }
}

fn length_read(word: &str) -> Option<Length> {
    match word.strip_suffix('%') {
        Some(percent) => percent.parse().ok().map(Length::Percent),
        None => word.parse().ok().map(Length::Units),
    }
}

fn edge_written(edge: Edge) -> String {
    match edge {
        Edge::Start(by) => format!("start:{by}"),
        Edge::Middle => "middle".to_string(),
        Edge::End(by) => format!("end:{by}"),
    }
}

fn edge_read(word: &str) -> Option<Edge> {
    match word.split_once(':') {
        Some(("start", by)) => by.parse().ok().map(Edge::Start),
        Some(("end", by)) => by.parse().ok().map(Edge::End),
        None if word == "middle" => Some(Edge::Middle),
        _ => None,
    }
}

impl Spot {
    pub(crate) fn written(self) -> String {
        let nothing = || ["-".to_string(), "-".to_string()];
        let size = self.size.map(|(w, h)| [w, h].map(length_written));
        let position = self.position.map(|(x, y)| [x, y].map(edge_written));
        [
            size.unwrap_or_else(nothing),
            position.unwrap_or_else(nothing),
        ]
        .concat()
        .join(" ")
    }

    pub(crate) fn read(words: &[&str]) -> Option<Spot> {
        let [width, height, across, down] = words else {
            return None;
        };
        let size = match (*width, *height) {
            ("-", "-") => None,
            (width, height) => Some((length_read(width)?, length_read(height)?)),
        };
        let position = match (*across, *down) {
            ("-", "-") => None,
            (across, down) => Some((edge_read(across)?, edge_read(down)?)),
        };
        Some(Spot { size, position })
    }

    pub fn length(
        &self,
        room: Rect,
        border: i32,
        smallest: (i32, i32),
        largest: (i32, i32),
    ) -> Option<(i32, i32)> {
        let (width, height) = self.size?;
        let inside = room.inset(border);
        let fitting = |length: Length, room: i32, inside: i32, least: i32, most: i32| {
            units(length, room, border)
                .min(inside)
                .min(most)
                .max(least)
                .max(1)
        };
        Some((
            fitting(width, room.width, inside.width, smallest.0, largest.0),
            fitting(height, room.height, inside.height, smallest.1, largest.1),
        ))
    }

    pub fn stand(&self, room: Rect, border: i32, size: (i32, i32)) -> Option<Rect> {
        let (across, down) = self.position?;
        let inside = room.inset(border);
        Some(Rect::new(
            stands(across, inside.x, inside.width, size.0),
            stands(down, inside.y, inside.height, size.1),
            size.0,
            size.1,
        ))
    }
}

#[cfg(test)]
mod tests;
