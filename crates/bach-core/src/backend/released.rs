use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::backend::session::{AsErrno, Session};
use smithay::reexports::input::LibinputInterface;
use smithay::reexports::rustix::fs::{self, OFlags};

pub const HOLD: Duration = Duration::from_secs(5);
pub const MOST: usize = 256;

#[derive(Debug)]
pub struct Held<F> {
    kept: VecDeque<(u64, F)>,
    last: Option<Instant>,
}

impl<F> Default for Held<F> {
    fn default() -> Self {
        Self {
            kept: VecDeque::new(),
            last: None,
        }
    }
}

impl<F> Held<F> {
    pub fn keep(&mut self, device: u64, item: F, now: Instant) -> Option<F> {
        if self.kept.len() >= MOST {
            return Some(item);
        }
        self.last = Some(now);
        self.kept.push_back((device, item));
        None
    }

    pub fn due(&self) -> Option<Instant> {
        self.last.map(|last| last.checked_add(HOLD).unwrap_or(last))
    }

    pub fn ripe(&self, now: Instant) -> bool {
        self.due().is_some_and(|due| now >= due)
    }

    pub fn of(&mut self, device: u64) -> Vec<F> {
        let mut found = Vec::new();
        let mut rest = VecDeque::new();
        for (kept, item) in self.kept.drain(..) {
            if kept == device {
                found.push(item);
            } else {
                rest.push_back((kept, item));
            }
        }
        self.kept = rest;
        if self.kept.is_empty() {
            self.last = None;
        }
        found
    }

    pub fn all(&mut self) -> Vec<F> {
        self.last = None;
        self.kept.drain(..).map(|(_, item)| item).collect()
    }
}

pub type Kept = Rc<RefCell<Held<OwnedFd>>>;

pub struct LateRelease<S> {
    session: S,
    held: Kept,
}

impl<S> LateRelease<S> {
    pub fn new(session: S, held: Kept) -> Self {
        Self { session, held }
    }
}

impl<S: Session> LibinputInterface for LateRelease<S> {
    fn open_restricted(&mut self, path: &Path, flags: i32) -> Result<OwnedFd, i32> {
        if let Ok(found) = fs::stat(path) {
            let earlier = match self.held.try_borrow_mut() {
                Ok(mut held) => held.of(found.st_rdev),
                Err(_) => Vec::new(),
            };
            for fd in earlier {
                let _ = self.session.close(fd);
            }
        }
        self.session
            .open(path, OFlags::from_bits_truncate(flags.cast_unsigned()))
            .map_err(|error| error.as_errno().unwrap_or(1))
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        let now = Instant::now();
        let Ok(found) = fs::fstat(&fd) else {
            let _ = self.session.close(fd);
            return;
        };
        let spilled = match self.held.try_borrow_mut() {
            Ok(mut held) => held.keep(found.st_rdev, fd, now),
            Err(_) => Some(fd),
        };
        if let Some(fd) = spilled {
            let _ = self.session.close(fd);
        }
    }
}

