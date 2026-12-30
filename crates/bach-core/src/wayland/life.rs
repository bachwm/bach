use std::collections::{BTreeMap, VecDeque};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use bach_config::{Command, X11Apps};
use bach_model::{Act, Askers, Ending, Keeper, Keeping, OnDemand, Run, Standby, Time, Why};
use smithay::reexports::wayland_server::backend::ClientId;

use self::endings::Endings;
use super::Server;
use super::wm::Life as News;
use super::x11::{Gate, Number, ONE_SIZE, Offer, Running, SOCKET_FLAG, X11, look};
use crate::control::{WmState, WmStatus, X11State, X11Status};
use crate::starter::{self, HandedAs, Heard, Helper, OWN_SATELLITE, Own, Starter, Trouble};

pub mod elsewhere;
mod endings;
mod greeting;
mod guard;
mod guarded;
mod lines;
mod listener;
mod lock;
pub(in crate::wayland) mod looks;
mod prepared;
pub(super) mod runner;
mod unasked;

pub use greeting::{Greeting, Power, Undone};
pub use lock::Given;
pub use looks::LOOKS;
pub use runner::Process;

pub const TERMINALS: [&str; 4] = ["foot", "kitty", "alacritty", "xterm"];
const MENU: &str = "bach-logout";
const NO_MENU: &str = "the menu of the power button cannot open";
const SAID_MOST: usize = 64;
const DRAIN_TURNS: usize = 16;

