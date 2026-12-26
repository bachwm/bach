use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};

use bach_file::{LOOKS_EVERY, Saved};
use bach_theme::{Colours, Followed, Part};
use bach_wm_model::Settings;

use crate::tell::{How, Standing};
use crate::usual::Usual;
use crate::{config, say};

const KEEPS: &str = "bach-wm goes on with the settings it has";

pub struct Source {
    file: Saved,
    terminal: Vec<String>,
    usual: Option<Usual>,
    by_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub settings: Option<Settings>,
    pub how: How,
    pub notes: Vec<String>,
}

impl Source {
    pub fn begin(
        path: Option<PathBuf>,
        usual: Option<Usual>,
        terminal: Vec<String>,
    ) -> (Settings, Standing, Option<Source>) {
        let file = path.map(Saved::new);
        let own = file.as_ref().map(|file| (file.path(), file.holds()));
        let (settings, standing) = config::load(own, usual.as_ref(), terminal.clone());
        let by_default = standing.usual.is_some();
        let source = file.map(|file| Source {
            file,
            terminal,
            usual,
            by_default,
        });
        (settings, standing, source)
    }

    fn standing(&mut self, how: How) -> Standing {
        match how {
            How::Usual => self.by_default = true,
            How::Read => self.by_default = false,
            _ => {}
        }
        Standing {
            file: Some(self.file.path().to_path_buf()),
            usual: (self.usual.as_ref())
                .filter(|_| self.by_default)
                .map(|usual| usual.file.clone()),
            how,
        }
    }

    pub fn look(&mut self) -> Option<Read> {
        self.file.looks().then(|| self.again())
    }

    fn again(&self) -> Read {
        let path = self.file.path();
        let shown = path.display();
        match config::examine(path, self.file.holds(), self.terminal.clone()) {
            Ok(Some(settings)) => Read {
                settings: Some(settings),
                how: How::Read,
                notes: vec![format!("settings read again from {shown}")],
            },
            Ok(None) => self.goes_by_the_default(),
            Err(mut notes) => {
                let how = How::Refused {
                    kept: true,
                    problems: notes.clone(),
                };
                notes.push(format!("the settings file was not taken; {KEEPS}"));
                Read {
                    settings: None,
                    how,
                    notes,
                }
            }
        }
    }

    fn goes_by_the_default(&self) -> Read {
        let gone = format!("the settings file {} is gone", self.file.path().display());
        let kept = |mut notes: Vec<String>| {
            notes.push(format!("{gone}; {KEEPS}"));
            Read {
                settings: None,
                how: How::Gone,
                notes,
            }
        };
        let Some(usual) = &self.usual else {
            return kept(Vec::new());
        };
        match config::of_the_default(usual, self.terminal.clone()) {
            Ok(settings) => Read {
                settings: Some(settings),
                how: How::Usual,
                notes: vec![format!(
                    "{gone}; the default settings of {} count again",
                    usual.file.display()
                )],
            },
            Err(problems) => kept(problems),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct News {
    pub settings: Option<Settings>,
    pub standing: Option<Standing>,
    pub colours: Option<Colours>,
}

pub struct Watcher {
    news: Arc<Mutex<News>>,
    _ends: SyncSender<()>,
}

impl Watcher {
    pub fn new(
        source: Option<Source>,
        theme: Option<Followed>,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Watcher, String> {
        let news = Arc::new(Mutex::new(News::default()));
        let told = Arc::clone(&news);
        let (ends, ended) = sync_channel(1);
        std::thread::Builder::new()
            .name("bach-wm-settings".to_string())
            .spawn(move || watch((source, theme), &ended, &told, &wake))
            .map_err(|e| format!("cannot make the thread that reads the settings again: {e}"))?;
        Ok(Watcher { news, _ends: ends })
    }

    pub fn news(&self) -> News {
        std::mem::take(&mut *self.news.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn watch(
    (mut source, mut theme): (Option<Source>, Option<Followed>),
    ended: &Receiver<()>,
    told: &Mutex<News>,
    wake: &impl Fn(),
) {
    while ended.recv_timeout(LOOKS_EVERY) == Err(RecvTimeoutError::Timeout) {
        if let Some(theme) = &mut theme
            && theme.looks(say)
        {
            let mut news = told.lock().unwrap_or_else(PoisonError::into_inner);
            news.colours = Some(theme.colours_of(Part::Windows));
            drop(news);
            wake();
        }
        let Some((source, read)) = source
            .as_mut()
            .and_then(|source| source.look().map(|read| (source, read)))
        else {
            continue;
        };
        for note in &read.notes {
            say(note);
        }
        let taken = read.settings.is_some();
        let standing = source.standing(read.how);
        {
            let mut news = told.lock().unwrap_or_else(PoisonError::into_inner);
            news.standing = Some(standing);
            news.settings = read.settings.or(news.settings.take());
        }
        if taken {
            wake();
        }
    }
}

#[cfg(test)]
mod tests;
