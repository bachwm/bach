mod folder;
pub(crate) mod locks;
pub(crate) mod logs_in;
mod plan;
pub(crate) mod play;
mod screens;

use std::path::Path;
use std::time::{Duration, Instant};

use bach_config::login::{Login, OWN_LOGIN};
use bach_config::{Command, Keyboard, LOCK_KEY, Lock, LockContract};
use calloop::signals::Signals;
use calloop::{EventLoop, LoopHandle, LoopSignal};
use smithay::utils::Transform;

pub use self::folder::Folder;
use self::locks::Locks;
use self::logs_in::LogsIn;
use self::plan::Asked;
use self::play::{Piece, Play};
pub use super::window::stop_signals;
use crate::backend::window::{self, Window, Windowed};
use crate::control::OWN_LOCK;
use crate::says;
use crate::starter::Starter;
use crate::watchdog::Pulse;
use crate::wayland::{self, Server};

const ENDS_WITHIN: Duration = Duration::from_secs(5);

struct State {
    handle: LoopHandle<'static, State>,
    signal: LoopSignal,
    window: Window,
    play: Play<Starter>,
    pulse: Pulse,
    failure: Option<String>,
}

impl wayland::Host for State {
    fn handle(&self) -> &LoopHandle<'static, State> {
        &self.handle
    }

    fn pulse(&self) -> Pulse {
        self.pulse.clone()
    }

    fn server(&mut self) -> Option<&mut Server> {
        Some(&mut self.play.server)
    }

    fn remark(&mut self, text: &str) {
        says::line(text);
    }

    fn note(&mut self, text: &str) {
        says::line(text);
    }
}

impl Windowed for State {
    fn window(&self) -> &Window {
        &self.window
    }

    fn stops(&self) {
        self.signal.stop();
    }

    fn resized(&mut self) {
        let size = self.window.window_size();
        let factor = self.window.scale_factor();
        self.play.fits((size.w, size.h), factor);
    }

    fn draws(&mut self) {
        let shown = self.shows();
        self.goes_on(shown);
    }

    fn key(&mut self, code: u32, pressed: bool) {
        match plan::asked(code) {
            Some(Asked::Plug(screen)) if pressed => self.plugs(screen),
            Some(Asked::Crash) if pressed => self.play.crashes(Instant::now()),
            Some(_) => {}
            None => self.play.key(code, pressed),
        }
    }

    fn points(&mut self, x: f64, y: f64) {
        self.play.screens.points((x, y), &mut self.play.server);
    }

    fn is_pointed_at(&self) -> bool {
        self.play.screens.is_pointed_at()
    }
}

pub fn locks(
    starter: Starter,
    program: Option<Command>,
    contract: LockContract,
    keyboard: Option<&Keyboard>,
    stop: Signals,
) -> Result<u64, String> {
    let shown = program.as_ref().map_or(OWN_LOCK, |named| &named.program);
    let told = told(shown, contract);
    let lock = Lock {
        program,
        contract,
        fallback: false,
        key: LOCK_KEY,
        after_minutes: Some(0),
        held_off_by: None,
        restarts: None,
        console_keys: None,
        show_on_login: false,
    };
    let piece = Box::new(Locks::new(starter, lock, Instant::now()));
    let title = "Bach: a stage for the lock screen";
    run(title, &told, piece, keyboard, stop)
}

pub fn logs_in(starter: Starter, login: Login, guard: &Path, stop: Signals) -> Result<u64, String> {
    let keyboard = login.settings.keyboard.clone();
    let program = login.program.as_ref();
    let told = told_of_a_login(program.map_or(OWN_LOGIN, |named| &named.program));
    let guard = guard.to_path_buf();
    let piece = Box::new(LogsIn::new(starter, login, guard));
    let title = "Bach: a stage for the login screen";
    run(title, &told, piece, keyboard.as_ref(), stop)
}

fn run(
    title: &str,
    told: &[String],
    piece: Box<dyn Piece<Starter>>,
    keyboard: Option<&Keyboard>,
    stop: Signals,
) -> Result<u64, String> {
    let mut event_loop: EventLoop<State> =
        EventLoop::try_new().map_err(|e| format!("cannot create the event loop: {e}"))?;
    let handle = event_loop.handle();
    window::stops_on(&handle, stop)?;
    let (window, events) = window::opens(title)?;
    let mut server = Server::new()?;
    server.offers_lock();
    server.keyboard(keyboard);
    wayland::watch(&handle, &mut server)?;
    let mut state = State {
        handle: handle.clone(),
        signal: event_loop.get_signal(),
        window,
        play: Play::new(server, piece),
        pulse: Pulse::default(),
        failure: None,
    };
    state.window.window().set_cursor_visible(false);
    for line in told {
        says::line(line);
    }
    state.plugs(0);
    state.play.begins(Instant::now());
    window::follows(&handle, events)?;
    let ran = event_loop
        .run(None, &mut state, State::turns)
        .map_err(|e| format!("the event loop failed: {e}"));
    let starter = state.play.ends();
    let ended = starter.map_or(Ok(()), |starter| starter.stop_within(ENDS_WITHIN));
    match all_that_failed([state.failure, ran.err(), ended.err()]) {
        Some(error) => Err(error),
        None => Ok(state.play.screens.frames()),
    }
}

