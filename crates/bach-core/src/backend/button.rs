use std::time::{Duration, Instant};

use bach_config::PowerButton;

use super::lid::{Asks, Wish, Wishes};
use crate::wayland::Power;

const CODE: u32 = 116;
const RESTS: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Menu,
    Dark,
    Power(Power),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    PassesOn,
    Swallowed,
    Does(Deed),
}

#[derive(Default)]
pub struct Button {
    does: Option<PowerButton>,
    rests_until: Option<Instant>,
    asks: Asks,
}

impl Button {
    pub fn takes(&mut self, does: Option<PowerButton>) {
        self.does = does;
    }

    pub fn asks_logind(&mut self) -> Option<Wishes> {
        self.asks.wants(self.does.map(|_| Wish::PowerButton))
    }

    pub fn rests(&mut self, now: Instant) {
        self.rests_until = Some(now + RESTS);
    }

    pub fn key(&self, code: u32, pressed: bool, lit: bool, locked: bool, now: Instant) -> Press {
        let is_ours = code == CODE && pressed && self.asks.are_granted();
        let deed = match self.does.filter(|_| is_ours) {
            None | Some(PowerButton::Nothing) => return Press::PassesOn,
            Some(PowerButton::Ask) if !locked => Deed::Menu,
            Some(PowerButton::Ask | PowerButton::Sleep) => Deed::Power(Power::Sleep),
            Some(PowerButton::ScreensOff) => Deed::Dark,
            Some(PowerButton::ShutDown) => Deed::Power(Power::Off),
        };
        let rests = self.rests_until.is_some_and(|until| now < until);
        if lit && !rests {
            Press::Does(deed)
        } else {
            Press::Swallowed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [Option<PowerButton>; 6] = [
        None,
        Some(PowerButton::Ask),
        Some(PowerButton::Sleep),
        Some(PowerButton::ScreensOff),
        Some(PowerButton::ShutDown),
        Some(PowerButton::Nothing),
    ];

    const SLEEP: Deed = Deed::Power(Power::Sleep);

    fn button(does: Option<PowerButton>) -> Button {
        let mut button = Button::default();
        button.takes(does);
        if let Some(wishes) = button.asks_logind() {
            wishes.are_granted(true);
        }
        button
    }

    #[test]
    fn a_press_does_what_the_setting_says_and_no_menu_opens_at_the_lock() {
        let pressed = |does, locked| button(does).key(CODE, true, true, locked, Instant::now());
        let does = EVERY.map(|does| pressed(does, false));
        let locked = EVERY.map(|does| pressed(does, true));
        let deeds = |ask| {
            [
                Press::PassesOn,
                Press::Does(ask),
                Press::Does(SLEEP),
                Press::Does(Deed::Dark),
                Press::Does(Deed::Power(Power::Off)),
                Press::PassesOn,
            ]
        };
        assert_eq!(does, deeds(Deed::Menu));
        assert_eq!(locked, deeds(SLEEP));
    }

    #[test]
    fn a_press_on_dark_screens_does_nothing_and_no_app_hears_it() {
        for does in EVERY {
            let nothing = match does {
                None | Some(PowerButton::Nothing) => Press::PassesOn,
                Some(_) => Press::Swallowed,
            };
            let press = button(does).key(CODE, true, false, false, Instant::now());
            assert_eq!(press, nothing);
        }
    }

    #[test]
    fn letting_go_passes_on_so_no_app_hears_a_key_that_stays_down() {
        for does in EVERY {
            let let_go = button(does).key(CODE, false, true, false, Instant::now());
            assert_eq!(let_go, Press::PassesOn);
        }
    }

    #[test]
    fn the_button_is_logind_s_alone_until_logind_leaves_it_to_bach() {
        let mut button = Button::default();
        button.takes(Some(PowerButton::Sleep));
        let wishes = button.asks_logind().unwrap();
        let press = || button.key(CODE, true, true, false, Instant::now());
        assert_eq!(press(), Press::PassesOn);
        wishes.are_granted(true);
        assert_eq!(press(), Press::Does(SLEEP));
        wishes.are_granted(false);
        assert_eq!(press(), Press::PassesOn);
    }

    #[test]
    fn the_press_that_woke_the_computer_does_nothing_more() {
        let mut button = button(Some(PowerButton::Sleep));
        let woke = Instant::now();
        button.rests(woke);
        let press = |after| button.key(CODE, true, true, false, woke + after);
        assert_eq!(press(Duration::ZERO), Press::Swallowed);
        assert_eq!(press(Duration::from_millis(2_999)), Press::Swallowed);
        assert_eq!(press(RESTS), Press::Does(SLEEP));
    }

    #[test]
    fn every_other_key_passes_on_and_logind_is_asked_only_with_a_setting() {
        for does in EVERY {
            let press = button(does).key(CODE - 1, true, true, false, Instant::now());
            assert_eq!(press, Press::PassesOn);
            let mut button = Button::default();
            button.takes(does);
            assert_eq!(button.asks_logind().is_some(), does.is_some());
        }
    }
}
