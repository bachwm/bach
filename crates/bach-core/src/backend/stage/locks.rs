use std::time::Instant;

use bach_config::{Lock, LockContract, Locking};

use super::plan::{self, Cues};
use super::play::{NO_STARTER, Piece};
use crate::says;
use crate::wayland::{Life, Programs, Server};

const NOWHERE: &str = "bach-lock-stage";

pub struct Locks<P> {
    life: Life<P>,
    lock: Lock,
    cues: Cues,
}

impl<P: Programs> Locks<P> {
    pub fn new(starter: P, lock: Lock, now: Instant) -> Locks<P> {
        let mut life = Life::new(Some(starter), None, None, NOWHERE.to_string(), now);
        life.lock_comes_back_with("F4");
        Locks {
            life,
            cues: Cues::when(lock.contract == LockContract::Guarded),
            lock,
        }
    }

    fn locks(&mut self, why: &str, server: &mut Server, now: Instant) {
        if let Err(why) = self.life.locks_for(why, server, now) {
            says::line(&why);
        }
    }
}

impl<P: Programs> Piece<P> for Locks<P> {
    fn begins(&mut self, server: &mut Server, now: Instant) {
        let says = Locking::With(self.lock.clone());
        self.life.locks_with(&says, server, now);
        if self.lock.contract == LockContract::Plain {
            self.locks(plan::BEGINS, server, now);
        }
    }

    fn hears(&mut self, server: &Server, pressed: bool) -> bool {
        self.cues.hears(pressed, server.locked())
    }

    fn crashes(&mut self, server: &mut Server, now: Instant) {
        if !server.locked() {
            return says::line("F4 does nothing while the stage is open");
        }
        if self.life.kills_the_lock_program() {
            return says::line("F4 crashes the lock program");
        }
        let asked = "F4 asks for the lock program anew";
        if let Err(why) = self.life.lock_is_taken(None, asked, server, now) {
            says::line(&format!("F4 does nothing: {why}"));
        }
    }

    fn goes_on(&mut self, server: &mut Server, now: Instant) -> Result<(), String> {
        if !self.life.heard(server, now) {
            return Err(NO_STARTER.to_string());
        }
        if self.life.due().is_some_and(|due| due <= now) {
            self.life.tick(server, now);
        }
        self.life.follow(server, now);
        let status = self.life.lock_status(now);
        let prepared = status.is_some_and(|status| status.prepared.is_some());
        let let_go = server.no_key_is_down();
        if let Some(why) = self.cues.locks(prepared, let_go) {
            self.locks(why, server, now);
        }
        Ok(())
    }

    fn said(&mut self) -> Vec<String> {
        self.life.lock_noted();
        self.life.said()
    }

    fn is_dark(&self) -> bool {
        false
    }

    fn ends(&mut self, server: &mut Server) -> Option<P> {
        self.life.stop(server)
    }
}
