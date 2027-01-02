use bach_model::WindowId;

use super::Server;
use crate::control::leaving::Leaving;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTold {
    pub window: u64,
    pub title: String,
    pub app: String,
}

impl Server {
    pub fn open_told(&self) -> Vec<OpenTold> {
        let shown = self.shown_windows();
        shown
            .map(|id| (id, self.named(id)))
            .map(|(WindowId(window), (title, app))| OpenTold { window, title, app })
            .collect()
    }

    pub fn told_to_leave(&mut self, asked: Leaving) -> Vec<OpenTold> {
        match asked {
            Leaving::Ask => self.asks_all_to_close(),
            Leaving::Show(window) => self.goes_to_open(window),
            Leaving::Open | Leaving::End | Leaving::EndAnyway => {}
        }
        self.open_told()
    }

    pub fn asks_all_to_close(&self) {
        for id in self.shown_windows() {
            self.asks_to_close(id);
        }
    }

    pub fn goes_to_open(&mut self, window: u64) {
        let asked = WindowId(window);
        let there = self.shown_windows().any(|id| id == asked);
        if there {
            self.wants_up(asked, true);
        }
    }

    fn shown_windows(&self) -> impl Iterator<Item = WindowId> {
        let windows = self.shell.windows.stack().iter().rev();
        windows
            .filter(|window| window.size.is_some())
            .map(|window| window.id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::hands::{Hand, Heard};
    use super::super::lifecycle::{server, stay};
    use super::super::toplevels::{Win, lit};

    const CLOSE: u32 = 1;

    fn asked(heard: &Heard, win: &Win) -> bool {
        let mut heard = heard.iter();
        heard.any(|(from, opcode, _)| *from == win.top && *opcode == CLOSE)
    }

    #[test]
    fn every_window_is_asked_to_close_and_told_until_it_is_gone() {
        let mut server = server();
        server.screens(&lit(1000, 800));
        assert_eq!(server.open_told(), []);
        let mut hand = Hand::new(&mut server, "leaving");
        let first = hand.shows(&mut server, 400, 300);
        let mut other = Hand::new(&mut server, "leaving-too");
        let second = other.shows(&mut server, 300, 200);
        let open = server.open_told();
        assert_eq!(open.len(), 2);
        let below = open[1].window;
        server.goes_to_open(below);
        assert_eq!(server.open_told()[0].window, below);
        server.goes_to_open(below + 1000);
        assert_eq!(server.open_told()[0].window, below);
        server.asks_all_to_close();
        assert!(asked(&hand.heard(&mut server), &first));
        assert!(asked(&other.heard(&mut server), &second));
        assert_eq!(server.open_told().len(), 2);
        drop(other);
        stay(&mut server, 1, "after the other app left");
        assert_eq!(server.open_told().len(), 1);
    }
}
