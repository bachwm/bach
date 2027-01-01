use std::os::fd::{BorrowedFd, OwnedFd};
use std::time::Instant;

use bach_kit::keyboard::Keyboard;

use crate::look::{Backdrop, Field, Login, Spot};

pub trait Front {
    fn guard(&self) -> BorrowedFd<'_>;
    fn hears_the_guard(&mut self, now: Instant) -> Result<bool, String>;
    fn board(&mut self) -> &mut Keyboard;
    fn is_pressed(&mut self, serial: u32, code: u32, now: Instant);
    fn goes_on(&mut self, now: Instant) -> Result<(), String>;
    fn changes_at(&self, now: Instant) -> Instant;
    fn shows(&self, now: Instant) -> (Option<Field>, Option<Login>);
    fn ends(&mut self);

    fn hears_bach(&mut self, _said: &str, _handles: Vec<OwnedFd>) -> Option<Backdrop> {
        None
    }

    fn asks_bach(&mut self) -> Option<&'static str> {
        None
    }

    fn is_under_the_pointer(&mut self, _spot: Option<Spot>) {}

    fn is_pointed_at(&mut self, _spot: Option<Spot>) {}

    fn is_clicked(&mut self, _spot: Option<Spot>, _now: Instant) {}

    fn is_scrolled(&mut self, _by: f64) {}
}
