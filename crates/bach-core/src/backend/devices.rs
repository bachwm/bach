use bach_model::{DEVICES, DeviceId};

#[derive(Default)]
pub struct Devices {
    known: Vec<(String, DeviceId)>,
    last: u64,
}

impl Devices {
    pub fn id(&mut self, name: &str) -> Option<DeviceId> {
        if let Some((_, id)) = self.known.iter().find(|(known, _)| known == name) {
            return Some(*id);
        }
        if self.known.len() >= DEVICES {
            return None;
        }
        self.last = self.last.checked_add(1)?;
        let id = DeviceId(self.last);
        self.known.push((name.to_owned(), id));
        Some(id)
    }

    pub fn gone(&mut self, name: &str) -> Option<DeviceId> {
        let at = self.known.iter().position(|(known, _)| known == name)?;
        Some(self.known.swap_remove(at).1)
    }

    pub fn all_gone(&mut self) {
        self.known.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_keeps_its_number_until_it_goes_and_a_new_one_never_takes_an_old_number() {
        let mut devices = Devices::default();
        let mouse = devices.id("event3").unwrap();
        let keyboard = devices.id("event4").unwrap();
        assert_ne!(mouse, keyboard);
        assert_ne!(mouse, DeviceId(0));
        assert_eq!(devices.id("event3"), Some(mouse));
        assert_eq!(devices.gone("event3"), Some(mouse));
        assert_eq!(devices.gone("event3"), None);
        let again = devices.id("event3").unwrap();
        assert_ne!(again, mouse);
        assert_ne!(again, keyboard);
    }

    #[test]
    fn no_more_devices_are_numbered_than_the_input_rules_take() {
        let mut devices = Devices::default();
        for at in 0..DEVICES {
            assert!(devices.id(&format!("event{at}")).is_some());
        }
        assert_eq!(devices.id("one-too-many"), None);
        assert!(devices.id("event0").is_some());
        devices.gone("event0");
        assert!(devices.id("one-too-many").is_some());
        devices.all_gone();
        assert!(devices.id("fresh").is_some());
    }
}
