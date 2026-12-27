use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::Dir;
use crate::{OutputId, WindowId, Wm};

pub const LONGEST: usize = 40;
pub(crate) const UNLIT: u32 = 75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Letter { typed: char, latin: Option<char> },
    Backspace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub on: OutputId,
    pub text: String,
    pub keys: String,
    pub found: Option<usize>,
    pub waits: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Search {
    typed: Vec<(char, Option<char>)>,
    inside: BTreeMap<WindowId, String>,
    chosen: Option<Chosen>,
    on: Option<OutputId>,
    asked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chosen {
    window: WindowId,
    focus: Option<WindowId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    window: WindowId,
    begins: bool,
}

impl Search {
    pub(crate) fn begins(on: Option<OutputId>) -> Search {
        Search {
            on,
            ..Search::default()
        }
    }

    pub(crate) fn clears(&mut self) {
        self.typed.clear();
        self.chosen = None;
        self.asked = false;
    }

    fn text(&self) -> String {
        self.typed.iter().map(|(typed, _)| *typed).collect()
    }

    fn keys(&self) -> String {
        let typed = self.typed.iter();
        let keys = typed.map(|(typed, latin)| latin.unwrap_or(*typed));
        keys.collect()
    }

    fn wanted(&self) -> [Vec<String>; 2] {
        [self.text(), self.keys()].map(|text| words(&text))
    }
}

fn words(text: &str) -> Vec<String> {
    let words = text.split_whitespace();
    words.map(str::to_lowercase).collect()
}

fn begins_in(text: &str, word: &str) -> Option<bool> {
    let mut found = text.match_indices(word).peekable();
    found.peek()?;
    Some(found.any(|(at, _)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        before.is_none_or(|before| !before.is_alphanumeric())
    }))
}

fn fits(text: &str, words: &[String]) -> Option<bool> {
    let mut begins = true;
    for word in words {
        begins &= begins_in(text, word)?;
    }
    (!words.is_empty()).then_some(begins)
}

impl Wm {
    pub fn typed(&mut self, typed: Typed, inside: impl FnOnce() -> BTreeMap<WindowId, String>) {
        if !self.is_typing() {
            return;
        }
        let search = &mut self.overview.search;
        match typed {
            Typed::Letter { typed, .. } if typed.is_control() => return,
            Typed::Letter { typed, .. } if typed.is_whitespace() && search.typed.is_empty() => {
                return;
            }
            Typed::Letter { typed, latin } => {
                if search.typed.len() >= LONGEST {
                    return;
                }
                search.typed.push((typed, latin));
            }
            Typed::Backspace => {
                search.typed.pop();
            }
        }
        search.inside = inside();
        self.led(false, |wm| wm.wished(Wm::comes_to_a_hit));
    }

    pub(crate) fn is_typing(&self) -> bool {
        let waits = self.settings.bindings.search_waits();
        self.is_open() && (self.overview.search.asked || !waits)
    }

    pub(crate) fn search_begins(&mut self) {
        self.overview_opens();
        self.overview.search.clears();
        self.overview.search.asked = true;
    }

    pub fn finding(&self) -> Option<Finding> {
        let search = self.is_open().then_some(&self.overview.search)?;
        let shows = |id: &OutputId| {
            let output = self.outputs.get(id);
            output.is_some_and(|output| output.shows() && !output.rect.is_empty())
        };
        Some(Finding {
            on: search.on.filter(shows).or(self.focused_output)?,
            text: search.text(),
            keys: search.keys(),
            found: self.hits().map(|hits| hits.len()),
            waits: !self.is_typing(),
        })
    }

