use std::time::Instant;

use bach_config::Settings;
use bach_model::DeviceId;
use smithay::backend::input::Device as _;
use smithay::backend::session::Session;
use smithay::reexports::input::{Device, Libinput};

use super::devices::Devices;
use super::mouse::Mice;
use super::released::{self, Kept, LateRelease};
use super::touchpad::Pads;
use crate::escape::{Action, EscapeKeys};

pub struct Inputs {
    libinput: Libinput,
    held: Kept,
    keys: EscapeKeys<String>,
    devices: Devices,
    pads: Pads,
    mice: Mice,
}

impl Inputs {
    pub fn on<S: Session + Clone + 'static>(
        session: &S,
        settings: &Settings,
    ) -> Result<Inputs, String> {
        let held = Kept::default();
        let mut libinput = Libinput::new_with_udev(LateRelease::new(session.clone(), held.clone()));
        libinput
            .udev_assign_seat(&session.seat())
            .map_err(|()| "cannot read the keyboards on this seat".to_string())?;
        Ok(Inputs {
            libinput,
            held,
            keys: EscapeKeys::default(),
            devices: Devices::default(),
            pads: Pads::new(settings.touchpad.as_ref()),
            mice: Mice::new(settings.mouse.as_ref()),
        })
    }

    pub fn libinput(&self) -> Libinput {
        self.libinput.clone()
    }

    pub fn settings(&mut self, settings: &Settings) {
        self.pads.settings(settings.touchpad.as_ref());
        self.mice.settings(settings.mouse.as_ref());
    }

    pub fn escape(&mut self, device: String, code: u32, pressed: bool) -> Option<Action> {
        self.keys.key(device, code, pressed)
    }

    pub fn id(&mut self, device: &str) -> Option<DeviceId> {
        self.devices.id(device)
    }

    pub fn added(&mut self, device: Device) {
        self.pads.added(device.clone());
        self.mice.added(device);
    }

    pub fn removed(&mut self, device: &Device) -> Option<DeviceId> {
        self.pads.removed(device);
        self.mice.removed(device);
        let name = device.id();
        self.keys.device_removed(&name);
        self.devices.gone(&name)
    }

    pub fn go(&mut self) {
        self.keys.release_all();
        self.devices.all_gone();
        self.pads.all_gone();
        self.mice.all_gone();
        self.libinput.suspend();
    }

    pub fn come_back(&mut self) -> bool {
        self.keys.release_all();
        self.libinput.resume().is_ok()
    }

    pub fn held_until(&self) -> Option<Instant> {
        self.held.try_borrow().ok().and_then(|held| held.due())
    }

    pub fn held_long_enough(&self, now: Instant) -> bool {
        self.held.try_borrow().is_ok_and(|held| held.ripe(now))
    }

    pub fn let_go<S: Session>(&self, session: &mut S) {
        released::release(session, &self.held);
    }
}
