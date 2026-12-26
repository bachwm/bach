use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::Programs;
use crate::starter::{CHILDREN_MOST, Trouble};

const ASK_AGAIN_AFTER: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Endings {
    unended: VecDeque<u64>,
    again: Option<Instant>,
}

impl Endings {
    pub(super) fn adds(&mut self, id: u64) {
        if self.unended.len() >= CHILDREN_MOST {
            self.unended.pop_front();
        }
        self.unended.push_back(id);
    }

    pub(super) fn asks(&mut self, programs: &mut impl Programs, now: Instant) -> bool {
        let was_busy = self.again.take().is_some();
        while let Some(id) = self.unended.front() {
            match programs.end(*id) {
                Ok(()) => {
                    self.unended.pop_front();
                }
                Err(Trouble::Busy) => {
                    self.again = Some(now + ASK_AGAIN_AFTER);
                    return !was_busy;
                }
                Err(_) => self.unended.clear(),
            }
        }
        false
    }

    pub(super) fn wait(&self) -> bool {
        !self.unended.is_empty()
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.again
    }
}