pub fn release<S: Session>(session: &mut S, held: &Kept) -> usize {
    let fds = match held.try_borrow_mut() {
        Ok(mut held) => held.all(),
        Err(_) => return 0,
    };
    let count = fds.len();
    for fd in fds {
        let _ = session.close(fd);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default, Clone)]
    struct Seat {
        said: Rc<RefCell<Vec<String>>>,
    }

    impl Seat {
        fn said(&self) -> Vec<String> {
            self.said.borrow().clone()
        }
    }

    impl Session for Seat {
        type Error = ();

        fn open(&mut self, path: &Path, _flags: OFlags) -> Result<OwnedFd, ()> {
            self.said
                .borrow_mut()
                .push(format!("open {}", path.display()));
            std::fs::File::open(path).map(OwnedFd::from).map_err(|_| ())
        }

        fn close(&mut self, fd: OwnedFd) -> Result<(), ()> {
            let device = fs::fstat(&fd).map(|found| found.st_rdev).unwrap_or(0);
            self.said.borrow_mut().push(format!("close {device}"));
            Ok(())
        }

        fn change_vt(&mut self, _vt: i32) -> Result<(), ()> {
            Err(())
        }

        fn is_active(&self) -> bool {
            true
        }

        fn seat(&self) -> String {
            "seat0".into()
        }
    }

    fn device_of(path: &str) -> u64 {
        fs::stat(path).unwrap().st_rdev
    }

    fn opened(inside: &mut LateRelease<Seat>, path: &str) -> OwnedFd {
        inside.open_restricted(Path::new(path), 0).unwrap()
    }

    #[test]
    fn a_device_taken_away_is_let_go_of_only_when_asked() {
        let seat = Seat::default();
        let held = Kept::default();
        let mut inside = LateRelease::new(seat.clone(), held.clone());
        let null = opened(&mut inside, "/dev/null");
        let zero = opened(&mut inside, "/dev/zero");
        inside.close_restricted(null);
        inside.close_restricted(zero);
        assert_eq!(seat.said(), vec!["open /dev/null", "open /dev/zero"]);
        assert_eq!(release(&mut seat.clone(), &held), 2);
        assert_eq!(
            seat.said()[2..],
            [
                format!("close {}", device_of("/dev/null")),
                format!("close {}", device_of("/dev/zero")),
            ]
        );
        assert_eq!(release(&mut seat.clone(), &held), 0);
        assert_eq!(seat.said().len(), 4);
    }

    #[test]
    fn a_device_opened_again_is_let_go_of_first_and_stays_open() {
        let seat = Seat::default();
        let held = Kept::default();
        let mut inside = LateRelease::new(seat.clone(), held.clone());
        let old = opened(&mut inside, "/dev/null");
        let other = opened(&mut inside, "/dev/zero");
        inside.close_restricted(old);
        inside.close_restricted(other);
        let new = opened(&mut inside, "/dev/null");
        assert_eq!(
            seat.said()[2..],
            [
                format!("close {}", device_of("/dev/null")),
                "open /dev/null".to_string(),
            ]
        );
        assert_eq!(release(&mut seat.clone(), &held), 1);
        assert_eq!(
            seat.said().last(),
            Some(&format!("close {}", device_of("/dev/zero")))
        );
        assert_eq!(fs::fstat(&new).unwrap().st_rdev, device_of("/dev/null"));
    }

    #[test]
    fn the_devices_are_let_go_of_only_once_none_was_kept_for_a_while() {
        let start = Instant::now();
        let mut held = Held::default();
        assert_eq!(held.due(), None);
        assert!(!held.ripe(start + HOLD));
        assert!(held.keep(1, 'a', start).is_none());
        let switch = start + Duration::from_millis(4_900);
        assert!(held.keep(2, 'b', switch).is_none());
        assert!(!held.ripe(start + HOLD));
        assert_eq!(held.due(), Some(switch + HOLD));
        assert!(held.ripe(switch + HOLD));
        assert_eq!(held.all(), vec!['a', 'b']);
        assert_eq!(held.due(), None);
    }

    #[test]
    fn taking_the_last_device_of_one_number_clears_the_deadline() {
        let start = Instant::now();
        let mut held = Held::default();
        assert!(held.keep(1, 'a', start).is_none());
        assert!(held.keep(2, 'b', start).is_none());
        assert_eq!(held.of(1), vec!['a']);
        assert_eq!(held.due(), Some(start + HOLD));
        assert_eq!(held.of(2), vec!['b']);
        assert_eq!(held.due(), None);
        assert!(held.of(3).is_empty());
    }

    #[test]
    fn past_the_limit_a_device_is_let_go_of_at_once() {
        let seat = Seat::default();
        let held = Kept::default();
        let mut inside = LateRelease::new(seat.clone(), held.clone());
        for _ in 0..MOST {
            let fd = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
            inside.close_restricted(fd);
        }
        assert!(seat.said().is_empty());
        let fd = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
        inside.close_restricted(fd);
        assert_eq!(seat.said().len(), 1);
        assert_eq!(held.borrow().kept.len(), MOST);
    }

    #[test]
    fn a_device_closed_while_the_list_is_in_use_is_let_go_of_at_once() {
        let seat = Seat::default();
        let held = Kept::default();
        let mut inside = LateRelease::new(seat.clone(), held.clone());
        let busy = held.borrow_mut();
        let fd = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
        inside.close_restricted(fd);
        drop(busy);
        assert_eq!(seat.said().len(), 1);
        assert!(held.borrow().kept.is_empty());
    }
}
