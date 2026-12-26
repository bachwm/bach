use std::path::PathBuf;
use std::time::{Duration, Instant};

use bach_config::login::Login;
use bach_model::LoginEnd;

use super::play::{NO_STARTER, Piece};
use crate::says;
use crate::wayland::{Greeting, Programs, Server, Undone};

const DARK_FOR: Duration = Duration::from_secs(3);
const BUSY_AT_MOST: Duration = Duration::from_secs(10);
const TOO_BUSY: &str = "the program that starts programs for the stage takes no word any more, so the last login cannot be ended and the stage cannot go on";
const NO_POWER: &str = "the stage leaves the computer as it is";

pub struct LogsIn<P> {
    login: Login,
    guard: PathBuf,
    greeting: Option<Greeting<P>>,
    starter: Option<P>,
    again: Option<Instant>,
    said: Vec<String>,
}

impl<P: Programs> LogsIn<P> {
    pub fn new(starter: P, login: Login, guard: PathBuf) -> LogsIn<P> {
        LogsIn {
            login,
            guard,
            greeting: None,
            starter: Some(starter),
            again: None,
            said: Vec::new(),
        }
    }

    fn starter(&mut self, server: &mut Server) -> Option<P> {
        match self.greeting.as_mut() {
            Some(greeting) => greeting.stop(server),
            None => self.starter.take(),
        }
    }
}

fn told(end: LoginEnd) -> String {
    let what = match end {
        LoginEnd::SessionStarts => "logged in: here the chosen session would start",
        LoginEnd::GaveUp => "given up: here the text login would come",
        LoginEnd::Failed => "failed: here Bach would be started anew",
    };
    let seconds = DARK_FOR.as_secs();
    format!("{what}. The login comes back in {seconds} seconds")
}

impl<P: Programs> Piece<P> for LogsIn<P> {
    fn begins(&mut self, server: &mut Server, now: Instant) {
        let starter = self.starter(server);
        self.again = None;
        server.starts_in_the_first_layout();
        let greeting = Greeting::new(starter, &self.login, &self.guard, server, now);
        self.greeting.insert(greeting).tick(server, now);
    }

    fn hears(&mut self, _server: &Server, pressed: bool) -> bool {
        !pressed || !self.is_dark()
    }

    fn crashes(&mut self, _server: &mut Server, _now: Instant) {
        let greeting = self.greeting.as_mut();
        let kills = greeting.is_some_and(Greeting::kills_the_login_program);
        says::line(if kills {
            "F4 crashes the login program"
        } else {
            "F4 does nothing: no login program runs"
        });
    }

    fn goes_on(&mut self, server: &mut Server, now: Instant) -> Result<(), String> {
        let Some(greeting) = self.greeting.as_mut() else {
            return Err(NO_STARTER.to_string());
        };
        if !greeting.heard(server, now) {
            return Err(NO_STARTER.to_string());
        }
        if let Some(again) = self.again {
            self.said.extend(greeting.said());
            let has_let_go = greeting.has_let_go();
            if !has_let_go && again + BUSY_AT_MOST <= now {
                return Err(TOO_BUSY.to_string());
            }
            if has_let_go && again <= now {
                self.begins(server, now);
            }
            return Ok(());
        }
        if greeting.due().is_some_and(|due| due <= now) {
            greeting.tick(server, now);
        }
        greeting.follow(server, now);
        if greeting.power_asked().is_some() {
            greeting.power_answered(Err(Undone::Refused(NO_POWER.to_string())));
        }
        if let Some(end) = greeting.has_ended() {
            greeting.lets_go(server, now);
            self.said.push(told(end));
            self.again = Some(now + DARK_FOR);
        }
        self.said.extend(greeting.said());
        greeting.noted();
        Ok(())
    }

    fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    fn is_dark(&self) -> bool {
        self.again.is_some()
    }

    fn ends(&mut self, server: &mut Server) -> Option<P> {
        self.starter(server)
    }
}
