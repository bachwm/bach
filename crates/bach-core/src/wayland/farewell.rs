use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use smithay::reexports::wayland_server::backend::protocol::ProtocolError;

use super::SAID;

pub const LET_GO: &str = "Bach let this app go: ";
const MOST_LETTERS: usize = 200;
const CUT_AT: usize = 15;
const REPLACED: &str = " (deleted)";

#[derive(Debug, PartialEq, Eq)]
pub struct Farewell {
    pub recorded: String,
    pub shown: String,
}

#[derive(Clone, Debug)]
pub(super) enum Who {
    App { process: i32, name: Option<String> },
    WindowManager,
    LockProgram,
    LoginProgram,
}

struct Gone {
    who: Option<Who>,
    error: ProtocolError,
}

impl Who {
    pub(super) fn app(process: i32) -> Who {
        let name = program(process);
        Who::App { process, name }
    }
}

pub fn program(process: i32) -> Option<String> {
    let name = std::fs::read(format!("/proc/{process}/comm")).ok()?;
    let name = String::from_utf8_lossy(&name).trim_end().to_string();
    if name.len() < CUT_AT {
        return Some(name);
    }
    let file = std::fs::read_link(format!("/proc/{process}/exe")).ok();
    let file = file.and_then(|file| Some(file.file_name()?.to_string_lossy().into_owned()));
    Some(whole(name, file))
}

fn whole(name: String, file: Option<String>) -> String {
    let file = file.map(|file| file.trim_end_matches(REPLACED).to_string());
    file.filter(|file| file.starts_with(&name)).unwrap_or(name)
}

#[derive(Clone, Default)]
pub(super) struct Farewells(Arc<Mutex<Vec<Gone>>>);

pub(super) struct Leaves {
    who: OnceLock<Who>,
    left: AtomicBool,
    farewells: Farewells,
}

impl Leaves {
    pub(super) fn is(&self, who: Who) {
        let _ = self.who.set(who);
    }

    pub(super) fn program(&self) -> Option<(i32, Option<&str>)> {
        match self.who.get()? {
            Who::App { process, name } => Some((*process, name.as_deref())),
            Who::WindowManager | Who::LockProgram | Who::LoginProgram => None,
        }
    }

    pub(super) fn already_said(&self) {
        self.left.store(true, Ordering::Relaxed);
    }

    pub(super) fn with(&self, error: ProtocolError) {
        if self.left.swap(true, Ordering::Relaxed) {
            return;
        }
        let mut gone = self
            .farewells
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if gone.len() < SAID {
            gone.push(Gone {
                who: self.who.get().cloned(),
                error,
            });
        }
    }
}

impl Farewells {
    pub(super) fn of_one(&self) -> Leaves {
        Leaves {
            who: OnceLock::new(),
            left: AtomicBool::new(false),
            farewells: self.clone(),
        }
    }

    pub(super) fn take(&self) -> Vec<Farewell> {
        let gone = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        gone.into_iter().map(farewell).collect()
    }
}

fn farewell(gone: Gone) -> Farewell {
    let (who, name) = match gone.who {
        Some(Who::App { process, name }) => (format!("a Wayland client (process {process})"), name),
        Some(Who::WindowManager) => ("the window manager".to_string(), None),
        Some(Who::LockProgram) => ("the lock program".to_string(), None),
        Some(Who::LoginProgram) => ("the login program".to_string(), None),
        None => ("a Wayland client (process unknown)".to_string(), None),
    };
    let left = format!("{who} was disconnected");
    let program = name.map_or_else(String::new, |name| {
        format!("; the process is {}", plain(&name))
    });
    let ProtocolError {
        code,
        object_interface,
        message,
        ..
    } = gone.error;
    if let Some(over) = message.strip_prefix(LET_GO) {
        let recorded = format!("{left}: {over}");
        let shown = format!("{recorded}{program}");
        return Farewell { recorded, shown };
    }
    let recorded = format!("{left}: it broke a rule of {object_interface} (error {code})");
    let shown = format!("{recorded}: {}{program}", plain(&message));
    Farewell { recorded, shown }
}

