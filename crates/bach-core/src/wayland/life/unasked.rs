use std::time::{Duration, Instant};

use bach_config::Lock as Named;

use super::lock::Lock;
use super::{Life, Programs, Server};
use crate::control::{self, NoLock, OWN_GUARD, OWN_LOCK, Prepared};

const NOT_KNOWN: &str = "it is not known whether this account has a password on this computer";
const LOOKS_AGAIN: usize = 5;
const LOOKS_AGAIN_AFTER: Duration = Duration::from_secs(60);
const SLEPT_BEFORE: &str = "the machine slept before Bach knew that the password opens its lock";

pub(super) enum Password {
    Set,
    Missing(String),
    Unknown(String),
}

enum Opens {
    Yes,
    No(NoLock),
    Unclear(NoLock),
}

#[derive(Default)]
pub(super) struct Unasked {
    pub(super) password: Option<Password>,
    looks: bool,
    decided: Option<Result<(), NoLock>>,
    unclear: usize,
    again: Option<Instant>,
    pub(super) owes: bool,
}

impl Unasked {
    pub(super) fn looks_anew(&mut self) {
        self.looks = true;
        self.again = None;
        self.password = None;
    }

    pub(super) fn sleeps_unlocked(&mut self) {
        self.owes |= self.decided.is_none() || self.unclear > 0;
    }

    pub(super) fn why_not(&self) -> NoLock {
        match &self.decided {
            Some(Err(why)) => why.clone(),
            Some(Ok(())) | None => NoLock::NotDecided,
        }
    }
}

impl Lock {
    pub(super) fn looks_again_at(&self) -> Option<Instant> {
        self.unasked.again.filter(|_| self.lies_quiet())
    }

    pub(super) fn looks_again(&self, now: Instant) -> bool {
        self.looks_again_at().is_some_and(|at| at <= now)
    }

    fn opens_with_the_password(&self, starts: bool) -> Opens {
        if !starts {
            return Opens::No(NoLock::Because(control::STARTER_GONE.to_string()));
        }
        let locks_all_the_same =
            |why: &str| NoLock::Because(format!("{why}; {}", control::A_BLOCK_LOCKS));
        let unknown = match &self.unasked.password {
            Some(Password::Missing(why)) => return Opens::No(locks_all_the_same(why)),
            Some(Password::Unknown(why)) => Some(why.as_str()),
            Some(Password::Set) => None,
            None => Some(NOT_KNOWN),
        };
        let not_yet = || Opens::Unclear(NoLock::NotDecided);
        let trouble = match self.found_of_the_guard() {
            None => return not_yet(),
            Some(Prepared::Misfits(how)) => Some(format!("{OWN_GUARD} {how}")),
            Some(Prepared::Fits(troubles)) => troubles
                .first()
                .map(|trouble| format!("{OWN_GUARD} says: {trouble}")),
        };
        if let Some(trouble) = trouble {
            return Opens::Unclear(NoLock::Because(trouble));
        }
        if let Some(why) = unknown {
            return Opens::Unclear(locks_all_the_same(why));
        }
        match &self.preparation.ours {
            None => not_yet(),
            Some(Prepared::Misfits(how)) => {
                let why = format!("{OWN_LOCK} would fail, because it {how}");
                Opens::Unclear(NoLock::Because(why))
            }
            Some(Prepared::Fits(_)) => Opens::Yes,
        }
    }
}

impl<P: Programs> Life<P> {
    pub(super) fn lock_decides(&mut self, server: &mut Server, now: Instant) {
        if !self.lock.is_unasked()
            || !self.lock.unasked.looks
            || self.lock.preparation.asks()
            || !self.lock.lies_quiet()
            || server.locked()
        {
            return;
        }
        let found = self.lock.opens_with_the_password(self.programs.is_some());
        let unasked = &mut self.lock.unasked;
        unasked.looks = false;
        let again = matches!(found, Opens::Unclear(_)) && unasked.unclear < LOOKS_AGAIN;
        unasked.unclear = if again { unasked.unclear + 1 } else { 0 };
        unasked.again = again.then(|| now + LOOKS_AGAIN_AFTER);
        unasked.owes &= again || matches!(found, Opens::Yes);
        if again && unasked.decided.is_some() {
            return;
        }
        let decided = match found {
            Opens::Yes => Ok(()),
            Opens::No(why) | Opens::Unclear(why) => Err(why),
        };
        if unasked.decided.as_ref() == Some(&decided) {
            return;
        }
        match &decided {
            Ok(()) => self.lock_says(control::LOCKS_UNASKED),
            Err(why) => {
                self.lock_says_named(why.says(), control::NO_LOCK_BY_ITSELF.to_string());
            }
        }
        let locks = decided.is_ok();
        self.lock.names(locks.then(Named::default).as_ref());
        self.lock.unasked.decided = Some(decided);
        self.lock_key_is_named(server);
        server.may_lock(self.lock.may());
        if locks && std::mem::take(&mut self.lock.unasked.owes) {
            let _ = self.locks_for(SLEPT_BEFORE, server, now);
        }
    }
}