pub trait Programs {
    fn start(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        handed: Option<(HandedAs, BorrowedFd<'_>)>,
        bound: bool,
    ) -> Result<u64, Trouble>;
    fn start_without(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble>;
    fn start_own(
        &mut self,
        own: Own,
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble>;
    fn start_helper(&mut self, helper: Helper, line: BorrowedFd<'_>) -> Result<u64, Trouble>;
    fn end(&mut self, id: u64) -> Result<(), Trouble>;
    fn kill(&mut self, id: u64) -> Result<(), Trouble>;
    fn heard(&mut self) -> Result<Vec<Heard>, Trouble>;
}

impl Programs for Starter {
    fn start(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        handed: Option<(HandedAs, BorrowedFd<'_>)>,
        bound: bool,
    ) -> Result<u64, Trouble> {
        if bound {
            Starter::start_bound(self, program, args, env, handed)
        } else {
            Starter::start(self, program, args, env, handed)
        }
    }

    fn start_without(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble> {
        Starter::start_without(self, program, args, env, without, handed)
    }

    fn start_own(
        &mut self,
        own: Own,
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble> {
        Starter::start_own(self, own, env, without, handed)
    }

    fn start_helper(&mut self, helper: Helper, line: BorrowedFd<'_>) -> Result<u64, Trouble> {
        Starter::start_helper(self, helper, line)
    }

    fn end(&mut self, id: u64) -> Result<(), Trouble> {
        Starter::end(self, id)
    }

    fn kill(&mut self, id: u64) -> Result<(), Trouble> {
        Starter::kill(self, id)
    }

    fn heard(&mut self) -> Result<Vec<Heard>, Trouble> {
        Starter::heard(self)
    }
}

struct Program {
    id: u64,
    client: ClientId,
    pid: Option<u32>,
    command: Command,
    in_control: Option<Time>,
}

struct Taken {
    client: ClientId,
    in_control: bool,
}

struct Terminal {
    id: u64,
    next: Option<usize>,
}

pub struct Life<P> {
    keeper: Keeper,
    programs: Option<P>,
    command: Option<Command>,
    terminal: Option<Command>,
    display: String,
    control: Option<String>,
    started: Instant,
    runs: BTreeMap<Run, Program>,
    taken: Option<Taken>,
    take_failed: bool,
    endings: Endings,
    terminals: Vec<Terminal>,
    menu: Option<u64>,
    x11: Option<X11>,
    x11_kept: Option<(Number, Gate)>,
    x11_apps: Option<X11Apps>,
    listener: listener::Listener,
    lock: lock::Lock,
    looks: Option<looks::Looks>,
    monitors: Option<looks::Looks>,
    monitors_told: Option<String>,
    said: Vec<String>,
    noted: Vec<String>,
    failed: Option<String>,
}

impl<P: Programs> Life<P> {
    pub fn new(
        programs: Option<P>,
        command: Option<Command>,
        terminal: Option<Command>,
        display: String,
        now: Instant,
    ) -> Life<P> {
        Life {
            keeper: Keeper::new(command.is_some(), Time(0)),
            lock: lock::Lock::new(programs.is_some()),
            programs,
            command,
            terminal,
            display,
            control: None,
            started: now,
            runs: BTreeMap::new(),
            taken: None,
            take_failed: false,
            endings: Endings::default(),
            terminals: Vec::new(),
            menu: None,
            x11: None,
            x11_kept: None,
            x11_apps: None,
            listener: listener::Listener::default(),
            looks: None,
            monitors: None,
            monitors_told: None,
            said: Vec::new(),
            noted: Vec::new(),
            failed: None,
        }
    }

    #[cfg(test)]
    pub(super) fn keeping(&self) -> Keeping {
        self.keeper.keeping()
    }

    pub fn tells_control(&mut self, socket: Option<String>) {
        self.control = socket;
    }

    pub fn expects_a_manager(&self) -> bool {
        self.keeper.expects_one()
    }

    pub fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    pub fn noted(&mut self) -> Vec<String> {
        std::mem::take(&mut self.noted)
    }

    pub fn status(&self, now: Instant) -> WmStatus {
        let now = self.time(now);
        let state = match self.keeper.keeping() {
            Keeping::Unconfigured => WmState::Unconfigured,
            Keeping::Waiting { at } => WmState::Waiting {
                in_ms: at.0.saturating_sub(now.0),
            },
            Keeping::Starting { .. } => WmState::Starting,
            Keeping::InControl { run, since } => WmState::InControl {
                for_ms: now.0.saturating_sub(
                    self.runs
                        .get(&run)
                        .and_then(|program| program.in_control)
                        .unwrap_or(since)
                        .0,
                ),
            },
            Keeping::Stopped => WmState::Stopped,
            Keeping::GaveUp => WmState::GaveUp,
            Keeping::Dropped if self.take_failed => WmState::TakenFailed,
            Keeping::Dropped => WmState::Dropped,
            Keeping::Taken => WmState::Taken,
        };
        let running = self.keeper.alive().and_then(|run| self.runs.get(&run));
        let program = running
            .map(|program| &program.command)
            .or(self.command.as_ref());
        let next = match (running, &self.command) {
            (Some(program), Some(command)) if program.command != *command => Some(command.shown()),
            _ => None,
        };
        WmStatus {
            state,
            program: program.map(Command::shown),
            next,
            process: running.and_then(|program| program.pid),
            failures: self.keeper.failures(),
            starter: self.programs.is_some(),
        }
    }

    pub fn restart_asked(&mut self, server: &mut Server, now: Instant) -> String {
        let configured = self.command.is_some();
        let ended = self.keeper.alive().is_some() || self.taken.is_some();
        self.say("`bachctl wm restart` asked for the window manager anew".to_string());
        self.failed = None;
        let acts = self.keeper.restart(self.time(now));
        self.act(acts, server, now);
        let started = self
            .keeper
            .alive()
            .is_some_and(|run| self.runs.contains_key(&run));
        let failed = match (configured, started) {
            (true, false) => Some(
                self.failed
                    .take()
                    .unwrap_or_else(|| "see `bachctl status`".to_string()),
            ),
            _ => None,
        };
        crate::control::wm_restarted(configured, ended, failed.as_deref())
    }

    pub fn take_asked(&mut self, server: &mut Server, now: Instant) -> Result<OwnedFd, String> {
        let (ours, theirs) = UnixStream::pair()
            .map_err(|error| format!("cannot make the window manager's connection: {error}"))?;
        let client = server.welcome_manager_by_hand(ours).map_err(|why| {
            self.say(format!(
                "`bachctl wm take` is refused: the window manager's connection cannot be taken: {why}"
            ));
            why
        })?;
        let acts = self.keeper.take();
        self.say(
            "`bachctl wm take` hands the window manager's connection to a program run by hand"
                .to_string(),
        );
        self.act(acts, server, now);
        self.let_go_taken(server);
        self.taken = Some(Taken {
            client,
            in_control: false,
        });
        Ok(theirs.into())
    }

    pub fn told_by_hand(&self) -> Vec<(&'static str, String)> {
        let x11 = self.x11_name();
        told_who_is_run_by_hand(&self.display, x11.as_deref(), self.control.as_deref())
    }

    pub fn due(&self) -> Option<Instant> {
        let kept = self
            .keeper
            .due()
            .map(|at| self.started + Duration::from_millis(at.0));
        let rested = self
            .x11
            .as_ref()
            .and_then(|x11| x11.demand.due())
            .map(|at| self.started + Duration::from_millis(at.0));
        let locked = self
            .lock
            .due()
            .map(|at| self.started + Duration::from_millis(at.0));
        let listens = self
            .listener
            .due()
            .map(|at| self.started + Duration::from_millis(at.0));
        [
            kept,
            rested,
            locked,
            listens,
            self.lock.waits_until(),
            self.lock.looks_at(),
            self.lock.hears_by(),
            self.lock.looks_again_at(),
            self.endings.due(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn tick(&mut self, server: &mut Server, now: Instant) {
        self.end_again(now);
        let at = self.time(now);
        if let Some(x11) = self.x11.as_mut() {
            x11.demand.tick(at);
        }
        let starting = match self.keeper.keeping() {
            Keeping::Starting { run, .. } => Some(run),
            _ => None,
        };
        let acts = self.keeper.tick(self.time(now));
        if starting.is_some_and(|run| acts.contains(&Act::End(run))) {
            self.say("the window manager took no control within 10 s and is ended".to_string());
        }
        self.act(acts, server, now);
        self.tick_the_lock(server, now);
        self.starts_listening(now);
    }

    pub fn configure(
        &mut self,
        command: Option<Command>,
        terminal: Option<Command>,
        server: &mut Server,
        now: Instant,
    ) {
        let configured = command.is_some();
        self.command = command;
        self.terminal = terminal;
        let acts = self.keeper.configured(configured, self.time(now));
        self.act(acts, server, now);
    }

    pub fn follow(&mut self, server: &mut Server, now: Instant) {
        for news in server.manager_life() {
            match news {
                News::InControl(client) => {
                    if let Some(taken) = self
                        .taken
                        .as_mut()
                        .filter(|taken| taken.client == client && !taken.in_control)
                    {
                        taken.in_control = true;
                        self.say("the window manager taken by hand took control".to_string());
                    }
                    if let Some(run) = self.run_of(&client) {
                        let at = self.time(now);
                        self.keeper.took_control(run, at);
                        let took = matches!(
                            self.keeper.keeping(),
                            Keeping::InControl { run: now_in, .. } if now_in == run
                        );
                        if let Some(program) = self
                            .runs
                            .get_mut(&run)
                            .filter(|program| took && program.in_control.is_none())
                        {
                            program.in_control = Some(at);
                            self.say("the window manager took control".to_string());
                        }
                    }
                }
                News::Dropped(client, why) => {
                    if self
                        .taken
                        .as_ref()
                        .is_some_and(|taken| taken.client == client)
                    {
                        self.taken_went(server, Some(why), now);
                    }
                    if let Some(run) = self.run_of(&client) {
                        let ending = ending_of(why);
                        match why {
                            Why::Stopped => self.say("the window manager stopped".to_string()),
                            Why::Gone => {
                                self.say("the window manager's connection closed".to_string());
                            }
                            Why::Late => self.say(
                                "the window manager did not finish a round within 1 s and is let go"
                                    .to_string(),
                            ),
                            other => self.say(format!(
                                "the window manager broke a rule of the protocol ({other:?}) and is let go"
                            )),
                        }
                        let acts = self.keeper.ended(run, ending, self.time(now));
                        self.act(acts, server, now);
                    }
                }
                News::EmergencyKey => {
                    let acts = self.keeper.emergency();
                    self.take_failed = false;
                    if !acts.is_empty() {
                        self.say(
                            "the emergency key ended the window manager; Ctrl+Alt+Shift+R starts it again"
                                .to_string(),
                        );
                    }
                    self.act(acts, server, now);
                    self.open_terminal();
                }
                News::Counted(line) => self.note(line),
                News::RestartKey => {
                    if self.command.is_some() {
                        self.say("the window manager is started anew".to_string());
                    }
                    let acts = self.keeper.restart(self.time(now));
                    self.act(acts, server, now);
                }
            }
        }
        if self
            .taken
            .as_ref()
            .is_some_and(|taken| !server.connected(&taken.client))
        {
            self.taken_went(server, None, now);
        }
        self.follow_the_lock(server, now);
        self.follow_the_listener(server, now);
    }

    fn taken_went(&mut self, server: &mut Server, why: Option<Why>, now: Instant) {
        let Some(taken) = self.taken.take() else {
            return;
        };
        let ended = matches!(why, None | Some(Why::Stopped | Why::Gone));
        let in_control = taken.in_control && ended;
        match why {
            Some(Why::Late) => self.say(
                "the window manager taken by hand did not finish a round within 1 s and is let go"
                    .to_string(),
            ),
            Some(other) if !ended => self.say(format!(
                "the window manager taken by hand broke a rule of the protocol ({other:?}) and is let go"
            )),
            _ => self.say("the window manager taken by hand ended".to_string()),
        }
        if !in_control {
            self.say(
                "Bach stays in safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`"
                    .to_string(),
            );
        }
        let acts = self.keeper.taken_ended(in_control, self.time(now));
        self.take_failed = !in_control;
        self.act(acts, server, now);
    }

    fn let_go_taken(&mut self, server: &mut Server) {
        if let Some(taken) = self.taken.take() {
            server.let_go(&taken.client);
            self.say("the window manager taken by hand is let go".to_string());
        }
    }

    pub fn heard(&mut self, server: &mut Server, now: Instant) -> bool {
        let Some(programs) = self.programs.as_mut() else {
            return false;
        };
        let heard = match programs.heard() {
            Ok(heard) => heard,
            Err(_) => {
                self.programs = None;
                self.endings = Endings::default();
                self.gives_x11_up("the starter is gone");
                self.say(
                    "the starter is gone: no window manager, lock program or emergency terminal can be started"
                        .to_string(),
                );
                self.lock_loses_the_starter(server, now);
                let alive: Vec<Run> = self.keeper.alive().into_iter().collect();
                for run in alive {
                    let acts = self.keeper.ended(run, Ending::Crashed, self.time(now));
                    self.act(acts, server, now);
                }
                return false;
            }
        };
        self.end_again(now);
        for one in heard {
            match one {
                Heard::Started { id, pid } => {
                    if let Some(program) = self.runs.values_mut().find(|program| program.id == id) {
                        program.pid = Some(pid);
                        self.say(format!("the window manager runs as process {pid}"));
                    } else if self.x11_running(id).is_some() {
                        self.x11_started(pid, now);
                        self.say(format!("the X11 program runs as process {pid}"));
                    } else if self.listener.runs_as(id) {
                        self.listener_started(now);
                    } else {
                        self.lock_started(id, pid, server, now);
                    }
                }
                Heard::Failed { id, why } => {
                    if let Some(run) = self.run_by_id(id) {
                        self.say_named(
                            format!("the window manager could not start: {why}"),
                            "the window manager could not start".to_string(),
                        );
                        let acts = self.keeper.ended(run, Ending::Crashed, self.time(now));
                        self.act(acts, server, now);
                    } else if let Some(at) = self.terminals.iter().position(|one| one.id == id) {
                        let failed = self.terminals.remove(at);
                        self.terminal_failed(failed.next, &why);
                    } else if self.menu == Some(id) {
                        self.say_named(format!("{NO_MENU}: {why}"), NO_MENU.to_string());
                    } else if self.x11_running(id).is_some() {
                        self.x11_ended(&format!("could not start: {why}"), now);
                    } else if self.listener.runs_as(id) {
                        self.listener_ended(&format!("could not start: {why}"), server, now);
                    } else {
                        self.lock_not_started(id, &why, server, now);
                    }
                }
                Heard::Ended { id, how } => {
                    self.terminals.retain(|one| one.id != id);
                    if self.x11_running(id).is_some() {
                        self.x11_ended(&format!("ended: {}", ended(how)), now);
                        continue;
                    }
                    if self.listener.runs_as(id) {
                        self.listener_ended(&format!("ended: {}", ended(how)), server, now);
                        continue;
                    }
                    for _ in 0..DRAIN_TURNS {
                        if self.run_by_id(id).is_none() && !self.lock_runs(id) {
                            break;
                        }
                        if let Err(error) = server.dispatch() {
                            self.say(error);
                        }
                        self.follow(server, now);
                    }
                    if let Some(run) = self.run_by_id(id) {
                        self.say(format!("the window manager ended: {}", ended(how)));
                        let acts = self.keeper.ended(run, Ending::Crashed, self.time(now));
                        self.act(acts, server, now);
                    }
                    self.lock_ended(id, how, server, now);
                }
            }
        }
        true
    }

    pub fn stop(&mut self, server: &mut Server) -> Option<P> {
        self.let_go_taken(server);
        let runs: Vec<Run> = self.runs.keys().copied().collect();
        self.act(
            runs.into_iter().map(Act::End).collect(),
            server,
            self.started,
        );
        self.lock_stops(server);
        self.looks_end();
        self.stops_listening(server);
        if let Some(X11 {
            running: Some(running),
            ..
        }) = self.x11.take()
        {
            self.end_program(running.id, self.started);
        }
        self.x11_kept = None;
        self.programs.take()
    }

    pub fn offers_x11(
        &mut self,
        installed: Result<&'static str, String>,
        opens: impl FnOnce(&'static str) -> Result<Offer, String>,
    ) {
        let offered = installed.and_then(|program| match self.programs {
            Some(_) => opens(program),
            None => Err("the starter is not running".to_string()),
        });
        match offered {
            Ok(offer) => {
                self.say(format!(
                    "X11 apps can open on {}; the first one starts `{}`",
                    offer.address.name(),
                    offer.program
                ));
                self.x11 = Some(X11 {
                    offer,
                    demand: OnDemand::default(),
                    running: None,
                });
                self.says_who_knows_the_look();
            }
            Err(why) => self.say(format!("X11 apps cannot open: {why}")),
        }
    }

    pub fn shows_x11_apps(&mut self, wanted: Option<X11Apps>) {
        let was = std::mem::replace(&mut self.x11_apps, wanted);
        if was == wanted {
            return;
        }
        self.says_who_knows_the_look();
        let (was, wanted) = (look(was), look(wanted));
        let has = self
            .x11
            .as_ref()
            .filter(|x11| x11.offer.program == OWN_SATELLITE)
            .and_then(|x11| x11.running.as_ref())
            .map(|running| running.look);
        match has {
            Some(_) if was == wanted => {}
            Some(has) if has == wanted => {
                self.say("X11 apps keep the look they have".to_string());
            }
            Some(_) => self.say(format!(
                "X11 apps change their look when `{OWN_SATELLITE}` starts again"
            )),
            None => {}
        }
    }

    fn says_who_knows_the_look(&mut self) {
        let program = self.x11.as_ref().map(|x11| x11.offer.program);
        if let Some(program) = program.filter(|program| *program != OWN_SATELLITE)
            && self.x11_apps.is_some()
        {
            self.say(format!(
                "the setting `x11-apps` does nothing with `{program}`: only Bach's own build, `{OWN_SATELLITE}`, knows it"
            ));
        }
    }

    pub fn gives_x11_up(&mut self, why: &str) {
        if let Some(x11) = self.x11.take() {
            self.x11_kept = Some((x11.offer.address.number, x11.offer.gate));
            self.say(format!("no more X11 apps can open: {why}"));
        }
    }

    pub fn x11_waits(&self) -> Option<BorrowedFd<'_>> {
        let x11 = self.x11.as_ref()?;
        let waits = self.programs.is_some() && x11.demand.standby() == Standby::Waiting;
        waits.then(|| x11.offer.address.as_fd())
    }

    pub fn x11_asked(&mut self, now: Instant) {
        let at = self.time(now);
        let (Some(x11), Some(programs)) = (self.x11.as_mut(), self.programs.as_mut()) else {
            return;
        };
        let Some(run) = x11.demand.asked(at) else {
            return;
        };
        let Offer {
            program,
            address,
            gate,
        } = &x11.offer;
        let look = look(self.x11_apps);
        let one_size = match look {
            X11Apps::Sharp => "0",
            X11Apps::RightSize => "1",
        };
        let mut told = told(&gate.name, None, None);
        told.push((ONE_SIZE, one_size));
        let started = programs.start(
            program,
            &[&address.name()],
            &told,
            Some((HandedAs::Argument(SOCKET_FLAG.to_string()), address.as_fd())),
            true,
        );
        let refused = started.as_ref().err().map(troubled);
        let starting = format!("an X11 app opens: starting `{program}`");
        x11.running = Some(Running {
            run,
            id: started.unwrap_or_default(),
            pid: None,
            look,
        });
        match refused {
            None => self.say(starting),
            Some(why) => self.x11_ended(&format!("cannot start: {why}"), now),
        }
    }

    fn x11_started(&mut self, pid: u32, now: Instant) {
        let at = self.time(now);
        if let Some(x11) = self.x11.as_mut()
            && let Some(running) = x11.running.as_mut()
        {
            running.pid = Some(pid);
            x11.demand.started(running.run, at);
        }
    }

    fn x11_ended(&mut self, how: &str, now: Instant) {
        let at = self.time(now);
        let Some(x11) = self.x11.as_mut() else {
            return;
        };
        let Some(running) = x11.running.take() else {
            return;
        };
        let askers = x11.demand.ended(running.run, at);
        let refused = match askers {
            Some(Askers::Refused) => x11.offer.address.refuses_who_waits(),
            _ => Ok(()),
        };
        let again = match x11.demand.standby() {
            Standby::Resting { until } => format!(
                "in {} s at the earliest",
                until.0.saturating_sub(at.0).div_ceil(1_000)
            ),
            _ => "with the next X11 app".to_string(),
        };
        self.say(format!("the X11 program {how}; it starts again {again}"));
        if let Err(why) = refused {
            self.gives_x11_up(&why);
        }
    }

    fn x11_running(&mut self, id: u64) -> Option<&mut Running> {
        let running = self.x11.as_mut()?.running.as_mut();
        running.filter(|running| running.id == id)
    }

    fn x11_name(&self) -> Option<String> {
        self.x11.as_ref().map(|x11| x11.offer.address.name())
    }

    pub fn x11_status(&self, now: Instant) -> Option<X11Status> {
        let x11 = self.x11.as_ref()?;
        let state = match x11.demand.standby() {
            Standby::Waiting => X11State::Waiting,
            Standby::Running { .. } => X11State::Running {
                process: x11.running.as_ref().and_then(|running| running.pid),
            },
            Standby::Resting { until } => X11State::Resting {
                in_ms: until.0.saturating_sub(self.time(now).0),
            },
        };
        Some(X11Status {
            display: x11.offer.address.name(),
            program: x11.offer.program.to_string(),
            state,
            failures: x11.demand.failures(),
        })
    }

    fn act(&mut self, acts: Vec<Act>, server: &mut Server, now: Instant) {
        if self.keeper.keeping() != Keeping::Dropped {
            self.take_failed = false;
        }
        if self.keeper.keeping() != Keeping::Taken {
            self.let_go_taken(server);
        }
        if acts.is_empty() {
            return;
        }
        let mut queue: VecDeque<Act> = acts.into();
        while let Some(act) = queue.pop_front() {
            match act {
                Act::End(run) => {
                    let Some(program) = self.runs.remove(&run) else {
                        continue;
                    };
                    server.let_go(&program.client);
                    for line in server.manager_counted() {
                        self.note(line);
                    }
                    self.end_program(program.id, now);
                }
                Act::Start(run) => match self.launch(server) {
                    Ok(program) => {
                        self.runs.insert(run, program);
                    }
                    Err(why) => {
                        self.failed = Some(why.clone());
                        self.say_named(
                            format!("cannot start the window manager: {why}"),
                            "cannot start the window manager".to_string(),
                        );
                        queue.extend(self.keeper.ended(run, Ending::Crashed, self.time(now)));
                    }
                },
            }
        }
        match self.keeper.keeping() {
            Keeping::Waiting { at } if at > self.time(now) => self.say(format!(
                "the window manager is started again in {} s",
                at.0.saturating_sub(self.time(now).0).div_ceil(1_000)
            )),
            Keeping::GaveUp => self.say(format!(
                "the window manager failed {} times in a row: Bach stays in safe mode until Ctrl+Alt+Shift+R",
                self.keeper.failures()
            )),
            _ => {}
        }
    }

    fn launch(&mut self, server: &mut Server) -> Result<Program, String> {
        let command = self
            .command
            .clone()
            .ok_or("the settings name no window manager")?;
        self.end_again(Instant::now());
        if self.endings.wait() {
            return Err(
                "the starter is still busy ending the window manager before it".to_string(),
            );
        }
        let x11 = self.x11_name();
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (ours, theirs) = UnixStream::pair()
            .map_err(|error| format!("cannot make the window manager's connection: {error}"))?;
        let client = server.welcome_manager(ours)?;
        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
        match programs.start(
            &command.program,
            &args,
            &told(&self.display, x11.as_deref(), self.control.as_deref()),
            Some((
                HandedAs::Variable("WAYLAND_SOCKET".to_string()),
                theirs.as_fd(),
            )),
            true,
        ) {
            Ok(id) => {
                self.say_named(
                    format!("starting the window manager `{}`", command.program),
                    "starting the window manager".to_string(),
                );
                Ok(Program {
                    id,
                    client,
                    pid: None,
                    command,
                    in_control: None,
                })
            }
            Err(trouble) => {
                server.let_go(&client);
                Err(troubled(&trouble))
            }
        }
    }

    fn open_terminal(&mut self) {
        match self.terminal.clone() {
            Some(command) => self.start_terminal(&command, None),
            None => self.try_terminal(0),
        }
    }

    fn try_terminal(&mut self, at: usize) {
        let Some(name) = TERMINALS.get(at) else {
            return;
        };
        let command = Command {
            program: (*name).to_string(),
            args: Vec::new(),
        };
        self.start_terminal(&command, Some(at + 1));
    }

    fn start_terminal(&mut self, command: &Command, next: Option<usize>) {
        match self.opens(command) {
            Ok(id) => {
                if self.terminals.len() >= starter::CHILDREN_MOST {
                    self.terminals.remove(0);
                }
                self.terminals.push(Terminal { id, next });
                self.say_named(
                    format!("opening the emergency terminal `{}`", command.program),
                    "opening the emergency terminal".to_string(),
                );
            }
            Err(why) => self.say(format!("the emergency terminal cannot start: {why}")),
        }
    }

    fn opens(&mut self, command: &Command) -> Result<u64, String> {
        let x11 = self.x11_name();
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
        let told = told(&self.display, x11.as_deref(), self.control.as_deref());
        programs
            .start(&command.program, &args, &told, None, false)
            .map_err(|trouble| troubled(&trouble))
    }

    pub fn opens_the_menu(&mut self) {
        let menu = Command {
            program: MENU.to_string(),
            args: Vec::new(),
        };
        match self.opens(&menu) {
            Ok(id) => self.menu = Some(id),
            Err(why) => self.say(format!("{NO_MENU}: {why}")),
        }
    }

    fn terminal_failed(&mut self, next: Option<usize>, why: &str) {
        match next {
            None => self.say_named(
                format!("the emergency terminal could not start: {why}"),
                "the emergency terminal could not start".to_string(),
            ),
            Some(at) if at < TERMINALS.len() => self.try_terminal(at),
            Some(_) => self.say_named(
                format!(
                    "no emergency terminal: foot, kitty, alacritty and xterm could not start (the last: {why}); write an `emergency-terminal` line"
                ),
                "no emergency terminal: none of the known terminals could start".to_string(),
            ),
        }
    }

    fn end_program(&mut self, id: u64, now: Instant) {
        if self.programs.is_none() {
            return;
        }
        self.endings.adds(id);
        self.end_again(now);
    }

    fn end_again(&mut self, now: Instant) {
        let Some(programs) = self.programs.as_mut() else {
            return;
        };
        if self.endings.asks(programs, now) {
            self.say(
                "the starter is busy: the end of the window manager is asked again shortly"
                    .to_string(),
            );
        }
    }

    fn run_of(&self, client: &ClientId) -> Option<Run> {
        self.runs
            .iter()
            .find(|(_, program)| program.client == *client)
            .map(|(run, _)| *run)
    }

    fn run_by_id(&self, id: u64) -> Option<Run> {
        self.runs
            .iter()
            .find(|(_, program)| program.id == id)
            .map(|(run, _)| *run)
    }

    fn time(&self, now: Instant) -> Time {
        Time(
            u64::try_from(now.saturating_duration_since(self.started).as_millis())
                .unwrap_or(u64::MAX),
        )
    }

    fn say(&mut self, text: String) {
        self.say_named(text.clone(), text);
    }

    fn note(&mut self, line: String) {
        if self.noted.len() < SAID_MOST {
            self.noted.push(line);
        }
    }

    fn say_named(&mut self, shown: String, noted: String) {
        if self.said.len() < SAID_MOST {
            self.said.push(shown);
        }
        if self.noted.len() < SAID_MOST {
            self.noted.push(noted);
        }
    }
}

fn told<'a>(
    display: &'a str,
    x11: Option<&'a str>,
    control: Option<&'a str>,
) -> Vec<(&'static str, &'a str)> {
    let x11 = x11.map(|name| ("DISPLAY", name));
    let control = control.map(|path| (starter::CONTROL_SOCKET, path));
    std::iter::once(("WAYLAND_DISPLAY", display))
        .chain(x11)
        .chain(control)
        .collect()
}

fn told_who_is_run_by_hand(
    display: &str,
    x11: Option<&str>,
    control: Option<&str>,
) -> Vec<(&'static str, String)> {
    told(display, x11, control)
        .into_iter()
        .chain(starter::TOLD)
        .map(|(name, value)| (name, value.to_string()))
        .collect()
}

fn ending_of(why: Why) -> Ending {
    match why {
        Why::Stopped => Ending::Stopped,
        Why::Gone => Ending::Crashed,
        _ => Ending::Broke,
    }
}

fn ended(how: starter::Ending) -> String {
    match how {
        starter::Ending::Code(code) => format!("it exited with code {code}"),
        starter::Ending::Signal(signal) => format!("it was ended by signal {signal}"),
    }
}

fn troubled(trouble: &Trouble) -> String {
    match trouble {
        Trouble::Refused(why) => format!("the starter refused it ({why})"),
        Trouble::Busy => "the starter is busy".to_string(),
        Trouble::Gone => "the starter is gone".to_string(),
    }
}
