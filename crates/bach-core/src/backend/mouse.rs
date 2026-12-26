use bach_config::Mouse;
use bach_model::DEVICES;
use smithay::reexports::input::{AccelProfile, Device, DeviceCapability};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Own {
    pub speed: Option<f64>,
    pub acceleration: Option<bool>,
    pub left_handed: Option<bool>,
    pub natural_scroll: Option<bool>,
}

pub fn speed(wanted: Option<i32>, own: Option<f64>) -> Option<f64> {
    own.map(|own| wanted.map_or(own, |wanted| f64::from(wanted) / 100.0))
}

pub fn own_speed(device: &Device) -> Option<f64> {
    device
        .config_accel_is_available()
        .then(|| device.config_accel_default_speed())
}

pub fn changes(block: Option<&Mouse>, own: Own) -> Own {
    let block = block.copied().unwrap_or_default();
    Own {
        speed: speed(block.speed, own.speed),
        acceleration: own
            .acceleration
            .map(|own| block.acceleration.unwrap_or(own)),
        left_handed: own.left_handed.map(|own| block.left_handed.unwrap_or(own)),
        natural_scroll: own
            .natural_scroll
            .map(|own| block.natural_scroll.unwrap_or(own)),
    }
}

fn is_mouse(moves_the_pointer: bool, fingers: u32) -> bool {
    moves_the_pointer && fingers == 0
}

fn own(device: &Device) -> Own {
    let profiles = device.config_accel_profiles();
    let both = profiles.contains(&AccelProfile::Flat) && profiles.contains(&AccelProfile::Adaptive);
    Own {
        speed: own_speed(device),
        acceleration: both
            .then(|| device.config_accel_default_profile() != Some(AccelProfile::Flat)),
        left_handed: device
            .config_left_handed_is_available()
            .then(|| device.config_left_handed_default()),
        natural_scroll: device
            .config_scroll_has_natural_scroll()
            .then(|| device.config_scroll_default_natural_scroll_enabled()),
    }
}

fn apply(device: &mut Device, changes: Own) {
    if let Some(acceleration) = changes.acceleration {
        let _ = device.config_accel_set_profile(if acceleration {
            AccelProfile::Adaptive
        } else {
            AccelProfile::Flat
        });
    }
    if let Some(speed) = changes.speed {
        let _ = device.config_accel_set_speed(speed);
    }
    if let Some(left_handed) = changes.left_handed {
        let _ = device.config_left_handed_set(left_handed);
    }
    if let Some(natural) = changes.natural_scroll {
        let _ = device.config_scroll_set_natural_scroll_enabled(natural);
    }
}

pub struct Mice {
    found: Vec<Device>,
    block: Option<Mouse>,
}

impl Mice {
    pub fn new(block: Option<&Mouse>) -> Mice {
        Mice {
            found: Vec::new(),
            block: block.copied(),
        }
    }

    pub fn settings(&mut self, block: Option<&Mouse>) {
        if block == self.block.as_ref() {
            return;
        }
        self.block = block.copied();
        for device in &mut self.found {
            let changes = changes(block, own(device));
            apply(device, changes);
        }
    }

    pub fn added(&mut self, mut device: Device) {
        let moves_the_pointer = device.has_capability(DeviceCapability::Pointer);
        if !is_mouse(moves_the_pointer, device.config_tap_finger_count()) {
            return;
        }
        let changes = changes(self.block.as_ref(), own(&device));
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

    const PLAIN: Own = Own {
        speed: Some(0.0),
        acceleration: Some(true),
        left_handed: Some(false),
        natural_scroll: Some(false),
    };

    #[test]
    fn what_the_file_leaves_out_is_as_the_mouse_has_it_by_itself() {
        let odd = Own {
            speed: Some(-0.25),
            acceleration: Some(false),
            left_handed: Some(true),
            natural_scroll: Some(true),
        };
        for own in [PLAIN, odd] {
            assert_eq!(changes(None, own), own);
            assert_eq!(changes(Some(&Mouse::default()), own), own);
        }
        let block = Mouse {
            left_handed: Some(false),
            ..Mouse::default()
        };
        assert_eq!(
            changes(Some(&block), odd),
            Own {
                left_handed: Some(false),
                ..odd
            }
        );
    }

    #[test]
    fn the_block_is_obeyed_where_the_mouse_offers_it() {
        let block = Mouse {
            speed: Some(-35),
            acceleration: Some(false),
            left_handed: Some(true),
            natural_scroll: Some(true),
        };
        assert_eq!(
            changes(Some(&block), PLAIN),
            Own {
                speed: Some(-0.35),
                acceleration: Some(false),
                left_handed: Some(true),
                natural_scroll: Some(true),
            }
        );
        assert_eq!(changes(Some(&block), Own::default()), Own::default());
    }

    #[test]
    fn the_ends_of_the_speed_are_those_of_libinput() {
        assert_eq!(speed(Some(-100), Some(0.0)), Some(-1.0));
        assert_eq!(speed(Some(0), Some(0.5)), Some(0.0));
        assert_eq!(speed(Some(100), Some(0.0)), Some(1.0));
        assert_eq!(speed(None, Some(0.5)), Some(0.5));
        assert_eq!(speed(Some(100), None), None);
    }

    #[test]
    fn what_moves_the_pointer_and_cannot_tap_is_a_mouse() {
        assert!(is_mouse(true, 0));
        assert!(!is_mouse(true, 3));
        assert!(!is_mouse(false, 0));
    }
}
