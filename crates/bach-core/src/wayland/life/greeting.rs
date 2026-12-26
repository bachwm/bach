use std::collections::{BTreeMap, VecDeque};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bach_config::login::{LOGIN_CONTRACT, Login, OWN_LOGIN};
use bach_config::{Command, Settings};
use bach_model::{
    Failure, Greeter, GreeterAct as Act, GreeterStanding as Standing, Greets, LoginEnd, Run, Time,
};
use smithay::reexports::wayland_server::backend::ClientId;

use super::endings::Endings;
use super::guard::{self, Guard, News, broke, number, reason};
use super::guarded::{self, Contract, Talk};
use super::lines::{self, Lines};
use super::lock::ENDED_WITHIN;
use super::looks::{Found, Reading};
use super::{Programs, SAID_MOST, ended, troubled};
use crate::starter::{Heard, Helper, Own};
use crate::wayland::Server;
use crate::wayland::lock::MayLock;

const LOGS_IN: Contract = Contract {
    name: LOGIN_CONTRACT,
    told_as: "BACH_LOGIN_CONTRACT",
    line_as: "BACH_LOGIN_LINE",
    own: Own::Login,
    words: &[SLEEP, RESTART, OFF],
};
const SLEEP: &str = "power sleep";
const RESTART: &str = "power restart";
const OFF: &str = "power off";
const PICTURE: &str = "picture";
const SLEPT: &str = "the computer slept: the login begins anew";
const NO_GUARD: &str = "cannot start the guard of the login";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Sleep,
    Restart,
    Off,
}

