use bach_config::Lock;

use super::Finding;
use super::machine::Machine;
use super::sysrq::{self, WayAround};

const PASSED_BY: &str = "`console-keys no` can be passed by on this computer";
const OVER_THE_NETWORK: &str = "with `console-keys no` no key leads from the locked screen to a text console, so only a login over the network, for example with `ssh`, can rescue a lock that does not work";
const HAVE_THE_NETWORK_READY: &str = "with `console-keys no` a login over the network, for example with `ssh`, may be the only way to rescue a lock that does not work, so have one ready";

const WHAT_BACH_DOES: &str = "whether Ctrl+Alt+F1 to F12 lead from the locked screen to the text consoles: the settings for the lock that Bach goes by are not known";

pub enum ConsoleKeys {
    Work,
    WorkAfter(WayAround),
    DoNothing,
    NotKnownOfBach,
    NotKnownOfTheKernel(String),
}

pub enum Lead {
    There(String),
    Nowhere,
    NotKnown,
}

impl ConsoleKeys {
    pub fn at_the_lock(machine: &Machine, lock: &Lock) -> ConsoleKeys {
        if lock.leaves_the_console_keys() {
            return ConsoleKeys::Work;
        }
        match sysrq::to_the_consoles(machine) {
            Ok(Some(way)) => ConsoleKeys::WorkAfter(way),
            Ok(None) => ConsoleKeys::DoNothing,
            Err(why) => ConsoleKeys::NotKnownOfTheKernel(why),
        }
    }

    pub fn work_by_themselves(&self) -> bool {
        matches!(self, ConsoleKeys::Work)
    }

    pub fn may_lead_somewhere(&self) -> bool {
        !matches!(self, ConsoleKeys::DoNothing)
    }

    pub fn lead_to(&self, number: u32) -> Lead {
        match self {
            ConsoleKeys::Work => Lead::There(format!("Ctrl+Alt+F{number}")),
            ConsoleKeys::WorkAfter(way) => {
                Lead::There(format!("{} and then Ctrl+Alt+F{number}", way.keys))
            }
            ConsoleKeys::DoNothing => Lead::Nowhere,
            ConsoleKeys::NotKnownOfBach | ConsoleKeys::NotKnownOfTheKernel(_) => Lead::NotKnown,
        }
    }

    pub fn passed_by(&self) -> Option<Finding> {
        match self {
            ConsoleKeys::Work | ConsoleKeys::DoNothing => None,
            ConsoleKeys::WorkAfter(way) => Some(
                Finding::warning(format!(
                    "{PASSED_BY}: after {}, Ctrl+Alt+F1 to F12 lead to the text consoles again (kernel.sysrq)",
                    way.keys
                ))
                .fixed_by(way.fix.clone()),
            ),
            ConsoleKeys::NotKnownOfBach => Some(Finding::not_checked(WHAT_BACH_DOES)),
            ConsoleKeys::NotKnownOfTheKernel(why) => Some(Finding::not_checked(format!(
                "whether keys of the kernel pass `console-keys no` by: {why}"
            ))),
        }
    }

    pub fn price(&self) -> Option<Finding> {
        match self {
            ConsoleKeys::Work | ConsoleKeys::NotKnownOfBach => None,
            ConsoleKeys::DoNothing => Some(Finding::fine(OVER_THE_NETWORK)),
            ConsoleKeys::WorkAfter(_) | ConsoleKeys::NotKnownOfTheKernel(_) => {
                Some(Finding::fine(HAVE_THE_NETWORK_READY))
            }
        }
    }
}
