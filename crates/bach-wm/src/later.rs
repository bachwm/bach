use std::time::Instant;

use crate::say;

pub struct Later<Wake> {
    wake: Wake,
    due: Option<Instant>,
}

impl<Wake: Fn() + Clone + Send + 'static> Later<Wake> {
    pub fn new(wake: Wake) -> Later<Wake> {
        Later { wake, due: None }
    }

    pub fn wakes_at(&mut self, at: Instant) {
        if self.due.is_some_and(|due| due > Instant::now()) {
            return;
        }
        let wake = self.wake.clone();
        let sleeps = move || {
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            wake();
        };
        let thread = std::thread::Builder::new().name("bach-wm-later".to_string());
        match thread.spawn(sleeps) {
            Ok(_) => self.due = Some(at),
            Err(error) => say(&format!("cannot start a thread that waits: {error}")),
        }
    }
}