fn all_that_failed(in_order: [Option<String>; 3]) -> Option<String> {
    let failed = in_order.into_iter().flatten();
    failed.reduce(|first, then| format!("{first}; and {then}"))
}

fn told(program: &str, contract: LockContract) -> [String; 4] {
    [
        format!(
            "this window is a stage: Bach in a window, locked by {program}. Your own session stays as it is"
        ),
        match contract {
            LockContract::Guarded => "the password here is `bach`. `slow` is right too but takes 5 seconds, `talk` says something first, `broken` cannot be checked, and anything else is wrong".to_string(),
            LockContract::Plain => format!(
                "{program} checks the password by itself, so it may ask for your real one"
            ),
        },
        "F1, F2 and F3 plug a screen in or out, on many laptops together with Fn. F4 crashes the lock program or brings it back. Once the stage is open, any other key locks it again".to_string(),
        "close the window or press Ctrl+C here to end the stage".to_string(),
    ]
}

fn told_of_a_login(program: &str) -> [String; 4] {
    [
        format!(
            "this window is a stage: Bach in a window, with the login screen {program}. Nobody is logged in or out, and nothing on this computer changes"
        ),
        "every name may log in here, and the password is `bach`. `slow`, `talk`, `code` and `new` are right too: they take long, say something first, ask for a code, and ask for a new password. `broken` cannot be checked, and anything else is wrong. Do not type your real password".to_string(),
        "F1, F2 and F3 plug a screen in or out, on many laptops together with Fn. F4 crashes the login program".to_string(),
        "close the window or press Ctrl+C here to end the stage".to_string(),
    ]
}

impl State {
    fn goes_on(&mut self, so_far: Result<(), String>) {
        if let Err(error) = so_far {
            self.failure.get_or_insert(error);
            self.signal.stop();
        }
    }

    fn plugs(&mut self, screen: usize) {
        self.play.screens.plugs(screen);
        self.resized();
        if self.play.screens.are_all_out() {
            says::line("no screen is plugged in; F1, F2 and F3 plug one in");
        }
    }

    fn turns(&mut self) {
        let turned = self.play.turns(Instant::now());
        self.goes_on(turned);
    }

    fn shows(&mut self) -> Result<(), String> {
        let Play {
            server, screens, ..
        } = &mut self.play;
        let lock = screens.draw(self.window.renderer(), server)?;
        let onto = (self.window.window_size(), Transform::Flipped180);
        {
            let (renderer, mut target) = self
                .window
                .bind()
                .map_err(|e| format!("cannot bind the window: {e}"))?;
            screens.lay(renderer, &mut target, onto)?;
        }
        self.window
            .submit(None)
            .map_err(|e| format!("cannot show the frame: {e}"))?;
        screens.were_shown(server, lock, Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_fails_at_the_end_does_not_hide_what_failed_before_it() {
        let busy = || Some("the starter is busy".to_string());
        let stands = || Some("process 77 did not end".to_string());
        let both = "the starter is busy; and process 77 did not end";
        assert_eq!(
            all_that_failed([busy(), None, stands()]).as_deref(),
            Some(both)
        );
        assert_eq!(all_that_failed([None, None, stands()]), stands());
        assert_eq!(all_that_failed([None, busy(), None]), busy());
        assert_eq!(all_that_failed([None, None, None]), None);
    }

    #[test]
    fn the_stage_says_which_password_is_right_or_that_the_real_one_may_be_asked_for() {
        let guarded = told("/a/lock", LockContract::Guarded).join("\n");
        let plain = told("/a/lock", LockContract::Plain).join("\n");
        for told in [&guarded, &plain] {
            assert!(told.contains("locked by /a/lock. Your own session stays as it is"));
            assert!(told.contains("F4 crashes") && told.contains("Ctrl+C"));
        }
        assert!(guarded.contains("the password here is `bach`") && !guarded.contains("real one"));
        assert!(plain.contains("may ask for your real one") && !plain.contains("`bach`"));
        let login = told_of_a_login("/a/login").join("\n");
        assert!(login.contains("the login screen /a/login. Nobody is logged in or out"));
        assert!(login.contains("the password is `bach`") && login.contains("F4 crashes"));
    }
}