fn plain(text: &str) -> String {
    text.chars()
        .take(MOST_LETTERS)
        .flat_map(char::escape_debug)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(message: &str) -> ProtocolError {
        ProtocolError {
            code: 3,
            object_id: 7,
            object_interface: "xdg_surface".to_string(),
            message: message.to_string(),
        }
    }

    #[test]
    fn an_app_is_said_goodbye_once_and_no_more_than_sixteen_wait() {
        let farewells = Farewells::default();
        let first = farewells.of_one();
        first.with(error("one"));
        first.with(error("two"));
        let gone = farewells.take();
        let recorded = "a Wayland client (process unknown) was disconnected: it broke a rule of xdg_surface (error 3)";
        let shown = format!("{recorded}: one");
        let recorded = recorded.to_string();
        assert_eq!(gone, [Farewell { recorded, shown }]);
        for _ in 0..=SAID {
            farewells.of_one().with(error("many"));
        }
        assert_eq!(farewells.take().len(), SAID);
        assert_eq!(farewells.take(), []);
    }

    #[test]
    fn what_an_app_may_have_written_stays_on_one_short_line_and_out_of_the_record() {
        let farewells = Farewells::default();
        farewells
            .of_one()
            .with(error(&format!("a\nb\u{1b}[31m{}", "x".repeat(5000))));
        let gone = farewells.take();
        assert!(gone[0].recorded.ends_with("(error 3)"));
        assert!(gone[0].shown.contains(": a\\nb\\u{1b}[31mxxx"));
        assert!(gone[0].shown.len() < 400);
    }

    #[test]
    fn a_limit_is_recorded_in_full_and_the_program_only_shown() {
        let farewells = Farewells::default();
        let app = farewells.of_one();
        app.is(Who::app(std::process::id().cast_signed()));
        app.with(error(&format!("{LET_GO}it holds too much")));
        let gone = farewells.take();
        let recorded = format!(
            "a Wayland client (process {}) was disconnected: it holds too much",
            std::process::id()
        );
        assert_eq!(gone[0].recorded, recorded);
        let file = std::env::current_exe().unwrap();
        let name = file.file_name().unwrap().to_str().unwrap();
        assert_eq!(gone[0].shown, format!("{recorded}; the process is {name}"));
    }

    #[test]
    fn a_name_that_the_kernel_cut_is_made_whole_from_the_programs_file() {
        for (name, file, called) in [
            ("xdg-desktop-por", None, "xdg-desktop-por"),
            (
                "xdg-desktop-por",
                Some("xdg-desktop-portal-wlr"),
                "xdg-desktop-portal-wlr",
            ),
            (
                "xdg-desktop-por",
                Some("xdg-desktop-portal-wlr (deleted)"),
                "xdg-desktop-portal-wlr",
            ),
            ("a-script-with-a", Some("python3.12"), "a-script-with-a"),
        ] {
            let file = file.map(str::to_string);
            assert_eq!(whole(name.to_string(), file), called);
        }
    }

    #[test]
    fn a_program_that_has_ended_is_still_named() {
        let farewells = Farewells::default();
        let app = farewells.of_one();
        app.is(Who::App {
            process: i32::MAX,
            name: Some("ended".to_string()),
        });
        app.with(error("a fault"));
        let gone = farewells.take();
        assert!(gone[0].shown.ends_with(": a fault; the process is ended"));
        assert!(!gone[0].recorded.contains("ended"));
    }

    #[test]
    fn a_window_manager_is_called_that_and_not_named_twice() {
        let farewells = Farewells::default();
        let manager = farewells.of_one();
        manager.is(Who::WindowManager);
        manager.with(error("a fault"));
        let recorded =
            "the window manager was disconnected: it broke a rule of xdg_surface (error 3)";
        let shown = format!("{recorded}: a fault");
        let recorded = recorded.to_string();
        assert_eq!(farewells.take(), [Farewell { recorded, shown }]);
        let another = farewells.of_one();
        another.already_said();
        another.with(error("a fault"));
        assert_eq!(farewells.take(), []);
    }
}