impl Power {
    pub fn told(self) -> &'static str {
        match self {
            Power::Sleep => "a sleep",
            Power::Restart => "a restart",
            Power::Off => "switching the computer off",
        }
    }

    fn failed(self) -> &'static str {
        match self {
            Power::Sleep => "power-failed sleep",
            Power::Restart => "power-failed restart",
            Power::Off => "power-failed off",
        }
    }

    fn unsure(self) -> &'static str {
        match self {
            Power::Sleep => "power-unsure sleep",
            Power::Restart => "power-unsure restart",
            Power::Off => "power-unsure off",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undone {
    Refused(String),
    Unsure(String),
}

struct Wish {
    power: Power,
    run: Run,
    is_passed_on: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Word {
    Broken(u64, String),
    Slept(u64),
    Unable(String),
    Failed(String),
    Started,
    Last(u32),
}

enum Look {
    Unasked(PathBuf),
    Reads(Reading),
    Shows(OwnedFd),
}

struct Program {
    run: Run,
    id: u64,
    number: u64,
    talk: Talk,
    client: Option<ClientId>,
    has_the_screens: bool,
    has_a_picture: bool,
}

pub struct Greeting<P> {
    greeter: Greeter,
    programs: Option<P>,
    named: Option<Command>,
    begins: String,
    started: Instant,
    lines: Lines,
    guard: Option<Guard<Word>>,
    program: Option<Program>,
    launching_guard: Option<Run>,
    launching: Option<(Run, Greets)>,
    starts: u64,
    leaving: BTreeMap<u64, Instant>,
    endings: Endings,
    wish: Option<Wish>,
    look: Option<Look>,
    a_program_failed: bool,
    has_its_own_monitors: bool,
    monitors: Option<Settings>,
    end: Option<LoginEnd>,
    seen: Standing,
    said: Vec<String>,
    noted: Vec<String>,
}

fn places_monitors(settings: &Settings) -> bool {
    !(settings.names.is_empty() && settings.outputs.is_empty() && settings.main_screen.is_empty())
}

impl<P: Programs> Greeting<P> {
    pub fn new(
        programs: Option<P>,
        login: &Login,
        guard: &Path,
        server: &mut Server,
        now: Instant,
    ) -> Greeting<P> {
        server.offers_lock();
        server.locks();
        server.may_lock(MayLock::Only(None));
        let keeps = match login.shows_last_name {
            true => "remembers",
            false => "forgets",
        };
        let greeter = Greeter::new(login.program.is_some(), Time(0));
        let mut greeting = Greeting {
            seen: greeter.standing(),
            greeter,
            programs,
            named: login.program.clone(),
            begins: format!("login {keeps} {}", guard.display()),
            started: now,
            lines: Lines::default(),
            guard: None,
            program: None,
            launching_guard: None,
            launching: None,
            starts: 0,
            leaving: BTreeMap::new(),
            endings: Endings::default(),
            wish: None,
            look: None,
            a_program_failed: false,
            has_its_own_monitors: places_monitors(&login.settings),
            monitors: None,
            end: None,
            said: Vec::new(),
            noted: Vec::new(),
        };
        if greeting.programs.is_none() {
            greeting.loses_the_starter(server, now);
        }
        greeting
    }

    pub fn finds_looks(&mut self, at: PathBuf) {
        self.look = Some(Look::Unasked(at));
    }

    pub fn monitors_found(&mut self) -> Option<Settings> {
        self.monitors.take()
    }

    pub fn has_ended(&self) -> Option<LoginEnd> {
        self.end
    }

    pub fn power_asked(&mut self) -> Option<Power> {
        let wish = self.wish.as_mut().filter(|wish| !wish.is_passed_on)?;
        wish.is_passed_on = true;
        let power = wish.power;
        self.say(&format!("the login asks logind for {}", power.told()));
        Some(power)
    }

    pub fn power_answered(&mut self, answer: Result<(), Undone>) {
        let Some(Wish { power, run, .. }) = self.wish.take() else {
            return;
        };
        let (says, why, word) = match answer {
            Ok(()) => return,
            Err(Undone::Refused(why)) => ("nothing came of", why, power.failed()),
            Err(Undone::Unsure(why)) => ("it is not known what came of", why, power.unsure()),
        };
        let says = format!("{says} {}", power.told());
        self.say_named(format!("{says}: {why}"), &says);
        if let Some(program) = self.program.as_ref().filter(|program| program.run == run) {
            program.talk.says(word);
        }
    }

    fn wants(&mut self, run: Run, power: Power) {
        match &mut self.wish {
            None => {
                let is_passed_on = false;
                self.wish = Some(Wish {
                    power,
                    run,
                    is_passed_on,
                });
            }
            Some(wish) if wish.power == power => wish.run = run,
            Some(_) => {
                if let Some(program) = &self.program {
                    program.talk.says(power.failed());
                }
            }
        }
    }

    pub fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    pub fn noted(&mut self) -> Vec<String> {
        std::mem::take(&mut self.noted)
    }

    pub fn lines(&self) -> Option<BorrowedFd<'_>> {
        self.lines.waits()
    }

    pub fn due(&self) -> Option<Instant> {
        let waits = self.launching.is_some() || self.launching_guard.is_some();
        let gone_by = self.leaving.values().max().copied().filter(|_| waits);
        let model = self.greeter.due();
        let model = model.map(|at| self.started + Duration::from_millis(at.0));
        let guard = self.guard.as_ref().map(Guard::due);
        let program = self.program.as_ref();
        let program = program.and_then(|program| program.talk.due());
        [model, guard, program, gone_by, self.endings.due()]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn tick(&mut self, server: &mut Server, now: Instant) {
        self.asks_to_end(now);
        self.leaving.retain(|_, until| *until > now);
        self.follow(server, now);
        let acts = self.greeter.tick(self.time(now));
        let shown_to = self.program.as_ref().map(|program| program.run);
        if shown_to.is_some_and(|run| acts.contains(&Act::End(run))) {
            self.shows_no_picture_again();
        }
        self.does(acts, server, now);
        self.goes_on(server, now);
    }

    pub fn follow(&mut self, server: &mut Server, now: Instant) {
        self.hears_the_guard(server, now);
        self.hears_of_the_look();
        self.hears_the_program(server, now);
        let news = server.lock_news();
        if news.emergency {
            self.say("the emergency key ends the login screen: a text login comes");
            let acts = self.greeter.emergency();
            self.does(acts, server, now);
        }
        if let Some((run, client, had)) = self.on_the_screens() {
            let has = news.holder.as_ref() == Some(&client);
            if has && !had {
                self.say("the login program has the screens");
                if let Some(program) = &mut self.program {
                    program.has_the_screens = true;
                }
            }
            if news.asks_to_open.as_ref() == Some(&client) {
                let how = "asked to open the screens, which no login does";
                self.loses(run, Failure::Gone, how, server, now);
            } else if !server.connected(&client) {
                let how = "closed its connection";
                self.loses(run, Failure::Gone, how, server, now);
            } else if had && !has {
                let how = "gave the screens back";
                self.loses(run, Failure::Gone, how, server, now);
            }
        }
        self.greeter.glances(server.glance(), self.time(now));
    }

    pub fn heard(&mut self, server: &mut Server, now: Instant) -> bool {
        let Some(programs) = self.programs.as_mut() else {
            return false;
        };
        let Ok(heard) = programs.heard() else {
            self.loses_the_starter(server, now);
            return false;
        };
        self.asks_to_end(now);
        for one in heard {
            match one {
                Heard::Started { id, pid } => self.runs(id, pid, now),
                Heard::Failed { id, why } => self.could_not_start(id, &why, server, now),
                Heard::Ended { id, how } => {
                    self.follow(server, now);
                    let how = ended(how);
                    if let Some(run) = self.guard_with(id) {
                        self.guard_goes(run, &format!("ended: {how}"), server, now);
                    } else if let Some(run) = self.program_with(id) {
                        let how = format!("ended: {how}");
                        self.loses(run, Failure::Gone, &how, server, now);
                    }
                    self.is_rid_of(id, server, now);
                }
            }
        }
        true
    }

    pub fn sleeps(&mut self, server: &mut Server, now: Instant) {
        let acts = self.greeter.sleeps(self.time(now));
        self.does(acts, server, now);
    }

    pub fn woke(&mut self, server: &mut Server, now: Instant) {
        if self.program.is_some() {
            self.say(SLEPT);
        }
        let acts = self.greeter.woke(self.time(now));
        self.does(acts, server, now);
    }

    pub fn stop(&mut self, server: &mut Server) -> Option<P> {
        self.lets_go(server, self.started);
        self.programs.take()
    }

    pub(crate) fn lets_go(&mut self, server: &mut Server, now: Instant) {
        let guard = self.guard.as_ref().map(|guard| guard.run);
        let program = self.program.as_ref().map(|program| program.run);
        for run in [guard, program].into_iter().flatten() {
            self.ends(run, server, now);
        }
    }

    pub(crate) fn has_let_go(&self) -> bool {
        !self.endings.wait()
    }

    pub(crate) fn kills_the_login_program(&mut self) -> bool {
        let id = self.program.as_ref().map(|program| program.id);
        id.zip(self.programs.as_mut())
            .is_some_and(|(id, programs)| programs.kill(id).is_ok())
    }

    fn hears_the_guard(&mut self, server: &mut Server, now: Instant) {
        while let Some(guard) = self.guard.as_mut() {
            let run = guard.run;
            match guard.hears(now) {
                None => return,
                Some(News::Here) => {
                    if !guard.begins(&self.begins) {
                        self.guard_goes(run, "does not read its line", server, now);
                    }
                }
                Some(News::Says(word)) => self.guard_says(run, word, server, now),
                Some(News::Fails(how)) => self.guard_goes(run, &how, server, now),
            }
        }
    }

    fn guard_says(&mut self, guard: Run, word: Word, server: &mut Server, now: Instant) {
        let at = self.time(now);
        let acts = match word {
            Word::Broken(number, how) => {
                if let Some(run) = self.program_numbered(number) {
                    let says = "the login program broke its contract with the guard";
                    self.say_named(format!("{says} ({how})"), says);
                    self.goes(run, Failure::Gone, server, now);
                }
                return;
            }
            Word::Slept(number) => match self.program_numbered(number) {
                Some(run) => {
                    self.say(SLEPT);
                    self.greeter.guard_let_go(run, at)
                }
                None => return,
            },
            Word::Unable(why) => {
                let says = "nobody can log in here";
                self.say_named(format!("{says}: {why}"), says);
                self.greeter.nobody_can_log_in(guard, at);
                Vec::new()
            }
            Word::Failed(why) => {
                let says = "the guard of the login cannot go on";
                self.say_named(format!("{says}: {why}"), says);
                self.greeter.service_is_gone(guard)
            }
            Word::Last(user) => {
                self.looks_for(user);
                return;
            }
            Word::Started => {
                self.say("somebody logged in, and greetd starts the session");
                self.greeter.session_starts(guard)
            }
        };
        self.does(acts, server, now);
    }

    fn guard_goes(&mut self, run: Run, how: &str, server: &mut Server, now: Instant) {
        self.say(&format!("the guard of the login {how}"));
        self.guard_is_gone(run, server, now);
    }

    fn guard_is_gone(&mut self, run: Run, server: &mut Server, now: Instant) {
        let acts = self.greeter.guard_ended(run, self.time(now));
        self.ends(run, server, now);
        self.does(acts, server, now);
    }

    fn hears_the_program(&mut self, server: &mut Server, now: Instant) {
        while let Some(program) = self.program.as_mut() {
            let run = program.run;
            match program.talk.hears(now) {
                None => return,
                Some(guarded::News::Asks(word)) => {
                    if let Some(power) = asked(word) {
                        self.wants(run, power);
                    }
                }
                Some(guarded::News::Speaks) => {
                    self.shows_the_picture();
                    if let Err(why) = self.hands_over(server) {
                        let how = format!("could not be given the screens: {why}");
                        self.loses(run, Failure::Gone, &how, server, now);
                    }
                }
                Some(guarded::News::Fails(failure, how)) => {
                    self.loses(run, failure, &how, server, now);
                }
            }
        }
    }

    fn looks_for(&mut self, user: u32) {
        let look = self.look.take_if(|look| matches!(look, Look::Unasked(_)));
        let Some(Look::Unasked(at)) = look else {
            return;
        };
        match Reading::begins(&self.lines, at, user) {
            Ok(reading) => self.look = Some(Look::Reads(reading)),
            Err(why) => self.has_no_look(&why),
        }
    }

    fn hears_of_the_look(&mut self) {
        let Some(Look::Reads(reading)) = self.look.as_mut() else {
            return;
        };
        let Some(Found { picture, monitors }) = reading.is_over() else {
            return;
        };
        self.look = None;
        match monitors {
            Ok(None) => {}
            Ok(Some(_)) if self.has_its_own_monitors => {}
            Ok(Some(monitors)) => {
                self.say("the monitors stand as whoever logged in last had them");
                self.monitors = Some(monitors);
            }
            Err(why) => {
                let says = "it cannot be read how whoever logged in last had the monitors";
                self.say_named(format!("{says}: {why}"), says);
            }
        }
        match picture {
            _ if self.a_program_failed => {}
            Ok(None) => {}
            Ok(Some(picture)) => {
                self.say("the picture of whoever logged in last is read");
                self.look = Some(Look::Shows(picture));
                self.shows_the_picture();
            }
            Err(why) => self.has_no_look(&why),
        }
    }

    fn shows_no_picture_again(&mut self) {
        self.a_program_failed = true;
        self.look.take_if(|look| matches!(look, Look::Shows(_)));
    }

    fn has_no_look(&mut self, why: &str) {
        let says = "the picture of whoever logged in last cannot be shown";
        self.say_named(format!("{says}: {why}"), says);
    }

    fn shows_the_picture(&mut self) {
        let (Some(Look::Shows(picture)), Some(program)) = (&self.look, &mut self.program) else {
            return;
        };
        if !program.has_a_picture && program.talk.gives(PICTURE, picture) {
            program.has_a_picture = true;
            self.say("the login program got the picture of whoever logged in last");
        }
    }

    fn hands_over(&mut self, server: &mut Server) -> Result<(), String> {
        let (ours, theirs) = UnixStream::pair().map_err(|error| error.to_string())?;
        let (for_guard, for_program) = lines::pair()?;
        let program = self.program.as_mut().ok_or("it is gone")?;
        let guard = self.guard.as_mut().ok_or("the guard is gone")?;
        let client = server.welcome_login_program(ours)?;
        server.may_lock(MayLock::Only(Some(client.clone())));
        program.client = Some(client);
        if !program.talk.starts("start", &theirs, &for_program) {
            return Err("its line is full".to_string());
        }
        if !guard.gets(program.number, for_guard) {
            return Err("the guard's line is full".to_string());
        }
        Ok(())
    }

    fn loses(&mut self, run: Run, failure: Failure, how: &str, server: &mut Server, now: Instant) {
        let says = |how: &str| format!("the login program {how}");
        let noted = match failure {
            Failure::Misfit => "does not fit its contract",
            Failure::Gone => how,
        };
        self.say_named(says(how), &says(noted));
        self.goes(run, failure, server, now);
    }

    fn goes(&mut self, run: Run, failure: Failure, server: &mut Server, now: Instant) {
        self.shows_no_picture_again();
        let acts = self.greeter.ended(run, failure, self.time(now));
        self.ends(run, server, now);
        self.does(acts, server, now);
    }

    fn runs(&mut self, id: u64, pid: u32, now: Instant) {
        let at = self.time(now);
        if let Some(guard) = self.guard.as_mut().filter(|guard| guard.id == id) {
            guard.runs();
            self.say(&format!("the guard of the login runs as process {pid}"));
        } else if let Some(program) = self.program.as_mut().filter(|program| program.id == id) {
            program.talk.runs(now);
            self.greeter.launched(program.run, at);
            self.say(&format!("the login program runs as process {pid}"));
        }
    }

    fn could_not_start(&mut self, id: u64, why: &str, server: &mut Server, now: Instant) {
        if let Some(run) = self.guard_with(id) {
            self.say_named(format!("{NO_GUARD}: {why}"), NO_GUARD);
            self.guard_is_gone(run, server, now);
        } else if let Some(run) = self.program_with(id) {
            let how = format!("could not start: {why}");
            self.loses(run, Failure::Misfit, &how, server, now);
        }
        self.is_rid_of(id, server, now);
    }

    fn is_rid_of(&mut self, id: u64, server: &mut Server, now: Instant) {
        if self.leaving.remove(&id).is_some() {
            self.goes_on(server, now);
        }
    }

    fn loses_the_starter(&mut self, server: &mut Server, now: Instant) {
        self.programs = None;
        self.leaving.clear();
        self.endings = Endings::default();
        self.say("Bach can start no login program any more");
        let acts = self.greeter.starter_gone();
        self.does(acts, server, now);
        self.goes_on(server, now);
    }

    fn does(&mut self, acts: Vec<Act>, server: &mut Server, now: Instant) {
        let mut queue: VecDeque<Act> = acts.into();
        while let Some(act) = queue.pop_front() {
            match act {
                Act::StartGuard(run) => self.launching_guard = Some(run),
                Act::Start(run, who) => {
                    self.launching = Some((run, who));
                    queue.extend(self.launches(now));
                }
                Act::End(run) => self.ends(run, server, now),
                Act::Finish(end) => self.end = Some(end),
            }
        }
        let standing = self.greeter.standing();
        if std::mem::replace(&mut self.seen, standing) == standing {
            return;
        }
        match standing {
            Standing::Waiting { at, .. } if at > self.time(now) => {
                let seconds = at.0.saturating_sub(self.time(now).0).div_ceil(1_000);
                self.say(&format!("a login program is started again in {seconds} s"));
            }
            Standing::Finished(LoginEnd::GaveUp) => {
                self.say("the login screen is given up: a text login comes");
            }
            _ => {}
        }
    }

    fn goes_on(&mut self, server: &mut Server, now: Instant) {
        let acts = self.launches(now);
        self.does(acts, server, now);
    }

    fn launches(&mut self, now: Instant) -> Vec<Act> {
        if !self.leaving.is_empty() {
            return Vec::new();
        }
        let at = self.time(now);
        if let Some(run) = self.launching_guard.take()
            && let Err(why) = self.launches_the_guard(run, now)
        {
            self.say_named(format!("{NO_GUARD}: {why}"), NO_GUARD);
            return self.greeter.guard_ended(run, at);
        }
        let Some((run, who)) = self.launching.take() else {
            return Vec::new();
        };
        if let Err(why) = self.launches_a_program(run, who, now) {
            let says = "cannot start the login program";
            self.say_named(format!("{says}: {why}"), says);
            return self.greeter.ended(run, Failure::Gone, at);
        }
        Vec::new()
    }

    fn launches_the_guard(&mut self, run: Run, now: Instant) -> Result<(), String> {
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (line, theirs) = guard::line(&self.lines)?;
        let started = programs.start_helper(Helper::LoginGuard, theirs.as_fd());
        let id = started.map_err(|trouble| troubled(&trouble))?;
        self.guard = Some(Guard::new(run, id, line, read, now));
        Ok(())
    }

    fn launches_a_program(&mut self, run: Run, who: Greets, now: Instant) -> Result<(), String> {
        let named = self.named.as_ref().filter(|_| who == Greets::Named);
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (talk, theirs) = Talk::new(&LOGS_IN, &self.lines, now)?;
        let started = guarded::starts(&LOGS_IN, programs, named, None, &theirs);
        let id = started.map_err(|trouble| troubled(&trouble))?;
        let shown = match named {
            Some(named) => format!("starting the login program `{}`", named.program),
            None => format!("starting `{OWN_LOGIN}`"),
        };
        let noted = match who {
            Greets::Named => "starting the login program",
            Greets::Own => "starting Bach's own login program",
        };
        self.say_named(shown, noted);
        self.starts = self.starts.saturating_add(1);
        self.program = Some(Program {
            run,
            id,
            number: self.starts,
            talk,
            client: None,
            has_the_screens: false,
            has_a_picture: false,
        });
        Ok(())
    }

    fn ends(&mut self, run: Run, server: &mut Server, now: Instant) {
        self.launching = self.launching.filter(|(waits, _)| *waits != run);
        self.launching_guard = self.launching_guard.filter(|waits| *waits != run);
        self.wish
            .take_if(|wish| wish.run == run && !wish.is_passed_on);
        let guard = self.guard.take_if(|guard| guard.run == run);
        let program = self.program.take_if(|program| program.run == run);
        if let (Some(guard), Some(program)) = (self.guard.as_mut(), &program) {
            guard.forgets(program.number);
        }
        if let Some(client) = program.as_ref().and_then(|program| program.client.as_ref()) {
            if server.lock_holder().as_ref() == Some(client) {
                server.takes_the_lock_away();
            }
            server.let_go(client);
            server.may_lock(MayLock::Only(None));
        }
        let ids = guard.map(|guard| guard.id);
        for id in ids.into_iter().chain(program.map(|program| program.id)) {
            if self.programs.is_some() {
                self.leaving.insert(id, now + ENDED_WITHIN);
                self.endings.adds(id);
            }
        }
        self.asks_to_end(now);
    }

    fn asks_to_end(&mut self, now: Instant) {
        if let Some(programs) = self.programs.as_mut()
            && self.endings.asks(programs, now)
        {
            self.say("the starter is busy: the end of a program is asked again shortly");
        }
    }

    fn on_the_screens(&self) -> Option<(Run, ClientId, bool)> {
        let program = self.program.as_ref()?;
        let client = program.client.clone()?;
        Some((program.run, client, program.has_the_screens))
    }

    fn guard_with(&self, id: u64) -> Option<Run> {
        let guard = self.guard.as_ref().filter(|guard| guard.id == id);
        guard.map(|guard| guard.run)
    }

    fn program_with(&self, id: u64) -> Option<Run> {
        let program = self.program.as_ref().filter(|program| program.id == id);
        program.map(|program| program.run)
    }

    fn program_numbered(&self, number: u64) -> Option<Run> {
        let program = self.program.as_ref();
        let program = program.filter(|program| program.number == number);
        program.map(|program| program.run)
    }

    fn time(&self, now: Instant) -> Time {
        let since = now.saturating_duration_since(self.started).as_millis();
        Time(u64::try_from(since).unwrap_or(u64::MAX))
    }

    fn say(&mut self, text: &str) {
        self.say_named(text.to_string(), text);
    }

    fn say_named(&mut self, shown: String, noted: &str) {
        if self.said.len() < SAID_MOST {
            self.said.push(shown);
        }
        if self.noted.len() < SAID_MOST {
            self.noted.push(noted.to_string());
        }
    }
}

fn asked(word: &str) -> Option<Power> {
    match word {
        SLEEP => Some(Power::Sleep),
        RESTART => Some(Power::Restart),
        OFF => Some(Power::Off),
        _ => None,
    }
}

fn read(text: &str) -> Option<Word> {
    if text == "started" {
        return Some(Word::Started);
    }
    let word = match text.split_once(' ')? {
        ("broken", broken) => {
            let (program, how) = broke(broken)?;
            Word::Broken(program, how)
        }
        ("last", user) => Word::Last(u32::try_from(number(user)?).ok()?),
        ("slept", program) => Word::Slept(number(program)?),
        ("unable", why) => Word::Unable(reason(why)?),
        ("failed", why) => Word::Failed(reason(why)?),
        _ => return None,
    };
    Some(word)
}
