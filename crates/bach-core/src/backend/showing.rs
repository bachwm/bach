use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bach_model::{ConnectorId, CrtcId};

use smithay::backend::allocator::dmabuf::Dmabuf;

use crate::adapter::{Order, Unlit};
use crate::backend::dumb::Unshown;
use crate::wayland::LockNow;

pub const AWAY: u64 = u64::MAX;
const NOT_OURS: &str = "the screens are not Bach's now";

#[derive(Debug, Default)]
pub struct Facts {
    lock: LockNow,
    hidden: AtomicBool,
    ours: AtomicBool,
    lends: AtomicBool,
    fetches: AtomicBool,
    turn: AtomicU64,
}

impl Facts {
    pub fn beside(lock: LockNow) -> Self {
        Self {
            lock,
            hidden: AtomicBool::new(false),
            ours: AtomicBool::new(true),
            lends: AtomicBool::new(false),
            fetches: AtomicBool::new(false),
            turn: AtomicU64::new(0),
        }
    }

    pub fn holds(&self, ours: bool) {
        if !ours {
            self.turn.fetch_add(1, Ordering::AcqRel);
        }
        self.ours.store(ours, Ordering::Release);
        self.hides(false);
    }

    pub fn hides(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::Release);
    }

    pub fn lends(&self, lends: bool) {
        self.lends.store(lends, Ordering::Release);
    }

    pub fn lent(&self) -> bool {
        self.lends.load(Ordering::Acquire)
    }

    pub fn can_fetch(&self, can: bool) {
        self.fetches.store(can, Ordering::Release);
    }

    pub fn fetches(&self) -> bool {
        self.lent() && self.fetches.load(Ordering::Acquire)
    }

    pub fn turn(&self) -> u64 {
        self.turn.load(Ordering::Acquire)
    }

    fn allows(&self, turn: u64, lock: Option<u64>) -> bool {
        self.ours() && self.turn() == turn && self.lock() == lock
    }

    fn lock(&self) -> Option<u64> {
        let hidden = self.hidden.load(Ordering::Acquire);
        self.lock.number().or(hidden.then_some(AWAY))
    }

    fn ours(&self) -> bool {
        self.ours.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Part {
    pub fn with(self, other: Part) -> Part {
        if self.width == 0 {
            return other;
        }
        if other.width == 0 {
            return self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Part {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Load {
    Rows(Vec<u8>),
    Sheet(Dmabuf),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub crtc: CrtcId,
    pub number: u64,
    pub turn: u64,
    pub lock: Option<u64>,
    pub load: Load,
    pub changed: Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handed {
    pub begun: Instant,
    pub done: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    Answered(Result<(), Unlit>),
    Shown {
        crtc: CrtcId,
        frame: Option<u64>,
        at: Option<Duration>,
        sequence: Option<u32>,
    },
    Unshown {
        crtc: CrtcId,
        frame: u64,
        why: Option<String>,
    },
    Back {
        crtc: CrtcId,
        load: Load,
        handed: Option<Handed>,
    },
    Covered(u64),
    Lost {
        crtc: CrtcId,
        why: String,
    },
    Bare {
        crtc: CrtcId,
        why: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture<'a> {
    Black,
    Made { load: &'a Load, changed: Part },
}

pub trait Glass {
    type Mode;

    fn reset(&mut self) -> Result<(), String>;
    fn light(&mut self, on: (ConnectorId, CrtcId), mode: &Self::Mode) -> Result<(), Unlit>;
    fn off(&mut self, crtc: CrtcId) -> Result<(), String>;
    fn fits(
        &mut self,
        new: &(ConnectorId, CrtcId, Self::Mode),
        lowered: &(ConnectorId, CrtcId, Self::Mode),
    ) -> Result<(), Unlit>;
    fn show(
        &mut self,
        crtc: CrtcId,
        picture: Picture<'_>,
        still: &dyn Fn() -> bool,
    ) -> Result<(), Unshown>;
    fn seen(&mut self, crtc: CrtcId);
    fn flips(&mut self) -> Vec<Flip>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flip {
    pub crtc: CrtcId,
    pub at: Option<Duration>,
    pub sequence: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cover {
    frame: Option<u64>,
    lock: Option<u64>,
}

#[derive(Debug, Default)]
struct Screen {
    under_way: Option<Cover>,
    seen: Option<Cover>,
    refused_black: bool,
}

impl Screen {
    fn newest(&self) -> Option<Cover> {
        self.under_way.or(self.seen)
    }
}

pub struct Shows<G: Glass> {
    glass: G,
    screens: BTreeMap<CrtcId, Screen>,
    reset_owed: bool,
    told: Option<u64>,
}

impl<G: Glass> Shows<G> {
    pub fn new(glass: G) -> Self {
        Self {
            glass,
            screens: BTreeMap::new(),
            reset_owed: true,
            told: None,
        }
    }

    pub fn ordered(&mut self, order: Order<G::Mode>, facts: &Facts) -> Vec<Said> {
        let mut said = Vec::new();
        let done = if facts.ours() {
            self.carries_out(order, facts, &mut said)
        } else {
            Err(Unlit::Failed(NOT_OURS.to_string()))
        };
        said.insert(0, Said::Answered(done));
        said.extend(self.looks(facts));
        said
    }

    fn carries_out(
        &mut self,
        order: Order<G::Mode>,
        facts: &Facts,
        said: &mut Vec<Said>,
    ) -> Result<(), Unlit> {
        match order {
            Order::Reset => {
                self.reset_owed = true;
                self.screens.clear();
                self.glass.reset()?;
                self.reads_what_is_left(said);
                self.reset_owed = false;
                Ok(())
            }
            Order::Light {
                connector,
                crtc,
                mode,
            } => {
                let was_lit = self.screens.contains_key(&crtc);
                let lit = self
                    .switches_off(crtc, said)
                    .map_err(Unlit::from)
                    .and_then(|()| self.lights((connector, crtc), &mode, facts));
                if was_lit {
                    said.extend(lost(crtc, &lit));
                }
                lit
            }
            Order::Off { crtc } => {
                let off = self.switches_off(crtc, said).map_err(Unlit::from);
                said.extend(lost(crtc, &off));
                off
            }
            Order::Test { new, lowered } => self.glass.fits(&new, &lowered),
        }
    }

    fn lights(
        &mut self,
        on: (ConnectorId, CrtcId),
        mode: &G::Mode,
        facts: &Facts,
    ) -> Result<(), Unlit> {
        self.glass.light(on, mode)?;
        self.screens.insert(on.1, Screen::default());
        self.goes_black(on.1, facts)
            .map_err(|why| Unlit::Failed(why.to_string()))
    }

    fn switches_off(&mut self, crtc: CrtcId, said: &mut Vec<Said>) -> Result<(), String> {
        if !self.screens.contains_key(&crtc) {
            return Ok(());
        }
        self.glass.off(crtc)?;
        self.screens.remove(&crtc);
        self.reads_what_is_left(said);
        Ok(())
    }

    fn reads_what_is_left(&mut self, said: &mut Vec<Said>) {
        for flip in self.glass.flips() {
            said.extend(self.completes(flip));
        }
    }

    pub fn framed(&mut self, frame: Frame, facts: &Facts) -> Vec<Said> {
        let Frame {
            crtc,
            number,
            turn,
            lock,
            load,
            changed,
        } = frame;
        let fits = !self.reset_owed && facts.allows(turn, lock);
        let begun = Instant::now();
        let mut handed = None;
        let why = match self.screens.get_mut(&crtc) {
            Some(screen) if fits && screen.under_way.is_none() => {
                let picture = Picture::Made {
                    load: &load,
                    changed,
                };
                let still = || facts.allows(turn, lock);
                match self.glass.show(crtc, picture, &still) {
                    Ok(()) => {
                        handed = Some(Handed {
                            begun,
                            done: Instant::now(),
                        });
                        screen.under_way = Some(Cover {
                            frame: Some(number),
                            lock,
                        });
                        None
                    }
                    Err(Unshown::Busy) => Some(None),
                    Err(Unshown::Failed(why)) => Some(Some(why)),
                }
            }
            _ => Some(None),
        };
        let mut said = vec![Said::Back { crtc, load, handed }];
        said.extend(why.map(|why| Said::Unshown {
            crtc,
            frame: number,
            why,
        }));
        said.extend(self.looks(facts));
        said
    }

    pub fn flipped(&mut self, flip: Flip, facts: &Facts) -> Vec<Said> {
        let mut said = Vec::from_iter(self.completes(flip));
        said.extend(self.looks(facts));
        said
    }

    fn completes(&mut self, flip: Flip) -> Option<Said> {
        let Flip { crtc, at, sequence } = flip;
        let screen = self.screens.get_mut(&crtc)?;
        let cover = screen.under_way.take()?;
        screen.seen = Some(cover);
        self.glass.seen(crtc);
        Some(Said::Shown {
            crtc,
            frame: cover.frame,
            at,
            sequence,
        })
    }

    pub fn owes_black(&self, facts: &Facts) -> bool {
        facts.ours() && facts.lock().is_some_and(|lock| self.told != Some(lock))
    }

    pub fn looks(&mut self, facts: &Facts) -> Vec<Said> {
        let Some(lock) = facts.lock() else {
            self.told = None;
            for screen in self.screens.values_mut() {
                screen.refused_black = false;
            }
            return Vec::new();
        };
        if !facts.ours() || self.reset_owed {
            return Vec::new();
        }
        let mut said = Vec::new();
        let bare: Vec<CrtcId> = self
            .screens
            .iter()
            .filter(|(_, screen)| {
                screen.under_way.is_none()
                    && screen.newest().and_then(|cover| cover.lock) != Some(lock)
            })
            .map(|(crtc, _)| *crtc)
            .collect();
        for crtc in bare {
            match self.goes_black(crtc, facts) {
                Ok(()) | Err(Unshown::Busy) => {}
                Err(Unshown::Failed(why)) => self.goes_dark(crtc, &why, &mut said),
            }
        }
        let covered = self.screens.values().all(|screen| {
            let under = |cover: Option<Cover>| cover.and_then(|cover| cover.lock) == Some(lock);
            under(screen.seen) && under(screen.newest())
        });
        if covered && self.told != Some(lock) {
            self.told = Some(lock);
            said.push(Said::Covered(lock));
        }
        said
    }

    fn goes_black(&mut self, crtc: CrtcId, facts: &Facts) -> Result<(), Unshown> {
        let lock = facts.lock();
        self.glass.show(crtc, Picture::Black, &|| facts.ours())?;
        if let Some(screen) = self.screens.get_mut(&crtc) {
            screen.under_way = Some(Cover { frame: None, lock });
        }
        Ok(())
    }

    fn goes_dark(&mut self, crtc: CrtcId, refused: &str, said: &mut Vec<Said>) {
        match self.switches_off(crtc, said) {
            Ok(()) => said.push(Said::Lost {
                crtc,
                why: format!("{refused}; it is switched off"),
            }),
            Err(why) => {
                let told = self
                    .screens
                    .get_mut(&crtc)
                    .is_none_or(|screen| std::mem::replace(&mut screen.refused_black, true));
                if !told {
                    said.push(Said::Bare {
                        crtc,
                        why: format!("{refused}; and it cannot be switched off: {why}"),
                    });
                }
            }
        }
    }
}

fn lost(crtc: CrtcId, done: &Result<(), Unlit>) -> Option<Said> {
    let (Unlit::Refused(why) | Unlit::Failed(why)) = done.as_ref().err()?;
    Some(Said::Lost {
        crtc,
        why: why.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Seen {
        did: Vec<String>,
        busy: bool,
        refuses: bool,
        stays_lit: bool,
        refuses_modes: bool,
        stays_taken: bool,
        seen: usize,
        left: Vec<Flip>,
        meanwhile: Option<Box<dyn Fn()>>,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Seen>>);

    impl Fake {
        fn did(&self) -> Vec<String> {
            std::mem::take(&mut self.0.borrow_mut().did)
        }
        fn notes(&self, what: String) {
            self.0.borrow_mut().did.push(what);
        }
    }

    impl Glass for Fake {
        type Mode = u32;

        fn reset(&mut self) -> Result<(), String> {
            if self.0.borrow().stays_taken {
                return Err("no".into());
            }
            self.notes("reset".into());
            Ok(())
        }
        fn light(&mut self, on: (ConnectorId, CrtcId), mode: &u32) -> Result<(), Unlit> {
            if self.0.borrow().refuses_modes {
                return Err(Unlit::Refused("too much".into()));
            }
            self.notes(format!("light {} {mode}", on.1.0));
            Ok(())
        }
        fn off(&mut self, crtc: CrtcId) -> Result<(), String> {
            if self.0.borrow().stays_lit {
                return Err("no".into());
            }
            self.notes(format!("off {}", crtc.0));
            Ok(())
        }
        fn fits(
            &mut self,
            _: &(ConnectorId, CrtcId, u32),
            _: &(ConnectorId, CrtcId, u32),
        ) -> Result<(), Unlit> {
            Ok(())
        }
        fn show(
            &mut self,
            crtc: CrtcId,
            picture: Picture<'_>,
            still: &dyn Fn() -> bool,
        ) -> Result<(), Unshown> {
            let meanwhile = self.0.borrow_mut().meanwhile.take();
            if let Some(meanwhile) = meanwhile {
                meanwhile();
            }
            if !still() {
                return Err(Unshown::Busy);
            }
            if self.0.borrow().busy {
                return Err(Unshown::Busy);
            }
            if self.0.borrow().refuses {
                return Err(Unshown::Failed("refused".into()));
            }
            self.notes(match picture {
                Picture::Black => format!("black {}", crtc.0),
                Picture::Made { .. } => format!("rows {}", crtc.0),
            });
            Ok(())
        }
        fn seen(&mut self, _: CrtcId) {
            self.0.borrow_mut().seen += 1;
        }
        fn flips(&mut self) -> Vec<Flip> {
            std::mem::take(&mut self.0.borrow_mut().left)
        }
    }

    const ONE: CrtcId = CrtcId(1);
    const TWO: CrtcId = CrtcId(2);

    fn flip(crtc: CrtcId) -> Flip {
        Flip {
            crtc,
            at: None,
            sequence: None,
        }
    }

    fn lit(crtcs: &[CrtcId]) -> (Shows<Fake>, Fake, Facts) {
        let fake = Fake::default();
        let facts = Facts::default();
        facts.holds(true);
        let mut shows = Shows::new(fake.clone());
        assert_eq!(
            shows.ordered(Order::Reset, &facts),
            [Said::Answered(Ok(()))]
        );
        for crtc in crtcs {
            let light = Order::Light {
                connector: ConnectorId(crtc.0 + 10),
                crtc: *crtc,
                mode: 60,
            };
            assert_eq!(shows.ordered(light, &facts), [Said::Answered(Ok(()))]);
            shows.flipped(flip(*crtc), &facts);
        }
        fake.did();
        (shows, fake, facts)
    }

    fn frame(crtc: CrtcId, number: u64, lock: Option<u64>) -> Frame {
        Frame {
            crtc,
            number,
            turn: 0,
            lock,
            load: Load::Rows(vec![7; 4]),
            changed: Part {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
        }
    }

    fn unshown(said: &[Said]) -> bool {
        said.iter().any(|said| matches!(said, Said::Unshown { .. }))
    }

    #[test]
    fn a_lock_turns_every_screen_black_and_is_told_when_all_are_seen() {
        let (mut shows, fake, facts) = lit(&[ONE, TWO]);
        facts.lock.says(Some(9));
        assert_eq!(shows.looks(&facts), []);
        assert_eq!(fake.did(), ["black 1", "black 2"]);
        let first = shows.flipped(flip(ONE), &facts);
        assert!(!first.contains(&Said::Covered(9)));
        let second = shows.flipped(flip(TWO), &facts);
        assert!(second.contains(&Said::Covered(9)));
        assert_eq!(shows.looks(&facts), []);
        assert_eq!(fake.did(), [""; 0]);
    }

    #[test]
    fn a_picture_from_before_the_lock_does_not_count_and_black_follows_it() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        assert!(!unshown(&shows.framed(frame(ONE, 1, None), &facts)));
        facts.lock.says(Some(4));
        assert_eq!(shows.looks(&facts), []);
        let said = shows.flipped(flip(ONE), &facts);
        assert!(!said.contains(&Said::Covered(4)));
        assert_eq!(fake.did(), ["rows 1", "black 1"]);
        assert!(shows.flipped(flip(ONE), &facts).contains(&Said::Covered(4)));
    }

    #[test]
    fn only_a_picture_that_was_handed_to_the_screen_says_when() {
        let (mut shows, _, facts) = lit(&[ONE]);
        let handed = |said: Vec<Said>| match said.first() {
            Some(Said::Back { handed, .. }) => handed.is_some(),
            _ => panic!("the rows did not come back"),
        };
        assert!(handed(shows.framed(frame(ONE, 1, None), &facts)));
        assert!(!handed(shows.framed(frame(ONE, 2, Some(1)), &facts)));
    }

    #[test]
    fn a_picture_made_for_another_lock_is_never_shown() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        facts.lock.says(Some(2));
        shows.looks(&facts);
        shows.flipped(flip(ONE), &facts);
        fake.did();
        assert!(unshown(&shows.framed(frame(ONE, 1, None), &facts)));
        assert!(unshown(&shows.framed(frame(ONE, 2, Some(1)), &facts)));
        assert_eq!(fake.did(), [""; 0]);
        assert!(!unshown(&shows.framed(frame(ONE, 3, Some(2)), &facts)));
        facts.lock.says(None);
        shows.flipped(flip(ONE), &facts);
        assert!(unshown(&shows.framed(frame(ONE, 4, Some(2)), &facts)));
    }

    #[test]
    fn the_same_number_after_an_open_lock_is_told_again() {
        let (mut shows, _, facts) = lit(&[ONE]);
        facts.lock.says(Some(1));
        shows.looks(&facts);
        assert!(shows.flipped(flip(ONE), &facts).contains(&Said::Covered(1)));
        facts.lock.says(None);
        shows.looks(&facts);
        facts.lock.says(Some(2));
        shows.looks(&facts);
        assert!(shows.flipped(flip(ONE), &facts).contains(&Said::Covered(2)));
    }

    #[test]
    fn screens_turn_black_before_another_console_comes_and_show_again_when_it_does_not() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        facts.hides(true);
        shows.looks(&facts);
        assert_eq!(fake.did(), ["black 1"]);
        assert!(unshown(&shows.framed(frame(ONE, 1, None), &facts)));
        let said = shows.flipped(flip(ONE), &facts);
        assert!(said.contains(&Said::Covered(AWAY)));
        facts.hides(false);
        shows.looks(&facts);
        assert!(!unshown(&shows.framed(frame(ONE, 2, None), &facts)));
        assert_eq!(fake.did(), ["rows 1"]);
        shows.flipped(flip(ONE), &facts);
        facts.hides(true);
        shows.looks(&facts);
        let said = shows.flipped(flip(ONE), &facts);
        assert!(said.contains(&Said::Covered(AWAY)));
        facts.holds(false);
        facts.holds(true);
        let turn = facts.turn();
        let back = Frame {
            turn,
            ..frame(ONE, 3, None)
        };
        assert!(!unshown(&shows.framed(back, &facts)));
    }

    #[test]
    fn a_screen_lit_at_the_lock_is_black_before_anything_else_and_counts_once_it_is_seen() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        facts.lock.says(Some(6));
        shows.looks(&facts);
        fake.did();
        let light = Order::Light {
            connector: ConnectorId(12),
            crtc: TWO,
            mode: 60,
        };
        assert_eq!(shows.ordered(light, &facts), [Said::Answered(Ok(()))]);
        assert_eq!(fake.did(), ["light 2 60", "black 2"]);
        assert!(unshown(&shows.framed(frame(TWO, 1, None), &facts)));
        let covered = Said::Covered(6);
        assert!(!shows.flipped(flip(ONE), &facts).contains(&covered));
        assert!(shows.flipped(flip(TWO), &facts).contains(&covered));
        assert!(!unshown(&shows.framed(frame(TWO, 2, Some(6)), &facts)));
        shows.flipped(flip(TWO), &facts);
        assert_eq!(fake.did(), ["rows 2"]);
    }

    #[test]
    fn a_reset_that_fails_confirms_no_lock_and_one_that_works_leaves_no_screen() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().stays_taken = true;
        facts.lock.says(Some(1));
        assert!(matches!(
            shows.ordered(Order::Reset, &facts).as_slice(),
            [Said::Answered(Err(_))]
        ));
        assert_eq!(shows.looks(&facts), []);
        fake.0.borrow_mut().stays_taken = false;
        fake.0.borrow_mut().left = vec![flip(ONE)];
        assert_eq!(
            shows.ordered(Order::Reset, &facts),
            [Said::Answered(Ok(())), Said::Covered(1)]
        );
        assert_eq!(fake.did(), ["reset"]);
        assert_eq!(fake.0.borrow().left, []);
    }

    #[test]
    fn black_is_owed_from_the_lock_until_it_is_told_and_only_while_the_screens_are_ours() {
        let (mut shows, _, facts) = lit(&[ONE]);
        assert!(!shows.owes_black(&facts));
        facts.lock.says(Some(1));
        assert!(shows.owes_black(&facts));
        shows.looks(&facts);
        assert!(shows.owes_black(&facts));
        shows.flipped(flip(ONE), &facts);
        assert!(!shows.owes_black(&facts));
        facts.lock.says(Some(2));
        assert!(shows.owes_black(&facts));
        facts.holds(false);
        assert!(!shows.owes_black(&facts));
    }

    #[test]
    fn a_picture_that_the_kernel_refuses_says_why_and_one_that_is_seen_frees_its_buffer() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().refuses = true;
        let said = shows.framed(frame(ONE, 1, None), &facts);
        let why = Some("refused".to_string());
        assert!(said.contains(&Said::Unshown {
            crtc: ONE,
            frame: 1,
            why,
        }));
        fake.0.borrow_mut().refuses = false;
        let before = fake.0.borrow().seen;
        shows.framed(frame(ONE, 2, None), &facts);
        shows.flipped(flip(ONE), &facts);
        assert_eq!(fake.0.borrow().seen, before + 1);
    }

    #[test]
    fn a_part_joined_with_an_empty_one_stays_as_it_is() {
        let part = frame(ONE, 1, None).changed;
        assert_eq!(part.with(Part::default()), part);
        assert_eq!(Part::default().with(part), part);
    }

    #[test]
    fn the_black_of_a_change_of_consoles_that_failed_does_not_count_for_the_next_one() {
        let (mut shows, _, facts) = lit(&[ONE]);
        facts.hides(true);
        shows.looks(&facts);
        assert!(
            shows
                .flipped(flip(ONE), &facts)
                .contains(&Said::Covered(AWAY))
        );
        facts.hides(false);
        shows.looks(&facts);
        assert!(!unshown(&shows.framed(frame(ONE, 1, None), &facts)));
        facts.hides(true);
        assert_eq!(shows.looks(&facts), []);
        let said = shows.flipped(flip(ONE), &facts);
        assert!(!said.contains(&Said::Covered(AWAY)));
        let said = shows.flipped(flip(ONE), &facts);
        assert!(said.contains(&Said::Covered(AWAY)));
    }

    #[test]
    fn a_lock_counts_more_than_the_change_to_another_console() {
        let (mut shows, _, facts) = lit(&[ONE]);
        facts.hides(true);
        facts.lock.says(Some(5));
        shows.looks(&facts);
        let said = shows.flipped(flip(ONE), &facts);
        assert!(said.contains(&Said::Covered(5)));
    }

    #[test]
    fn a_busy_screen_is_tried_again() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().busy = true;
        facts.lock.says(Some(1));
        assert_eq!(shows.looks(&facts), []);
        fake.0.borrow_mut().busy = false;
        shows.looks(&facts);
        assert_eq!(fake.did(), ["black 1"]);
    }

    #[test]
    fn a_screen_that_refuses_the_black_picture_is_switched_off() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().refuses = true;
        facts.lock.says(Some(1));
        let said = shows.looks(&facts);
        assert!(matches!(
            said.as_slice(),
            [Said::Lost { .. }, Said::Covered(1)]
        ));
        assert_eq!(fake.did(), ["off 1"]);
    }

    #[test]
    fn a_screen_that_neither_covers_nor_goes_dark_is_told_once_and_never_covered() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().refuses = true;
        fake.0.borrow_mut().stays_lit = true;
        for lock in [1, 2] {
            facts.lock.says(Some(lock));
            assert!(matches!(
                shows.looks(&facts).as_slice(),
                [Said::Bare { .. }]
            ));
            assert_eq!(shows.looks(&facts), []);
            facts.lock.says(None);
            shows.looks(&facts);
        }
    }

    #[test]
    fn a_card_without_a_screen_is_covered_only_after_its_first_reset() {
        let fake = Fake::default();
        let facts = Facts::default();
        facts.holds(true);
        facts.lock.says(Some(1));
        let mut shows = Shows::new(fake);
        assert_eq!(shows.looks(&facts), []);
        assert!(
            shows
                .ordered(Order::Reset, &facts)
                .contains(&Said::Covered(1))
        );
    }

    #[test]
    fn nothing_is_shown_while_the_screens_are_not_ours() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        let facts = Rc::new(facts);
        let seen = Rc::clone(&facts);
        fake.0.borrow_mut().meanwhile = Some(Box::new(move || seen.holds(false)));
        facts.hides(true);
        assert_eq!(shows.looks(&facts), []);
        let turn = facts.turn();
        for turn in [0, turn] {
            let old = Frame {
                turn,
                ..frame(ONE, 1, None)
            };
            assert!(unshown(&shows.framed(old, &facts)));
        }
        assert!(matches!(
            shows.ordered(Order::Reset, &facts).as_slice(),
            [Said::Answered(Err(_))]
        ));
        facts.lock.says(Some(1));
        assert_eq!(shows.looks(&facts), []);
        assert_eq!(fake.did(), [""; 0]);
    }

    #[test]
    fn a_picture_is_dropped_when_the_session_locks_or_the_screens_go_while_it_is_copied() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        let facts = Rc::new(facts);
        let seen = Rc::clone(&facts);
        fake.0.borrow_mut().meanwhile = Some(Box::new(move || seen.lock.says(Some(3))));
        assert!(unshown(&shows.framed(frame(ONE, 1, None), &facts)));
        assert_eq!(fake.did(), ["black 1"]);
        facts.lock.says(None);
        shows.flipped(flip(ONE), &facts);
        let seen = Rc::clone(&facts);
        fake.0.borrow_mut().meanwhile = Some(Box::new(move || {
            seen.holds(false);
            seen.holds(true);
        }));
        assert!(unshown(&shows.framed(frame(ONE, 2, None), &facts)));
        assert!(unshown(&shows.framed(frame(ONE, 3, None), &facts)));
        assert!(fake.did().is_empty());
        let turn = facts.turn();
        let fresh = Frame {
            turn,
            ..frame(ONE, 4, None)
        };
        assert!(!unshown(&shows.framed(fresh, &facts)));
    }

    #[test]
    fn a_lit_screen_that_cannot_be_switched_off_is_said_to_be_lost() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().stays_lit = true;
        let light = Order::Light {
            connector: ConnectorId(11),
            crtc: ONE,
            mode: 144,
        };
        for order in [light, Order::Off { crtc: ONE }] {
            assert!(matches!(
                shows.ordered(order, &facts).as_slice(),
                [Said::Answered(Err(_)), Said::Lost { crtc: ONE, .. }]
            ));
        }
    }

    #[test]
    fn a_second_picture_waits_for_the_first() {
        let (mut shows, _, facts) = lit(&[ONE]);
        assert!(!unshown(&shows.framed(frame(ONE, 1, None), &facts)));
        let said = shows.framed(frame(ONE, 2, None), &facts);
        assert!(unshown(&said));
        assert!(matches!(said.first(), Some(Said::Back { .. })));
    }

    #[test]
    fn a_picture_that_was_on_its_way_to_a_screen_switched_off_counts_for_nothing_later() {
        let (mut shows, fake, facts) = lit(&[ONE, TWO]);
        shows.framed(frame(ONE, 1, None), &facts);
        shows.framed(frame(TWO, 2, None), &facts);
        fake.0.borrow_mut().left = vec![flip(ONE), flip(TWO)];
        let said = shows.ordered(Order::Off { crtc: ONE }, &facts);
        assert!(matches!(
            said.as_slice(),
            [
                Said::Answered(Ok(())),
                Said::Shown {
                    crtc: TWO,
                    frame: Some(2),
                    ..
                }
            ]
        ));
        facts.lock.says(Some(1));
        let light = Order::Light {
            connector: ConnectorId(11),
            crtc: ONE,
            mode: 60,
        };
        assert!(!shows.ordered(light, &facts).contains(&Said::Covered(1)));
        shows.flipped(flip(TWO), &facts);
        assert!(shows.flipped(flip(ONE), &facts).contains(&Said::Covered(1)));
    }

    #[test]
    fn a_lit_screen_whose_new_mode_is_refused_is_said_to_be_dark() {
        let (mut shows, fake, facts) = lit(&[ONE]);
        fake.0.borrow_mut().refuses_modes = true;
        let light = Order::Light {
            connector: ConnectorId(11),
            crtc: ONE,
            mode: 144,
        };
        assert!(matches!(
            shows.ordered(light, &facts).as_slice(),
            [
                Said::Answered(Err(Unlit::Refused(_))),
                Said::Lost { crtc: ONE, .. }
            ]
        ));
        assert_eq!(fake.did(), ["off 1"]);
    }
}
