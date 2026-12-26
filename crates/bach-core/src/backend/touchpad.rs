use bach_config::{Scroll, Touchpad};
use bach_model::DEVICES;
use smithay::reexports::input::{Device, ScrollMethod};

use super::mouse::{own_speed, speed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub tap: bool,
    pub natural_scroll: bool,
    pub scroll: Scroll,
    pub off_while_typing: bool,
    pub speed: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offers {
    pub fingers: u32,
    pub natural_scroll: bool,
    pub scrolls: Vec<Scroll>,
    pub off_while_typing: bool,
    pub speed: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    pub tap: Option<bool>,
    pub natural_scroll: Option<bool>,
    pub scroll: Option<Scroll>,
    pub off_while_typing: Option<bool>,
    pub speed: Option<f64>,
}

pub fn wanted(block: Option<&Touchpad>) -> Wanted {
    let block = block.copied().unwrap_or_default();
    Wanted {
        tap: block.tap.unwrap_or(true),
        natural_scroll: block.natural_scroll.unwrap_or(false),
        scroll: block.scroll.unwrap_or(Scroll::TwoFinger),
        off_while_typing: block.off_while_typing.unwrap_or(true),
        speed: block.speed,
    }
}

pub fn changes(wanted: Wanted, offers: &Offers) -> Option<Changes> {
    if offers.fingers == 0 {
        return None;
    }
    let scroll = match wanted.scroll {
        Scroll::Off => Some(Scroll::Off),
        Scroll::TwoFinger if offers.scrolls.contains(&Scroll::TwoFinger) => Some(Scroll::TwoFinger),
        Scroll::TwoFinger | Scroll::Edge => offers
            .scrolls
            .contains(&Scroll::Edge)
            .then_some(Scroll::Edge)
            .or(offers
                .scrolls
                .contains(&Scroll::TwoFinger)
                .then_some(Scroll::TwoFinger)),
    };
    Some(Changes {
        tap: Some(wanted.tap),
        natural_scroll: offers.natural_scroll.then_some(wanted.natural_scroll),
        scroll,
        off_while_typing: offers.off_while_typing.then_some(wanted.off_while_typing),
        speed: speed(wanted.speed, offers.speed),
    })
}

fn offers(device: &Device) -> Offers {
    let scrolls = device
        .config_scroll_methods()
        .into_iter()
        .filter_map(|method| match method {
            ScrollMethod::TwoFinger => Some(Scroll::TwoFinger),
            ScrollMethod::Edge => Some(Scroll::Edge),
            _ => None,
        })
        .collect();
    Offers {
        fingers: device.config_tap_finger_count(),
        natural_scroll: device.config_scroll_has_natural_scroll(),
        scrolls,
        off_while_typing: device.config_dwt_is_available(),
        speed: own_speed(device),
    }
}

fn apply(device: &mut Device, changes: Changes) {
    if let Some(tap) = changes.tap {
        let _ = device.config_tap_set_enabled(tap);
    }
    if let Some(natural) = changes.natural_scroll {
        let _ = device.config_scroll_set_natural_scroll_enabled(natural);
    }
    if let Some(scroll) = changes.scroll {
        let method = match scroll {
            Scroll::TwoFinger => ScrollMethod::TwoFinger,
            Scroll::Edge => ScrollMethod::Edge,
            Scroll::Off => ScrollMethod::NoScroll,
        };
        let _ = device.config_scroll_set_method(method);
    }
    if let Some(off) = changes.off_while_typing {
        let _ = device.config_dwt_set_enabled(off);
    }
    if let Some(speed) = changes.speed {
        let _ = device.config_accel_set_speed(speed);
    }
}

pub struct Pads {
    found: Vec<Device>,
    wanted: Wanted,
}

impl Pads {
    pub fn new(block: Option<&Touchpad>) -> Pads {
        Pads {
            found: Vec::new(),
            wanted: wanted(block),
        }
    }

    pub fn settings(&mut self, block: Option<&Touchpad>) {
        let wanted = wanted(block);
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted;
        for device in &mut self.found {
            if let Some(changes) = changes(wanted, &offers(device)) {
                apply(device, changes);
            }
        }
    }

    pub fn added(&mut self, mut device: Device) {
        let Some(changes) = changes(self.wanted, &offers(&device)) else {
            return;
        };
        apply(&mut device, changes);
        if self.found.len() < DEVICES && !self.found.contains(&device) {
            self.found.push(device);
        }
    }

    pub fn removed(&mut self, device: &Device) {
        self.found.retain(|found| found != device);
    }

    pub fn all_gone(&mut self) {
        self.found.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(scrolls: &[Scroll]) -> Offers {
        Offers {
            fingers: 3,
            natural_scroll: true,
            scrolls: scrolls.to_vec(),
            off_while_typing: true,
            speed: Some(0.0),
        }
    }

    #[test]
    fn with_no_block_a_touchpad_taps_scrolls_with_two_fingers_and_rests_while_typing() {
        let wanted = wanted(None);
        assert_eq!(
            changes(wanted, &pad(&[Scroll::TwoFinger, Scroll::Edge])),
            Some(Changes {
                tap: Some(true),
                natural_scroll: Some(false),
                scroll: Some(Scroll::TwoFinger),
                off_while_typing: Some(true),
                speed: Some(0.0),
            })
        );
        assert_eq!(wanted, super::wanted(Some(&Touchpad::default())));
    }

    #[test]
    fn the_block_is_obeyed_where_the_touchpad_offers_it() {
        let block = Touchpad {
            tap: Some(false),
            natural_scroll: Some(true),
            scroll: Some(Scroll::Edge),
            off_while_typing: Some(false),
            speed: Some(50),
        };
        assert_eq!(
            changes(
                super::wanted(Some(&block)),
                &pad(&[Scroll::TwoFinger, Scroll::Edge])
            ),
            Some(Changes {
                tap: Some(false),
                natural_scroll: Some(true),
                scroll: Some(Scroll::Edge),
                off_while_typing: Some(false),
                speed: Some(0.5),
            })
        );
        let plain = Offers {
            fingers: 1,
            ..Offers::default()
        };
        assert_eq!(
            changes(super::wanted(Some(&block)), &plain),
            Some(Changes {
                tap: Some(false),
                ..Changes::default()
            })
        );
    }

    #[test]
    fn a_way_of_scrolling_the_touchpad_lacks_gives_way_to_the_other_and_off_is_always_off() {
        let two = super::wanted(None);
        let edge = Wanted {
            scroll: Scroll::Edge,
            ..two
        };
        let off = Wanted {
            scroll: Scroll::Off,
            ..two
        };
        assert_eq!(
            changes(two, &pad(&[Scroll::Edge])).unwrap().scroll,
            Some(Scroll::Edge)
        );
        assert_eq!(
            changes(edge, &pad(&[Scroll::TwoFinger])).unwrap().scroll,
            Some(Scroll::TwoFinger)
        );
        assert_eq!(changes(two, &pad(&[])).unwrap().scroll, None);
        assert_eq!(changes(off, &pad(&[])).unwrap().scroll, Some(Scroll::Off));
        assert_eq!(
            changes(off, &pad(&[Scroll::TwoFinger])).unwrap().scroll,
            Some(Scroll::Off)
        );
    }

    #[test]
    fn a_device_that_cannot_tap_is_no_touchpad_and_is_left_alone() {
        let mouse = Offers {
            fingers: 0,
            natural_scroll: true,
            scrolls: vec![Scroll::TwoFinger],
            off_while_typing: false,
            speed: Some(0.0),
        };
        assert_eq!(changes(super::wanted(None), &mouse), None);
    }

    #[test]
    fn the_template_of_the_settings_file_says_what_a_touchpad_does_by_itself() {
        let Touchpad {
            tap,
            natural_scroll,
            scroll,
            off_while_typing,
            speed: _,
        } = crate::settings::template().touchpad.unwrap();
        let usual = super::wanted(None);
        assert_eq!(tap, Some(usual.tap));
        assert_eq!(natural_scroll, Some(usual.natural_scroll));
        assert_eq!(scroll, Some(usual.scroll));
        assert_eq!(off_while_typing, Some(usual.off_while_typing));
    }
}
