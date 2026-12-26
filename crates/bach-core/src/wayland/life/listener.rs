use std::os::fd::AsFd;
use std::time::Instant;

use bach_model::{OnDemand, Run, Time};

use super::lines::{Line, Said};
use super::{Life, Programs, troubled};
use crate::control::Unheard;
use crate::listener::Notice;
use crate::starter::Helper;
use crate::wayland::Server;

const READ_AT_ONCE: usize = 32;
const SAID_MOST: u32 = 64;
const HEARD_NOW: &str = "apps that ask over D-Bus to keep the screens on are heard by Bach now";
const NOT_YET: &str = "has not started yet";
const NO_STARTER: &str = "cannot start: the starter is not running";
const CLOSED: &str = "closed its line";
const UNREAD: &str = "sent a message of the wrong form";

#[derive(Default)]
pub(super) struct Listener {
    wanted: bool,
    demand: OnDemand,
    running: Option<Running>,
    unheard: Option<Unheard>,
    said: u32,
}

struct Running {
    run: Run,
    id: u64,
    line: Option<Line>,
}

impl Listener {
    pub(super) fn due(&self) -> Option<Time> {
        self.demand.due()
    }

    pub(super) fn runs_as(&self, id: u64) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|running| running.id == id)
    }
}

impl<P: Programs> Life<P> {
    pub fn unheard(&self) -> Option<&Unheard> {
        self.listener.unheard.as_ref()
    }

    pub fn hears_askers(&mut self, now: Instant) {
        self.listener.wanted = true;
        self.listener.unheard = Some(Unheard::NoListener(NOT_YET.to_string()));
        self.starts_listening(now);
    }

    pub(super) fn starts_listening(&mut self, now: Instant) {
        let at = self.time(now);
        self.listener.demand.tick(at);
        if !self.listener.wanted {
            return;
        }
        if self.programs.is_none() && self.listener.running.is_none() {
            self.cannot_hear(Unheard::NoListener(NO_STARTER.to_string()));
        }
        while let Some(programs) = self.programs.as_mut()
            && let Some(run) = self.listener.demand.asked(at)
        {
            let started = Line::pair().and_then(|(line, theirs)| {
                self.lock.lines.listens(&line)?;
                let started = programs.start_helper(Helper::Listener, theirs.as_fd());
                let id = started.map_err(|trouble| troubled(&trouble))?;
                let line = Some(line);
                Ok(Running { run, id, line })
            });
            match started {
                Ok(running) => self.listener.running = Some(running),
                Err(why) => {
                    self.listener.demand.ended(run, at);
                    self.cannot_hear(Unheard::NoListener(format!("cannot start: {why}")));
                }
            }
        }
    }

    pub(super) fn listener_started(&mut self, now: Instant) {
        let at = self.time(now);
        if let Some(running) = self.listener.running.as_mut() {
            self.listener.demand.started(running.run, at);
            if let Some(line) = running.line.as_mut() {
                line.runs();
            }
        }
    }

    pub(super) fn listener_ended(&mut self, how: &str, server: &mut Server, now: Instant) {
        let Some(running) = self.listener.running.take() else {
            return;
        };
        server.forgets_the_bus();
        self.listener.demand.ended(running.run, self.time(now));
        self.cannot_hear(Unheard::NoListener(how.to_string()));
        self.starts_listening(now);
    }

    pub(super) fn stops_listening(&mut self, server: &mut Server) {
        self.listener.wanted = false;
        server.forgets_the_bus();
        if let Some(running) = self.listener.running.take() {
            self.end_program(running.id, self.started);
        }
    }

    pub(super) fn follow_the_listener(&mut self, server: &mut Server, now: Instant) {
        for _ in 0..READ_AT_ONCE {
            let running = self.listener.running.as_mut();
            let Some(line) = running.and_then(|running| running.line.as_mut()) else {
                return;
            };
            let notice = match line.hears() {
                Said::Nothing => return,
                Said::Closed => {
                    self.listener.unheard = Some(Unheard::NoListener(CLOSED.to_string()));
                    return self.lets_the_listener_go(server, now);
                }
                Said::Text(text) => Notice::read(&text),
                Said::Unread => None,
            };
            let Some(notice) = notice else {
                self.cannot_hear(Unheard::NoListener(UNREAD.to_string()));
                return self.lets_the_listener_go(server, now);
            };
            self.is_told_by_the_listener(notice, server);
        }
    }

    fn is_told_by_the_listener(&mut self, notice: Notice, server: &mut Server) {
        let unheard = match notice {
            Notice::Asks(number, who) => return server.asked_over_the_bus(number, who),
            Notice::Stops(number) => return server.asks_no_more(number),
            Notice::Hears => {
                let before = self.listener.unheard.take();
                if before.is_some() && self.listener.said > 0 {
                    self.says_who_listens(HEARD_NOW.to_string(), HEARD_NOW.to_string());
                }
                return;
            }
            Notice::NoBus(why) => Unheard::NoBus(why),
            Notice::Another { name, process } => Unheard::Another { name, process },
        };
        server.forgets_the_bus();
        self.cannot_hear(unheard);
    }

    fn lets_the_listener_go(&mut self, server: &mut Server, now: Instant) {
        server.forgets_the_bus();
        if let Some(running) = self.listener.running.as_mut() {
            running.line = None;
            let id = running.id;
            self.end_program(id, now);
        }
    }

    fn cannot_hear(&mut self, why: Unheard) {
        let (shown, recorded) = (why.shown(), why.recorded());
        if self.listener.unheard.replace(why.clone()) != Some(why) {
            self.says_who_listens(shown, recorded);
        }
    }

    fn says_who_listens(&mut self, shown: String, recorded: String) {
        if self.listener.said < SAID_MOST {
            self.listener.said += 1;
            self.say_named(shown, recorded);
        }
    }
}
