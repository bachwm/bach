use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::time::Duration;

use bach_config::Settings;
use bach_file::{LOOKS_EVERY, Read, Saved};

use super::{Trouble, mistakes};

const LOCK_LOOKS: [&str; 2] = ["theme.kdl", "lock.kdl"];
const KEEPS: &str = "Bach goes on with the settings it has";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    Accepted {
        settings: Box<Settings>,
        bytes: Vec<u8>,
    },
    Kept {
        trouble: Trouble,
    },
    LockLooks,
}

pub struct Asking(SyncSender<()>);

impl Asking {
    pub fn ask(&self) -> bool {
        !matches!(self.0.try_send(()), Err(TrySendError::Disconnected(())))
    }
}

fn news(path: &Path, read: &Read, how: &str) -> (Vec<String>, Taken) {
    let shown = path.display();
    let kept = |trouble, notes| (notes, Taken::Kept { trouble });
    let bytes = match read {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            let note = format!("the settings file {shown} is gone; {KEEPS}");
            return kept(Trouble::Gone, vec![note]);
        }
        Err(error) => return kept(Trouble::Unreadable, vec![format!("{error}; {KEEPS}")]),
    };
    match bach_config::read(bytes) {
        Ok(settings) => {
            let taken = Taken::Accepted {
                settings: Box::new(settings),
                bytes: bytes.clone(),
            };
            (vec![format!("{how} {shown}")], taken)
        }
        Err(errors) => {
            let mut notes = mistakes(&shown.to_string(), &errors);
            notes.push(format!("the settings file was not taken; {KEEPS}"));
            kept(Trouble::Mistakes(errors.len()), notes)
        }
    }
}

fn watch(
    mut saved: Saved,
    mut looks: [Saved; 2],
    (asked, every): (&Receiver<()>, Duration),
    mut say: impl FnMut(&str),
    mut tell: impl FnMut(Taken) -> bool,
) {
    loop {
        let how = match asked.recv_timeout(every) {
            Ok(()) => {
                let was_there = *saved.holds() != Ok(None);
                saved.reads();
                if !was_there && *saved.holds() == Ok(None) {
                    say(&format!(
                        "bachctl asked to read the settings file again, and there is no settings file at {}; {KEEPS}",
                        saved.path().display()
                    ));
                    continue;
                }
                "settings read again as bachctl asked, from"
            }
            Err(RecvTimeoutError::Timeout) if saved.looks() => "settings read again from",
            Err(RecvTimeoutError::Timeout) => {
                let changed = looks.each_mut().map(Saved::looks).contains(&true);
                if changed && !tell(Taken::LockLooks) {
                    return;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (notes, taken) = news(saved.path(), saved.holds(), how);
        for note in &notes {
            say(note);
        }
        if !tell(taken) {
            return;
        }
    }
}

pub fn start(
    path: PathBuf,
    seen: Option<Read>,
    say: impl FnMut(&str) + Send + 'static,
    tell: impl FnMut(Taken) -> bool + Send + 'static,
) -> Result<Asking, String> {
    let (asks, asked) = sync_channel(1);
    let watches = move || {
        let looks = LOCK_LOOKS.map(|name| Saved::new(path.with_file_name(name)));
        let saved = match seen {
            Some(seen) => Saved::known(path, seen),
            None => Saved::new(path),
        };
        watch(saved, looks, (&asked, LOOKS_EVERY), say, tell);
    };
    std::thread::Builder::new()
        .name("bach-settings-watch".to_string())
        .spawn(watches)
        .map(|_| Asking(asks))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
