use crate::overview::Card;
use crate::{Layout, Showing, WindowId, Wm};

pub const CARD_CORNERS: u32 = 11;
pub const CARD_FRAME: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardLook {
    pub corners: u32,
    pub frame: u32,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardTag {
    pub number: u32,
    pub name: Option<String>,
    pub layout: Layout,
    pub layouts: Option<Showing>,
    pub empty: bool,
    pub here: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowTag {
    pub window: WindowId,
    pub app_id: String,
    pub title: String,
    pub process: Option<u32>,
    pub width: u32,
    pub here: bool,
    pub lit: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub cards: Vec<CardTag>,
    pub windows: Vec<WindowTag>,
}

impl Wm {
    pub fn tags(&self) -> Option<Tags> {
        if !self.zooms() {
            return None;
        }
        let aim = self.aim();
        let in_view = aim.map(|aim| aim.number).or_else(|| self.in_view());
        let chosen = self.chosen().filter(|_| aim.is_none());
        let all = self.lit_windows();
        let mut windows: Vec<(u32, WindowTag)> = Vec::new();
        for (id, placement) in self.spots() {
            let output = self.outputs.get(&placement.output);
            let Some((window, output)) = self.windows.get(&id).zip(output) else {
                continue;
            };
            let card = self.card(window.workspace);
            let Some((rect, card)) = placement.rect.zip(card).filter(|_| window.placed) else {
                continue;
            };
            let seen = i64::from(rect.width.max(0)) * i64::from(card.width);
            let lit = all.as_ref().is_none_or(|lit| lit.contains(&id));
            let seen = seen / i64::from(output.rect.width.max(1));
            let tag = WindowTag {
                window: id,
                app_id: window.app_id.clone().unwrap_or_default(),
                title: window.title.clone().unwrap_or_default(),
                process: window.process,
                width: u32::try_from(seen).unwrap_or(0),
                here: lit && chosen == Some(id),
                lit,
            };
            windows.push((window.workspace, tag));
        }
        windows.sort_by_key(|(number, tag)| (Some(*number) != in_view, *number, tag.window));
        let spares = self.spares();
        let numbers = self.workspaces.keys().chain(spares.values()).copied();
        let cards = numbers.filter(|number| self.card(*number).is_some());
        let cards = cards.map(|number| CardTag {
            number,
            name: self.name_of(number).map(str::to_string),
            layout: self.layout_of(number),
            layouts: self.settings.overview_layouts,
            empty: !self.has_windows(number),
            here: in_view == Some(number),
        });
        Some(Tags {
            cards: cards.collect(),
            windows: windows.into_iter().map(|(_, tag)| tag).collect(),
        })
    }

    fn card(&self, number: u32) -> Option<Card> {
        let adrift = |workspace: &crate::Workspace| workspace.output.is_none();
        if self.workspaces.get(&number).is_some_and(adrift) {
            return None;
        }
        self.overview.cards.get(&number).copied()
    }

    pub(crate) fn card_look(&self, number: u32, shown: bool, goal: bool) -> CardLook {
        let stage = self.settings.stage;
        let empty = !self.has_windows(number);
        let framed = goal || empty || self.layout_of(number) == Layout::Scrolling;
        CardLook {
            corners: CARD_CORNERS,
            frame: if framed { CARD_FRAME } else { 0 },
            color: match (framed, shown || goal) {
                (false, _) => 0,
                (true, true) => stage.in_view,
                (true, false) if empty => stage.empty,
                (true, false) => stage.out_of_view,
            },
        }
    }
}

#[cfg(test)]
mod tests;
