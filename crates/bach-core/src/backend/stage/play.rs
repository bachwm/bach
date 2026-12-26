use std::time::Instant;

use super::screens::Screens;
use crate::says;
use crate::wayland::Server;

pub const NO_STARTER: &str =
    "the program that starts programs for the stage is gone, so the stage cannot go on";

pub trait Piece<P> {
    fn begins(&mut self, server: &mut Server, now: Instant);
    fn hears(&mut self, server: &Server, pressed: bool) -> bool;
    fn crashes(&mut self, server: &mut Server, now: Instant);
    fn goes_on(&mut self, server: &mut Server, now: Instant) -> Result<(), String>;
    fn said(&mut self) -> Vec<String>;
    fn is_dark(&self) -> bool;
    fn ends(&mut self, server: &mut Server) -> Option<P>;
}

pub struct Play<P> {
    pub server: Server,
    pub screens: Screens,
    piece: Box<dyn Piece<P>>,
}

impl<P> Play<P> {
    pub fn new(server: Server, piece: Box<dyn Piece<P>>) -> Play<P> {
        Play {
            server,
            screens: Screens::default(),
            piece,
        }
    }

    pub fn begins(&mut self, now: Instant) {
        self.piece.begins(&mut self.server, now);
    }

    pub fn fits(&mut self, window: (i32, i32), factor: f64) {
        self.screens.fit(window, factor, &mut self.server);
    }

    pub fn key(&mut self, code: u32, pressed: bool) {
        if self.piece.hears(&self.server, pressed) {
            self.server.key(code, pressed);
        }
    }

    pub fn crashes(&mut self, now: Instant) {
        self.piece.crashes(&mut self.server, now);
    }

    pub fn turns(&mut self, now: Instant) -> Result<(), String> {
        let went_on = self.piece.goes_on(&mut self.server, now);
        self.screens.are_dark = self.piece.is_dark();
        self.server.tick_beside_screens(now);
        self.tells();
        went_on
    }

    pub fn ends(&mut self) -> Option<P> {
        let starter = self.piece.ends(&mut self.server);
        self.tells();
        starter
    }

    fn tells(&mut self) {
        if let Err(error) = self.server.flush() {
            says::line(&error);
        }
        for app in self.server.farewells() {
            says::line(&app.shown);
        }
        for line in self.piece.said() {
            says::line(&line);
        }
    }
}
