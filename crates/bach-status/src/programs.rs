use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::line::{About, Line, Said};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum X11State {
    Waiting,
    Running { process: Option<u32> },
    Resting { in_ms: u64 },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct X11Status {
    pub display: String,
    pub program: String,
    pub state: X11State,
    pub failures: usize,
}

impl X11Status {
    pub(crate) fn line(&self) -> Line {
        let program = &self.program;
        let state = match self.state {
            X11State::Waiting => Said::well(format!("{program} starts with the first one")),
            X11State::Running { process: None } => Said::well(format!("{program} is starting")),
            X11State::Running {
                process: Some(process),
            } => Said::well(format!("{program} runs as process {process}")),
            X11State::Resting { in_ms } => Said::degraded(
                "",
                format!("{program} can start again in {} s", in_ms.div_ceil(1_000)),
            ),
        };
        let early = match self.failures {
            0 => String::new(),
            1 => "; it ended too soon once".to_string(),
            failures => format!("; it ended too soon {failures} times in a row"),
        };
        let state = state.after(&format!("on {}; ", self.display));
        state.with(&early).line(About::X11, "X11 apps: ")
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WmState {
    Unconfigured,
    Waiting { in_ms: u64 },
    Starting,
    InControl { for_ms: u64 },
    Stopped,
    GaveUp,
    Dropped,
    Taken,
    TakenFailed,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct WmStatus {
    pub state: WmState,
    pub program: Option<String>,
    pub next: Option<String>,
    pub process: Option<u32>,
    pub failures: usize,
    pub starter: bool,
}

const NO_STARTER: &str = "no starter, so none can be started";
const TRY_AGAIN: &str = "safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`";

impl WmStatus {
    pub(crate) fn line(&self) -> Line {
        let seconds = |ms: u64| ms.div_ceil(1_000);
        let failed = format!("{} failures in a row", self.failures);
        let (state, in_safe_mode) = match self.state {
            WmState::Unconfigured => ("none named in the settings; safe mode".to_string(), false),
            WmState::Waiting { in_ms } => {
                let again = format!("started again in {} s after {failed}", seconds(in_ms));
                (again, false)
            }
            WmState::Starting => ("starting, not in control yet".to_string(), false),
            WmState::InControl { for_ms } => {
                (format!("in control for {} s", for_ms / 1_000), false)
            }
            WmState::Stopped => ("stopped by itself".to_string(), true),
            WmState::GaveUp => (format!("given up after {failed}"), true),
            WmState::Dropped => ("ended by the emergency key".to_string(), true),
            WmState::Taken => ("taken over by hand".to_string(), false),
            WmState::TakenFailed => (
                "the one taken over by hand ended before it took control or broke a rule"
                    .to_string(),
                true,
            ),
        };
        let state = match in_safe_mode {
            true => format!("{state}; {TRY_AGAIN}"),
            false => state,
        };
        let said = match (self.state, self.starter) {
            (WmState::GaveUp, true) => Said::degraded("", state),
            (WmState::GaveUp, false) => Said::degraded("", format!("{state}; {NO_STARTER}")),
            (_, true) => Said::well(state),
            (_, false) => Said::degraded(format!("{state}; "), NO_STARTER),
        };
        said.line(About::WindowManager { in_safe_mode }, "window manager: ")
    }

    pub fn shown(&self) -> String {
        let mut text = self.line().shown();
        text.push('\n');
        if let Some(program) = &self.program {
            let _ = writeln!(text, "program: {program}");
        }
        if let Some(next) = &self.next {
            let _ = writeln!(text, "next start: {next}");
        }
        if let Some(process) = self.process {
            let _ = writeln!(text, "process: {process}");
        }
        let _ = write!(text, "failures in a row: {}", self.failures);
        text
    }
}