    fn hits(&self) -> Option<Vec<Hit>> {
        let wanted = self.overview.search.wanted();
        if !self.is_open() || wanted.iter().all(Vec::is_empty) {
            return None;
        }
        let mut hits = Vec::new();
        for (number, workspace) in &self.workspaces {
            if workspace.output.is_none() {
                continue;
            }
            let mut there = workspace.tree.windows();
            let mut floats = workspace.floats.clone();
            floats.sort();
            there.extend(floats);
            for id in there {
                let window = self.windows.get(&id);
                let window = window.filter(|one| one.placed && one.workspace == *number);
                let Some(window) = window else {
                    continue;
                };
                let app = window.app_id.as_deref().unwrap_or_default();
                let title = window.title.as_deref().unwrap_or_default();
                let inside = self.overview.search.inside.get(&id);
                let inside = inside.map(String::as_str).unwrap_or_default();
                let parted = app.replace(['.', '-', '_'], " ");
                let text = format!("{app}\n{parted}\n{title}\n{inside}").to_lowercase();
                let found = wanted.iter().filter_map(|words| fits(&text, words));
                if let Some(begins) = found.reduce(|one, other| one || other) {
                    hits.push(Hit { window: id, begins });
                }
            }
        }
        Some(hits)
    }

    pub(crate) fn lit_windows(&self) -> Option<BTreeSet<WindowId>> {
        let hits = self.hits()?.into_iter();
        Some(hits.map(|hit| hit.window).collect())
    }

    pub(crate) fn finds_nothing(&self) -> bool {
        self.hits().is_some_and(|hits| hits.is_empty())
    }

    pub(crate) fn stays_with_the_hits(&mut self, change: impl FnOnce(&mut Wm)) {
        let now = self.chosen();
        let stays = self
            .hits()
            .is_some_and(|hits| hits.is_empty() || hits.iter().any(|hit| Some(hit.window) == now));
        change(self);
        if stays && self.summoned.is_empty() {
            self.led(false, |wm| wm.wished(Wm::comes_to_a_hit));
        }
    }

    pub(crate) fn chosen(&self) -> Option<WindowId> {
        let chosen = self.overview.search.chosen;
        let focus = self.focused_window();
        let here = |id: WindowId| self.window_workspace(id) == self.in_view();
        let chosen = chosen.filter(|chosen| chosen.focus == focus && here(chosen.window));
        let chosen = chosen.filter(|_| self.is_open());
        chosen.map(|chosen| chosen.window).or(focus)
    }

    pub(crate) fn comes_to_a_hit(&mut self) {
        let Some(hits) = self.hits() else {
            self.overview.search.chosen = None;
            return;
        };
        let now = self.chosen();
        if hits.iter().any(|hit| Some(hit.window) == now) {
            return;
        }
        let best = hits.iter().find(|hit| hit.begins).or(hits.first());
        if let Some(best) = best.copied() {
            self.chooses(best.window);
        }
    }

    fn chooses(&mut self, id: WindowId) {
        let Some(number) = self.window_workspace(id) else {
            return;
        };
        self.show_workspace(number);
        self.focus(id, true);
        self.overview.search.chosen = Some(Chosen {
            window: id,
            focus: self.focused_window(),
        });
    }

    pub(crate) fn goes_through_the_hits(&mut self, dir: Dir) -> bool {
        let Some(hits) = self.hits() else {
            return false;
        };
        let now = self.chosen();
        let at = hits.iter().position(|hit| Some(hit.window) == now);
        let next = match (dir, at) {
            (Dir::Right | Dir::Down, Some(at)) => hits.get(at + 1).or(hits.first()),
            (Dir::Right | Dir::Down, None) => hits.first(),
            (Dir::Left | Dir::Up, Some(at)) if at > 0 => hits.get(at - 1),
            (Dir::Left | Dir::Up, _) => hits.last(),
        };
        if let Some(next) = next {
            self.chooses(next.window);
        }
        true
    }

    pub(crate) fn overview_goes(&mut self) {
        if let Some(hits) = self.hits() {
            if hits.is_empty() {
                return;
            }
            if let Some(now) = self.chosen() {
                self.come_up(now);
            }
        }
        self.turn_overview();
    }

    pub(crate) fn overview_goes_back(&mut self) {
        if self.puts_back() {
            return;
        }
        let waits = self.settings.bindings.search_waits();
        if waits && self.overview.search.asked {
            self.overview.search.asked = false;
            if self.finds_nothing() {
                self.overview.search.clears();
            }
        } else if waits || self.overview.search.typed.is_empty() {
            self.turn_overview();
        } else {
            self.overview.search.clears();
        }
    }
}

#[cfg(test)]
mod tests;
