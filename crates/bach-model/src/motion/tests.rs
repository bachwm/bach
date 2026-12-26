use super::*;
use crate::places::PlaceId;
use crate::windows::{Border, Laid, Looks, Opacity, Shade};
use crate::workspaces::Workspace;

mod before;
mod overview;
mod row;
mod slide;

const W1: WindowId = WindowId(1);
const SPRING: Pace = Pace::Spring { ms: 300, bounce: 0 };
const LINE: Pace = Pace::Curve {
    ms: 100,
    ease: [333, 333, 667, 667],
};

fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame {
        x,
        y,
        width,
        height,
    }
}

fn near(one: Frame, other: Frame) -> bool {
    one.sides()
        .into_iter()
        .zip(other.sides())
        .all(|(one, other)| (one - other).abs() < 0.5)
}

#[derive(Clone)]
struct Desk {
    windows: Windows,
    motions: Motions,
    laid: Laid,
    workspaces: Workspaces,
    now: u64,
    serial: u32,
}

fn screen(place: u64, x: i32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: size(1000, 800),
    }
}

fn desk(pace: Pace) -> Desk {
    let mut windows = Windows::new();
    windows.screens(&[screen(1, 0)]);
    windows.open(W1).unwrap();
    windows.sized(W1, Some(size(100, 80))).unwrap();
    let laid = Laid {
        stack: vec![W1],
        at: BTreeMap::from([(W1, Point { x: 10, y: 20 })]),
        size: BTreeMap::from([(W1, size(100, 80))]),
        paces: BTreeMap::from([(Animation::Move, pace)]),
        ..Laid::default()
    };
    let mut desk = Desk {
        windows,
        motions: Motions::default(),
        laid,
        workspaces: Workspaces::new(),
        now: 0,
        serial: u32::MAX,
    };
    desk.lays();
    desk.at(0);
    desk
}

impl Desk {
    fn looks(&mut self, id: WindowId) -> &mut Looks {
        self.laid.looks.entry(id).or_default()
    }

    fn lays(&mut self) {
        self.windows.lay(self.laid.clone());
        self.motions.shown();
    }

    fn moves(&mut self, x: i32, y: i32) {
        self.laid.at.insert(W1, Point { x, y });
        self.lays();
    }

    fn follows(&mut self, waits: bool, jumps: bool) {
        let now = Moment(self.now * 1000);
        self.motions
            .follow(&self.windows, &self.workspaces, |_| waits, jumps, now);
    }

    fn asks(&mut self, width: u32, height: u32) {
        self.serial = self.serial.wrapping_add(1);
        self.motions.asked(W1, Moment(self.now * 1000));
        self.motions.told(W1, self.serial);
        self.laid.size.insert(W1, size(width, height));
    }

    fn draws(&mut self, width: u32, height: u32) {
        let size = size(width, height);
        self.windows.sized(W1, Some(size)).unwrap();
    }

    fn answers(&mut self, width: u32, height: u32) {
        self.answers_the(self.serial, width, height);
    }

    fn answers_the(&mut self, serial: u32, width: u32, height: u32) {
        self.draws(width, height);
        let size = size(width, height);
        self.motions
            .answered(W1, Some(size), serial, Moment(self.now * 1000));
    }

    fn at(&mut self, ms: u64) -> Option<Frame> {
        self.now = ms;
        self.follows(false, false);
        self.seen()
    }

    fn seen(&self) -> Option<Frame> {
        let drawn = self.windows.drawn();
        let one = drawn.iter().find(|one| one.part == Part::Window(W1))?;
        self.motions
            .carried(W1, one.at, one.size)
            .map(|carried| carried.to)
    }
}

#[test]
fn a_window_goes_along_its_curve_and_then_stands_exactly() {
    let mut desk = desk(LINE);
    assert_eq!(desk.seen(), None);
    desk.moves(110, 220);
    let start = desk.at(1000).unwrap();
    assert!(near(start, frame(10.0, 20.0, 100.0, 80.0)), "{start:?}");
    let half = desk.at(1050).unwrap();
    assert!(near(half, frame(60.0, 120.0, 100.0, 80.0)), "{half:?}");
    assert_eq!(desk.at(1100), None);
}

#[test]
fn a_curve_can_overshoot_and_ends_where_the_window_stands() {
    let ease = [50, 900, 100, 1050];
    assert!(eased(ease, 0.001) < 0.2);
    assert!((0..=100).any(|part| eased(ease, f64::from(part) / 100.0) > 1.001));
    assert!((eased(ease, 1.0) - 1.0).abs() < 1e-6);
    for part in 0..=100 {
        let part = f64::from(part) / 100.0;
        assert!((eased([333, 333, 667, 667], part) - part).abs() < 1e-3);
    }
}

#[test]
fn a_spring_solves_its_own_equation_and_overshoots_only_with_a_bounce() {
    for bounce in [0, 10, 50] {
        let damping = 1.0 - f64::from(bounce) / 100.0;
        let turns = TAU / 0.3;
        let step = 1e-5;
        let mut least = f64::INFINITY;
        for ms in 0..900 {
            let at = f64::from(ms) / 1000.0 + step;
            let place = |time: f64| spring(200.0, 300.0, turns, damping, time).0;
            let (here, speed) = spring(200.0, 300.0, turns, damping, at);
            let slope = (place(at + step) - place(at - step)) / (2.0 * step);
            assert!((slope - speed).abs() < 0.1, "{bounce} {ms}");
            let pull = |time: f64| spring(200.0, 300.0, turns, damping, time).1;
            let gains = (pull(at + step) - pull(at - step)) / (2.0 * step);
            let wanted = -turns * turns * here - 2.0 * damping * turns * speed;
            assert!((gains - wanted).abs() < 1.0, "{bounce} {ms}");
            least = least.min(here);
        }
        assert_eq!(least < -0.1, bounce > 0, "{bounce}: {least}");
    }
}

#[test]
fn a_window_goes_past_its_place_as_far_as_the_bounce_says_and_never_without_one() {
    let farthest = |bounce: u32| {
        let mut desk = desk(Pace::Spring { ms: 300, bounce });
        desk.moves(510, 20);
        (1000..2000)
            .filter_map(|ms| desk.at(ms))
            .map(|seen| seen.x)
            .fold(0.0, f64::max)
    };
    assert!(farthest(0) <= 510.0);
    let (little, much) = (farthest(10), farthest(50));
    assert!(little > 510.5 && little < 512.0, "{little}");
    assert!(much > 580.0 && much < 595.0, "{much}");
}

#[test]
fn a_window_sent_elsewhere_halfway_turns_around_from_where_it_is_seen_with_its_speed() {
    let mut desk = desk(SPRING);
    desk.moves(510, 20);
    desk.at(1000);
    let before = desk.at(1059).unwrap();
    let there = desk.at(1060).unwrap();
    desk.moves(10, 20);
    let turned = desk.at(1060).unwrap();
    assert!(near(there, turned), "{there:?} {turned:?}");
    let after = desk.at(1061).unwrap();
    let (came, goes) = (there.x - before.x, after.x - turned.x);
    assert!(came > 1.0 && goes > came * 0.6, "{came} {goes}");
    assert_eq!(desk.at(3000), None);
}

#[test]
fn a_resized_window_stays_in_its_old_frame_until_its_round_is_shown() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.answers(300, 80);
    desk.now = 1000;
    desk.follows(true, false);
    let old = frame(10.0, 20.0, 100.0, 80.0);
    assert_eq!(desk.seen(), Some(old));
    desk.moves(210, 20);
    let start = desk.at(1010).unwrap();
    assert!(near(start, old), "{start:?}");
    let half = desk.at(1060).unwrap();
    assert!(near(half, frame(110.0, 20.0, 200.0, 80.0)), "{half:?}");
}

#[test]
fn a_window_that_may_not_glide_also_stays_in_its_old_frame_until_its_round_is_shown() {
    let mut desk = desk(LINE);
    desk.laid.paces = BTreeMap::from([(Animation::Fade, LINE)]);
    desk.lays();
    desk.at(500);
    desk.asks(300, 80);
    desk.answers(300, 80);
    desk.now = 1000;
    desk.follows(true, false);
    assert_eq!(desk.seen(), Some(frame(10.0, 20.0, 100.0, 80.0)));
    assert!(!desk.motions.moving());
    desk.moves(210, 20);
    assert_eq!(desk.at(1010), None);
}

#[test]
fn an_app_that_answers_late_still_glides_and_one_that_resizes_itself_jumps() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.lays();
    assert_eq!(desk.at(1000), None);
    desk.answers(300, 80);
    desk.at(1400);
    let half = desk.at(1450).unwrap();
    assert!(near(half, frame(10.0, 20.0, 200.0, 80.0)), "{half:?}");
    assert_eq!(desk.at(2000), None);
    desk.draws(200, 80);
    assert_eq!(desk.at(2010), None);
}

#[test]
fn an_app_that_keeps_its_size_as_the_answer_and_resizes_later_jumps() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.lays();
    desk.at(1000);
    desk.answers(100, 80);
    desk.at(1100);
    desk.draws(200, 80);
    assert_eq!(desk.at(1200), None);
}

#[test]
fn an_answer_counts_when_the_app_gives_it_and_not_when_a_frame_sees_it() {
    for (answer, later) in [(100, 200), (300, 200)] {
        let mut desk = desk(LINE);
        desk.asks(300, 80);
        desk.lays();
        desk.at(1000);
        desk.answers(answer, 80);
        desk.draws(later, 80);
        assert_eq!(desk.at(1010), None, "{answer}");
        desk.draws(300, 80);
        assert_eq!(desk.at(1020), None, "{answer}");
    }
}

#[test]
fn an_answer_before_the_round_is_shown_counts_for_the_size_it_gave() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.answers(100, 80);
    desk.draws(200, 80);
    desk.lays();
    assert_eq!(desk.at(1000), None);
}

#[test]
fn a_window_sent_elsewhere_goes_there_at_the_size_its_app_took_unasked() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.answers(100, 80);
    desk.draws(200, 80);
    desk.moves(110, 20);
    let start = desk.at(1000).unwrap();
    assert!(near(start, frame(10.0, 20.0, 200.0, 80.0)), "{start:?}");
    let half = desk.at(1050).unwrap();
    assert!(near(half, frame(60.0, 20.0, 200.0, 80.0)), "{half:?}");
}

#[test]
fn an_answer_to_an_earlier_round_does_not_settle_the_next_one() {
    for answered in [100, 300] {
        let mut desk = desk(LINE);
        desk.asks(300, 80);
        desk.lays();
        desk.at(1000);
        desk.answers(answered, 80);
        desk.asks(500, 80);
        desk.now = 1010;
        desk.follows(true, false);
        desk.lays();
        assert_eq!(desk.at(1200).is_some(), answered == 300);
        desk.answers(500, 80);
        let start = desk.at(1400).unwrap();
        let from = f64::from(answered);
        assert!(near(start, frame(10.0, 20.0, from, 80.0)), "{start:?}");
    }
}

#[test]
fn each_late_answer_glides_or_jumps_like_the_round_that_asked() {
    for jumps in [true, false] {
        let mut desk = desk(LINE);
        desk.asks(300, 80);
        desk.lays();
        desk.now = 1000;
        desk.follows(false, jumps);
        desk.asks(500, 80);
        desk.lays();
        desk.now = 1010;
        desk.follows(false, !jumps);
        desk.answers_the(desk.serial.wrapping_sub(1), 300, 80);
        assert_eq!(desk.at(1200).is_some(), !jumps);
        desk.at(1400);
        desk.answers(500, 80);
        assert_eq!(desk.at(1600).is_some(), jumps);
    }
}

#[test]
fn a_round_that_waits_to_be_shown_takes_nothing_from_the_answer_before_it() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.lays();
    desk.at(1000);
    desk.asks(500, 80);
    desk.follows(true, true);
    desk.lays();
    desk.at(1200);
    desk.answers(500, 80);
    assert!(desk.at(1400).is_some());
}

#[test]
fn only_the_newest_requests_that_wait_for_an_answer_are_kept() {
    let mut desk = desk(LINE);
    for more in 0..100 {
        desk.asks(300 + more, 80);
    }
    desk.lays();
    desk.at(1000);
    assert_eq!(desk.motions.tracks[&W1].asks.len(), ASKS_MOST);
    desk.answers(399, 80);
    assert!(desk.at(1200).is_some());
    assert!(desk.motions.tracks[&W1].asks.is_empty());
}

#[test]
fn a_request_that_is_not_sent_yet_takes_nothing_from_those_the_app_can_answer() {
    let mut desk = desk(LINE);
    for more in 0..8 {
        desk.asks(300 + more, 80);
    }
    let first = desk.serial.wrapping_sub(7);
    for _ in 0..100 {
        desk.motions.asked(W1, Moment(desk.now * 1000));
    }
    desk.lays();
    desk.at(1000);
    assert_eq!(desk.motions.tracks[&W1].asks.len(), 9);
    desk.motions.told(W1, desk.serial.wrapping_add(1));
    desk.answers_the(first, 300, 80);
    assert!(desk.at(1200).is_some());
    assert_eq!(desk.motions.tracks[&W1].asks.len(), 8);
    desk.at(1400);
    desk.answers_the(desk.serial.wrapping_add(1), 500, 80);
    assert!(desk.at(1600).is_some());
}

#[test]
fn a_late_answer_jumps_when_the_move_of_its_round_did() {
    for back in [10, 2000] {
        let mut desk = desk(Pace::Curve {
            ms: 1000,
            ease: [0, 2000, 1000, 2000],
        });
        if back == 10 {
            desk.moves(990, 20);
            desk.at(1000);
            assert!(desk.at(1300).unwrap().x > 1000.0);
        }
        desk.asks(300, 80);
        desk.moves(back, 20);
        assert_eq!(desk.at(1500), None, "{back}");
        desk.answers(300, 80);
        assert_eq!(desk.at(1700), None, "{back}");
        desk.moves(410, 20);
        assert_eq!(desk.at(1800).is_some(), back == 10);
    }
}

#[test]
fn an_answer_to_a_request_to_leave_the_whole_screen_jumps_also_after_a_size_of_its_own() {
    let mut desk = desk(LINE);
    desk.moves(0, 0);
    desk.draws(1000, 800);
    desk.at(1000);
    desk.asks(300, 80);
    desk.lays();
    desk.at(1200);
    desk.draws(200, 80);
    assert_eq!(desk.at(1400), None);
    desk.answers(300, 80);
    assert_eq!(desk.at(1600), None);
}

#[test]
fn a_window_that_hangs_over_every_edge_covers_its_screen() {
    let mut desk = desk(LINE);
    desk.answers(1100, 900);
    desk.asks(1100, 900);
    desk.moves(100, 100);
    desk.at(0);
    desk.moves(200, 100);
    assert!(desk.at(1000).is_some());
    desk.at(2000);
    desk.moves(-50, -50);
    assert_eq!(desk.at(3000), None);
    desk.moves(100, 100);
    assert_eq!(desk.at(4000), None);
}

#[test]
fn an_app_that_leaves_its_whole_screen_late_jumps_all_the_way() {
    let mut desk = desk(LINE);
    desk.answers(1000, 800);
    desk.asks(1000, 800);
    desk.moves(0, 0);
    desk.at(1000);
    desk.asks(500, 400);
    desk.moves(10, 10);
    assert_eq!(desk.at(2000), None);
    desk.answers(500, 400);
    assert_eq!(desk.at(2100), None);
}

#[test]
fn an_app_that_answers_an_older_size_first_glides_to_both() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.asks(500, 80);
    desk.lays();
    desk.at(1000);
    desk.answers_the(desk.serial.wrapping_sub(1), 300, 80);
    assert!(desk.at(1300).is_some());
    desk.answers(500, 80);
    let start = desk.at(1350).unwrap();
    assert!(near(start, frame(10.0, 20.0, 200.0, 80.0)), "{start:?}");
}

#[test]
fn a_window_that_only_waits_in_its_old_frame_does_not_move() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.answers(300, 80);
    desk.now = 1000;
    desk.follows(true, false);
    let moves = |desk: &Desk| {
        let carried = desk
            .motions
            .carried(W1, Point { x: 10, y: 20 }, size(300, 80));
        carried.map(|carried| carried.moves)
    };
    assert_eq!(moves(&desk), Some(false));
    desk.lays();
    desk.at(1010);
    assert_eq!(moves(&desk), Some(true));
}

fn resized(desk: &mut Desk, ms: u64, width: u32) -> Option<Frame> {
    desk.asks(width, 80);
    desk.answers(width, 80);
    desk.lays();
    desk.at(ms)
}

#[test]
fn a_window_squeezed_to_nothing_grows_again_from_what_is_seen() {
    let ease = [0, 2000, 1000, 2000];
    let mut desk = desk(Pace::Curve { ms: 1000, ease });
    resized(&mut desk, 0, 500);
    desk.at(5000);
    resized(&mut desk, 5000, 100);
    let squeezed = desk.at(5500).unwrap();
    assert!(near(squeezed, frame(10.0, 20.0, 1.0, 80.0)), "{squeezed:?}");
    let turned = resized(&mut desk, 5500, 300).unwrap();
    assert!(near(turned, squeezed), "{turned:?}");
    let grows = desk.at(5528).unwrap();
    assert!((grows.width - 163.0).abs() < 2.0, "{grows:?}");

    let bounce = 50;
    let mut sprung = self::desk(Pace::Spring { ms: 1000, bounce });
    resized(&mut sprung, 0, 900);
    sprung.at(20_000);
    resized(&mut sprung, 20_000, 100);
    let squeezed = (0..1000).find(|ms| sprung.at(20_000 + ms).is_some_and(|one| one.width <= 1.0));
    let turns = 20_010 + squeezed.unwrap();
    assert!(sprung.at(turns).unwrap().width <= 1.0);
    resized(&mut sprung, turns, 300);
    let grows = sprung.at(turns + 1).unwrap();
    assert!(grows.width > 1.0, "{grows:?}");
}

#[test]
fn a_window_resized_again_and_again_never_grows_out_of_hand() {
    let ease = [0, -1000, 0, -1000];
    let mut desk = desk(Pace::Curve { ms: 1000, ease });
    resized(&mut desk, 0, 200);
    desk.at(5000);
    let mut glided = 0;
    for turn in 0..40 {
        let width = if turn % 2 == 0 { 100 } else { 200 };
        let start = resized(&mut desk, 5000 + turn * 50, width);
        glided += u32::from(start.is_some());
        let seen = desk.at(5049 + turn * 50);
        assert!(
            seen.is_none_or(|seen| seen.width < 900.0),
            "{turn} {seen:?}"
        );
    }
    assert!(glided > 10, "{glided}");
}

#[test]
fn a_window_that_opens_fast_and_then_moves_slowly_never_grows_past_its_size() {
    let spring = |ms| Pace::Spring { ms, bounce: 0 };
    let mut desk = opening(Style::Pop(0));
    desk.laid.paces.insert(Animation::Open, spring(100));
    desk.laid.paces.insert(Animation::Move, spring(2000));
    desk.lays();
    desk.opens(1000, 200);
    desk.at(1016);
    let width = desk.come().1.unwrap().width;
    assert!((width - 53.24).abs() < 0.5, "{width}");
    desk.laid.at.insert(W2, Point { x: 300, y: 100 });
    desk.lays();
    for ms in 1016..5000 {
        desk.at(ms);
        let to = desk
            .motions
            .carried(W2, Point { x: 300, y: 100 }, size(200, 100));
        assert!(to.is_none_or(|one| one.to.width < 201.0), "{ms} {to:?}");
    }
}

#[test]
fn a_window_that_outgrows_both_its_sizes_on_the_way_is_there_at_once() {
    for waits in [false, true] {
        let mut desk = desk(Pace::Spring {
            ms: 1000,
            bounce: 0,
        });
        resized(&mut desk, 1000, 400);
        let slow = (1000..2000).find(|ms| desk.at(*ms).is_some_and(|seen| seen.width > 180.0));
        let start = slow.unwrap();
        resized(&mut desk, start, 100);
        let from = resized(&mut desk, start, 101).unwrap();
        assert!(from.width > 180.0 && desk.motions.moving());
        let mut last = from.width;
        for ms in start..start + 2000 {
            desk.now = ms;
            desk.follows(waits, false);
            let seen = desk.seen().map_or(0.0, |seen| seen.width);
            assert!(seen <= 202.0, "{seen}");
            last = last.max(seen);
        }
        assert!(last > 195.0 && desk.seen().is_none(), "{last}");
    }
}

#[test]
fn a_window_that_outgrew_its_sizes_unseen_leaves_nothing_when_it_closes() {
    for (later, leaves) in [(0, true), (75, false)] {
        let mut desk = desk(Pace::Spring {
            ms: 1000,
            bounce: 0,
        });
        desk.laid.paces.insert(Animation::Close, LINE);
        resized(&mut desk, 1000, 400);
        resized(&mut desk, 1161, 100);
        resized(&mut desk, 1161, 101);
        desk.windows.close(W1).unwrap();
        desk.at(1161 + later);
        assert_eq!(!desk.left().is_empty(), leaves, "{later}");
    }
}

#[test]
fn an_answer_that_comes_after_a_round_that_jumped_jumps_too() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    desk.lays();
    desk.now = 1000;
    desk.follows(false, true);
    desk.at(1100);
    desk.answers(300, 80);
    assert_eq!(desk.at(1400), None);
}

#[test]
fn a_window_resized_by_hand_stays_in_its_old_frame_and_then_jumps() {
    let mut desk = desk(LINE);
    desk.answers(300, 80);
    desk.now = 1000;
    desk.follows(true, true);
    assert_eq!(desk.seen(), Some(frame(10.0, 20.0, 100.0, 80.0)));
    desk.asks(300, 80);
    desk.lays();
    desk.now = 1010;
    desk.follows(false, true);
    assert_eq!(desk.seen(), None);
}

#[test]
fn a_window_sent_elsewhere_while_it_is_seen_on_no_screen_jumps() {
    let mut desk = desk(Pace::Curve {
        ms: 100,
        ease: [0, 2000, 1000, 2000],
    });
    desk.moves(990, 20);
    desk.at(1000);
    let past = desk.at(1050).unwrap();
    assert!(past.x > 1000.0, "{past:?}");
    desk.moves(10, 20);
    assert_eq!(desk.at(1050), None);
    desk.moves(510, 20);
    assert!(desk.at(1060).is_some());
}

#[test]
fn a_window_kept_on_its_screen_glides_over_its_edge_and_from_where_it_is_not_seen() {
    let mut desk = desk(LINE);
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.laid.only_on.insert(W1, PlaceId(1));
    desk.lays();
    desk.at(100);
    desk.moves(2210, 20);
    desk.at(1000);
    assert!(near(
        desk.at(1050).unwrap(),
        frame(1110.0, 20.0, 100.0, 80.0)
    ));
    desk.moves(-990, 20);
    desk.at(2000);
    assert!(near(
        desk.at(2050).unwrap(),
        frame(610.0, 20.0, 100.0, 80.0)
    ));
    assert_eq!(desk.at(2100), None);
    desk.moves(10, 20);
    desk.at(3000);
    assert!(near(
        desk.at(3050).unwrap(),
        frame(-490.0, 20.0, 100.0, 80.0)
    ));
}

#[test]
fn a_kept_window_glides_over_a_whole_other_screen_but_not_over_its_own() {
    let mut desk = desk(LINE);
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.windows.sized(W1, Some(size(1200, 900))).unwrap();
    desk.laid.only_on.insert(W1, PlaceId(1));
    desk.moves(900, 0);
    desk.at(100);
    desk.moves(1000, 0);
    desk.at(1000);
    assert!(desk.at(1050).is_some());
    desk.at(1100);
    desk.moves(0, 0);
    assert_eq!(desk.at(2000), None);
}

#[test]
fn a_window_that_arrives_early_stands_exactly_and_glides_again_later() {
    let mut desk = desk(LINE);
    desk.moves(510, 20);
    desk.at(1000);
    desk.at(1050);
    assert!(desk.motions.moving());
    desk.motions.arrive();
    assert!(!desk.motions.moving());
    assert_eq!(desk.at(1050), None);
    desk.moves(10, 20);
    assert!(desk.at(1060).is_some());
    desk.at(1200);
    assert!(!desk.motions.moving());
}

#[test]
fn nothing_glides_to_or_from_a_whole_screen_or_a_screen_that_is_gone_or_changed() {
    let mut fullscreen = desk(LINE);
    let small = size(100, 80);
    for (at, size) in [((0, 0), size(1000, 800)), ((10, 20), small)] {
        fullscreen.windows.sized(W1, Some(size)).unwrap();
        let now = Moment(fullscreen.now * 1000);
        fullscreen
            .motions
            .answered(W1, Some(size), fullscreen.serial, now);
        fullscreen.laid.size.insert(W1, size);
        fullscreen.moves(at.0, at.1);
        fullscreen.now += 1000;
        fullscreen.follows(false, false);
        assert_eq!(fullscreen.seen(), None);
    }
    let mut away = desk(LINE);
    away.moves(1200, 20);
    assert_eq!(away.at(1000), None);
    away.moves(10, 20);
    assert_eq!(away.at(1010), None);
    let mut plugged = desk(LINE);
    plugged.moves(300, 20);
    plugged.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    assert_eq!(plugged.at(1000), None);
    plugged.moves(1300, 20);
    assert!(plugged.at(1010).is_some());
}

#[test]
fn a_jump_and_the_end_of_the_window_manager_put_every_window_at_its_place() {
    let mut desk = desk(SPRING);
    desk.moves(510, 20);
    desk.at(1000);
    assert!(desk.at(1050).is_some());
    let mut dropped = desk.windows.clone();
    dropped.unlay();
    let mut motions = desk.motions.clone();
    motions.follow(
        &dropped,
        &Workspaces::new(),
        |_| false,
        false,
        Moment(1_050_000),
    );
    assert_eq!(
        motions,
        Motions {
            tracks: BTreeMap::new(),
            ..motions.clone()
        }
    );
    desk.follows(true, true);
    assert_eq!(desk.seen(), None);
    desk.moves(10, 20);
    desk.follows(false, true);
    assert_eq!(desk.seen(), None);
}

#[test]
fn a_pace_has_its_limits() {
    let spring = |ms, bounce| Pace::Spring { ms, bounce }.sound();
    assert!(spring(1, 0) && spring(2000, 50));
    assert!(!spring(0, 0) && !spring(2001, 0) && !spring(300, 51));
    let curve = |ms, ease| Pace::Curve { ms, ease }.sound();
    assert!(curve(300, [0, -1000, 1000, 2000]));
    assert!(!curve(0, [0; 4]) && !curve(2001, [0; 4]));
    for ease in [
        [-1, 0, 0, 0],
        [1001, 0, 0, 0],
        [0, -1001, 0, 0],
        [0, 2001, 0, 0],
        [0, 0, -1, 0],
        [0, 0, 1001, 0],
        [0, 0, 0, -1001],
        [0, 0, 0, 2001],
    ] {
        assert!(!curve(300, ease), "{ease:?}");
    }
}

#[test]
fn a_far_move_with_the_most_bounce_comes_to_rest() {
    for bounce in [0, 50] {
        let mut desk = desk(Pace::Spring { ms: 300, bounce });
        desk.moves(800, 700);
        desk.at(1000);
        let still = (1000..5000).find(|ms| desk.at(*ms).is_none());
        assert!(still.is_some_and(|ms| ms < 2000), "{bounce}: {still:?}");
    }
}

const W2: WindowId = WindowId(2);

fn opening(style: Style) -> Desk {
    let mut desk = desk(LINE);
    desk.laid.paces.insert(Animation::Open, LINE);
    desk.laid.opens = style;
    desk.lays();
    desk.at(10);
    desk
}

impl Desk {
    fn opens(&mut self, ms: u64, wide: u32) {
        self.windows.open(W2).unwrap();
        self.windows.sized(W2, Some(size(wide, 100))).unwrap();
        self.shows(wide);
        self.at(ms);
    }

    fn shows(&mut self, wide: u32) {
        self.laid.stack = vec![W1, W2];
        self.laid.at.insert(W2, Point { x: 200, y: 100 });
        self.laid.size.insert(W2, size(wide, 100));
        self.lays();
    }

    fn come(&self) -> (Option<f64>, Option<Frame>) {
        let at = Point { x: 200, y: 100 };
        let wide = self.laid.size[&W2];
        let carried = self.motions.carried(W2, at, wide);
        let tinted = self.motions.tinted(W2);
        (tinted.map(|tinted| tinted.come), carried.map(|one| one.to))
    }
}

#[test]
fn a_new_window_grows_from_its_middle_while_it_turns_solid() {
    let mut desk = opening(Style::Pop(80));
    desk.opens(1000, 200);
    let (come, seen) = desk.come();
    assert!(come.unwrap() < 0.01);
    assert!(near(seen.unwrap(), frame(220.0, 110.0, 160.0, 80.0)));
    assert!(desk.motions.moving());
    desk.at(1050);
    let (come, seen) = desk.come();
    assert!((come.unwrap() - 0.5).abs() < 0.01);
    assert!(near(seen.unwrap(), frame(210.0, 105.0, 180.0, 90.0)));
    desk.at(1100);
    assert_eq!(desk.come(), (None, None));
    assert_eq!(desk.motions.tinted(W1), None);
}

#[test]
fn a_new_window_that_only_fades_stands_at_its_place() {
    let mut desk = opening(Style::Fade);
    desk.opens(1000, 200);
    let (come, seen) = desk.come();
    assert!(come.unwrap() < 0.01 && seen.is_none());
    desk.at(1100);
    assert_eq!(desk.come(), (None, None));
}

#[test]
fn a_window_moved_while_it_opens_goes_on_from_what_is_seen() {
    let mut desk = opening(Style::Pop(50));
    desk.opens(1000, 200);
    desk.at(1050);
    let (_, before) = desk.come();
    desk.windows.sized(W2, Some(size(300, 100))).unwrap();
    desk.motions.asked(W2, Moment(desk.now * 1000));
    desk.motions.told(W2, 7);
    desk.motions
        .answered(W2, Some(size(300, 100)), 7, Moment(desk.now * 1000));
    desk.shows(300);
    desk.at(1050);
    let (come, after) = desk.come();
    assert!(near(before.unwrap(), after.unwrap()));
    assert!((come.unwrap() - 0.5).abs() < 0.01);
}

#[test]
fn a_window_that_was_there_or_hidden_does_not_open_again() {
    let mut hidden = opening(Style::Pop(80));
    hidden.laid.hidden.insert(W2);
    hidden.opens(1000, 200);
    hidden.laid.hidden.clear();
    hidden.lays();
    hidden.at(2000);
    assert_eq!(hidden.come(), (None, None));

    let mut again = opening(Style::Pop(80));
    again.opens(1000, 200);
    again.at(2000);
    again.laid.hidden.insert(W2);
    again.lays();
    again.at(2100);
    again.laid.hidden.clear();
    again.lays();
    again.at(2200);
    assert_eq!(again.come(), (None, None));

    let mut taken_over = opening(Style::Pop(80));
    taken_over.motions.stop();
    taken_over.opens(1000, 200);
    assert_eq!(taken_over.come(), (None, None));
}

#[test]
fn a_window_is_there_at_once_over_a_whole_screen_or_when_nothing_may_move() {
    let mut whole = opening(Style::Pop(80));
    whole.windows.open(W2).unwrap();
    whole.windows.sized(W2, Some(size(1000, 800))).unwrap();
    whole.shows(1000);
    whole.laid.at.insert(W2, Point { x: 0, y: 0 });
    whole.laid.size.insert(W2, size(1000, 800));
    whole.lays();
    whole.at(1000);
    assert_eq!(whole.motions.tinted(W2), None);

    let mut held = opening(Style::Pop(80));
    held.now = 1000;
    held.windows.open(W2).unwrap();
    held.windows.sized(W2, Some(size(200, 100))).unwrap();
    held.shows(200);
    held.follows(false, true);
    assert_eq!(held.come(), (None, None));

    let mut stopped = opening(Style::Pop(80));
    stopped.opens(1000, 200);
    stopped.at(1050);
    stopped.motions.arrive();
    assert_eq!(stopped.come(), (None, None));
}

fn glow(alpha: u8) -> Halo {
    Halo {
        size: 9,
        color: u32::from(alpha) << 24 | 0x00_33_66,
        ..Halo::default()
    }
}

fn looked() -> Desk {
    let mut desk = desk(LINE);
    let paces = &mut desk.laid.paces;
    paces.clear();
    paces.insert(Animation::Fade, LINE);
    paces.insert(Animation::BorderColor, LINE);
    let border = Border {
        width: 2,
        focused: Shade::plain(0xffff_0000),
        other: Shade::plain(0x8000_00ff),
        angle: 0,
    };
    let opacity = Opacity {
        focused: 100,
        other: 60,
    };
    desk.looks(W1).border = border;
    desk.looks(W1).opacity = opacity;
    desk.looks(W1).dimming = 40;
    desk.looks(W1).glow = glow(255);
    desk.laid.keyboard = Some(W1);
    desk.lays();
    desk.at(10);
    desk.at(500);
    desk
}

#[test]
fn a_window_that_loses_the_keyboard_changes_its_look_slowly_and_turns_back_halfway() {
    let mut desk = looked();
    assert_eq!(desk.motions.tinted(W1), None);
    desk.laid.keyboard = None;
    desk.lays();
    desk.at(1000);
    desk.at(1050);
    let half = desk.motions.tinted(W1).unwrap();
    let close = |one: f64, other: f64| (one - other).abs() < 0.01;
    assert!(close(half.light, 0.8) && close(half.opacity, 0.8));
    assert!(close(half.glow, 0.5) && close(half.come, 1.0));
    let [[red, green, blue, alpha], to] = half.border.unwrap();
    assert!(close(red, 0.5) && close(green, 0.0));
    assert!(close(blue, 0.25) && close(alpha, 0.75));
    assert_eq!(to, [red, green, blue, alpha]);
    desk.laid.keyboard = Some(W1);
    desk.lays();
    desk.at(1050);
    let turned = desk.motions.tinted(W1).unwrap();
    assert!(close(turned.light, half.light));
    desk.at(1150);
    assert_eq!(desk.motions.tinted(W1), None);
}

#[test]
fn a_look_never_goes_past_its_bounds_and_moves_need_a_pace_of_their_own() {
    let mut desk = looked();
    let bouncy = Pace::Spring {
        ms: 100,
        bounce: 50,
    };
    desk.laid.paces.insert(Animation::Fade, bouncy);
    for (ms, keyboard) in [(1000, None), (3000, Some(W1))] {
        desk.laid.keyboard = keyboard;
        desk.lays();
        for after in 0..400 {
            desk.at(ms + after);
            if let Some(seen) = desk.motions.tinted(W1) {
                let all = [seen.light, seen.opacity, seen.glow];
                assert!(
                    all.iter().all(|share| (0.0..=1.0).contains(share)),
                    "{seen:?}"
                );
            }
        }
    }
    desk.moves(300, 20);
    assert_eq!(desk.at(5000), None);
}

#[test]
fn a_border_changes_at_its_own_pace_and_every_colour_arrives_at_once_when_told() {
    let mut desk = looked();
    let slower = Pace::Curve {
        ms: 200,
        ease: [333, 333, 667, 667],
    };
    desk.laid.paces.insert(Animation::BorderColor, slower);
    desk.laid.keyboard = None;
    desk.lays();
    desk.at(1000);
    desk.at(1050);
    let seen = desk.motions.tinted(W1).unwrap();
    assert!((seen.light - 0.8).abs() < 0.01);
    assert!((seen.border.unwrap()[0][0] - 0.75).abs() < 0.01);
    desk.at(1150);
    let seen = desk.motions.tinted(W1).unwrap();
    assert!((seen.light - 0.6).abs() < 0.01);
    assert!((seen.border.unwrap()[0][0] - 0.25).abs() < 0.01);
    desk.laid.keyboard = Some(W1);
    desk.lays();
    desk.at(1160);
    assert!(desk.motions.moving());
    desk.motions.arrive();
    assert_eq!(desk.motions.tinted(W1), None);
}

#[test]
fn a_glide_ends_when_moves_are_switched_off_and_a_window_that_grows_goes_on() {
    for waits in [false, true] {
        for fades in [false, true] {
            let mut desk = desk(LINE);
            if fades {
                desk.laid.paces.insert(Animation::Fade, LINE);
            }
            desk.moves(110, 220);
            desk.at(1000);
            desk.at(1050);
            assert!(desk.seen().is_some());
            desk.laid.paces.remove(&Animation::Move);
            desk.lays();
            desk.follows(waits, false);
            assert_eq!(desk.seen(), None, "{waits} {fades}");
            assert!(!desk.motions.moving());
        }

        let mut grows = opening(Style::Pop(80));
        grows.opens(1000, 200);
        grows.at(1050);
        grows.laid.paces.remove(&Animation::Move);
        grows.lays();
        grows.follows(waits, false);
        let (come, seen) = grows.come();
        assert!(come.is_some() && seen.is_some(), "{waits}");
        grows.laid.opens = Style::Fade;
        grows.lays();
        grows.follows(waits, false);
        let (come, seen) = grows.come();
        assert!((come.unwrap() - 0.5).abs() < 0.01 && seen.is_none());
        grows.laid.paces.clear();
        grows.lays();
        grows.follows(waits, false);
        assert_eq!(grows.come(), (None, None));
    }
}

#[test]
fn a_window_that_waits_for_its_app_stops_growing_when_its_style_becomes_a_fade() {
    let mut desk = opening(Style::Pop(80));
    desk.opens(1000, 200);
    desk.at(1050);
    desk.laid.opens = Style::Fade;
    desk.lays();
    desk.follows(true, false);
    let (come, seen) = desk.come();
    assert!((come.unwrap() - 0.5).abs() < 0.01 && seen.is_none());
}

#[test]
fn a_window_that_opens_is_there_at_once_when_windows_jump_while_fades_go_on() {
    for style in [Style::Pop(80), Style::Fade] {
        for waits in [false, true] {
            let mut desk = opening(style);
            desk.laid.paces.insert(Animation::Fade, LINE);
            desk.opens(1000, 200);
            desk.at(1050);
            desk.looks(W2).dimming = 40;
            desk.lays();
            desk.at(1050);
            desk.now = 1075;
            desk.follows(waits, true);
            let tinted = desk.motions.tinted(W2).unwrap();
            assert!((tinted.come - 1.0).abs() < 1e-9);
            assert!((tinted.light - 0.9).abs() < 0.01, "{tinted:?}");
            assert_eq!(desk.come().1, None);
        }
    }
}

#[test]
fn a_window_that_jumps_by_itself_while_it_opens_does_not_turn_clear_again() {
    let whole = (Point { x: 0, y: 0 }, size(1000, 800));
    let away = (Point { x: 5000, y: 0 }, size(200, 100));
    for (at, size) in [whole, away] {
        for moves in [false, true] {
            let mut desk = opening(Style::Fade);
            if !moves {
                desk.laid.paces.remove(&Animation::Move);
            }
            desk.opens(1000, 200);
            desk.at(1020);
            assert!((desk.come().0.unwrap() - 0.2).abs() < 0.01);
            let stood = (desk.laid.at[&W2], desk.laid.size[&W2]);
            for (ms, (at, size)) in [(1020, (at, size)), (1040, stood)] {
                desk.laid.at.insert(W2, at);
                desk.laid.size.insert(W2, size);
                desk.windows.sized(W2, Some(size)).unwrap();
                desk.lays();
                desk.at(ms);
                assert_eq!(desk.motions.tinted(W2), None, "{at:?} {moves}");
            }
        }
    }
}

#[test]
fn one_kind_that_is_switched_off_halfway_ends_while_the_other_goes_on() {
    let mut desk = looked();
    desk.laid.keyboard = None;
    desk.lays();
    desk.at(1000);
    desk.at(1050);
    desk.laid.paces.remove(&Animation::Fade);
    desk.lays();
    desk.at(1050);
    let seen = desk.motions.tinted(W1).unwrap();
    assert!((seen.light - 0.6).abs() < 1e-9 && seen.glow == 0.0);
    assert!((seen.border.unwrap()[0][0] - 0.5).abs() < 0.01);
    desk.laid.paces.remove(&Animation::BorderColor);
    desk.lays();
    desk.at(1050);
    assert_eq!(desk.motions.tinted(W1), None);
}

#[test]
fn a_colour_on_its_way_is_never_brighter_than_its_transparency_lets_it_be() {
    let mut desk = looked();
    let far = Pace::Curve {
        ms: 100,
        ease: [0, 2000, 1000, 2000],
    };
    desk.laid.paces.insert(Animation::BorderColor, far);
    let mut held = 0;
    for (ms, keyboard) in [(1000, None), (3000, Some(W1))] {
        desk.laid.keyboard = keyboard;
        desk.lays();
        for after in 0..100 {
            desk.at(ms + after);
            let Some(ends) = desk.motions.tinted(W1).and_then(|seen| seen.border) else {
                continue;
            };
            for [red, green, blue, alpha] in ends {
                assert!((0.0..=1.0).contains(&alpha));
                let channels = [red, green, blue];
                assert!(channels.iter().all(|one| (0.0..=alpha).contains(one)));
                held += usize::from(alpha < 1.0 && channels.contains(&alpha));
            }
        }
    }
    assert!(held > 0);
}

#[test]
fn a_share_held_at_its_bound_turns_back_from_that_bound() {
    let mut desk = looked();
    let opacity = Opacity {
        focused: 100,
        other: 10,
    };
    desk.looks(W1).opacity = opacity;
    desk.laid.keyboard = None;
    desk.lays();
    desk.at(1000);
    desk.at(1500);
    let far = Pace::Curve {
        ms: 100,
        ease: [0, 2000, 1000, 2000],
    };
    desk.laid.paces.insert(Animation::Fade, far);
    desk.laid.keyboard = Some(W1);
    desk.lays();
    desk.at(2000);
    desk.at(2050);
    assert_eq!(desk.motions.tinted(W1).unwrap().opacity, 1.0);
    desk.laid.paces.insert(Animation::Fade, LINE);
    desk.laid.keyboard = None;
    desk.lays();
    desk.at(2050);
    desk.at(2075);
    let seen = desk.motions.tinted(W1).unwrap();
    assert!((seen.opacity - 0.775).abs() < 0.005, "{seen:?}");
}

#[test]
fn a_slow_fade_does_not_take_over_the_speed_of_a_fast_one() {
    let spring = |ms| Pace::Spring { ms, bounce: 0 };
    let mut desk = looked();
    let opacity = Opacity {
        focused: 100,
        other: 10,
    };
    desk.looks(W1).opacity = opacity;
    desk.laid.paces.insert(Animation::Fade, spring(100));
    desk.laid.keyboard = None;
    desk.lays();
    desk.at(1000);
    desk.at(1016);
    let before = desk.motions.tinted(W1).unwrap().opacity;
    assert!((before - 0.7604).abs() < 0.001, "{before}");
    desk.laid.paces.insert(Animation::Fade, spring(2000));
    desk.laid.keyboard = Some(W1);
    desk.lays();
    let mut last = before;
    for ms in 1016..5000 {
        desk.at(ms);
        let seen = desk.motions.tinted(W1).map_or(1.0, |seen| seen.opacity);
        assert!(seen >= last - 1e-9, "{ms} {seen}");
        if ms == 1116 {
            assert!((seen - 0.77).abs() < 0.01, "{seen}");
        }
        last = seen;
    }
    assert!((last - 1.0).abs() < 1e-9);
}

#[test]
fn a_glow_changes_its_strength_slowly_and_none_of_it_moves_nothing() {
    let mut desk = looked();
    desk.looks(W1).glow = glow(0x33);
    desk.lays();
    desk.at(1000);
    desk.at(1050);
    let seen = desk.motions.tinted(W1).unwrap();
    assert!((seen.glow - 0.6).abs() < 0.01, "{seen:?}");
    desk.at(1100);
    desk.looks(W1).glow = Halo::default();
    desk.lays();
    desk.at(1200);
    desk.at(1250);
    let seen = desk.motions.tinted(W1).unwrap();
    assert!((seen.glow - 0.1).abs() < 0.01, "{seen:?}");
    assert_eq!(seen.halo, Some(glow(0x33)));

    let mut plain = desk;
    plain.laid.looks.clear();
    plain.lays();
    plain.at(2000);
    plain.at(2500);
    plain.laid.keyboard = None;
    plain.lays();
    plain.at(3000);
    assert_eq!(plain.motions.tinted(W1), None);
    assert!(!plain.motions.moving());
}

const W3: WindowId = WindowId(3);

fn closing(style: Style) -> Desk {
    let mut desk = desk(LINE);
    desk.laid.paces.insert(Animation::Close, LINE);
    desk.laid.closes = style;
    desk.windows.open(W2).unwrap();
    desk.windows.sized(W2, Some(size(200, 100))).unwrap();
    desk.shows(200);
    desk.at(10);
    desk
}

impl Desk {
    fn left(&self) -> Vec<Closing> {
        self.motions.closing(&self.windows, &self.windows.drawn())
    }

    fn adds(&mut self, id: WindowId, x: i32) {
        self.windows.open(id).unwrap();
        self.windows.sized(id, Some(size(100, 100))).unwrap();
        self.laid.stack.push(id);
        self.laid.at.insert(id, Point { x, y: 0 });
        self.laid.size.insert(id, size(100, 100));
        self.lays();
    }
}

#[test]
fn a_closed_window_shrinks_to_its_middle_while_it_turns_clear() {
    let mut desk = closing(Style::Pop(80));
    assert!(desk.left().is_empty() && !desk.motions.moving());
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    let [start] = desk.left()[..] else { panic!() };
    assert_eq!((start.id, start.before), (W2, 1));
    assert!((start.tints.come - 1.0).abs() < 0.01);
    assert!(near(start.frame, frame(200.0, 100.0, 200.0, 100.0)));
    assert!(desk.motions.moving());
    desk.at(1050);
    let [half] = desk.left()[..] else { panic!() };
    assert!((half.tints.come - 0.5).abs() < 0.01);
    assert!(near(half.frame, frame(210.0, 105.0, 180.0, 90.0)));
    desk.at(1100);
    assert!(desk.left().is_empty() && !desk.motions.moving());
}

#[test]
fn a_kept_window_closes_slowly_only_where_it_is_seen_whatever_goes_on_beside_it() {
    let mut desk = closing(Style::Pop(80));
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    let beyond = Point { x: 900, y: 50 };
    desk.laid.at.insert(W2, beyond);
    desk.laid.only_on.insert(W2, PlaceId(1));
    desk.adds(W3, 1050);
    desk.at(100);
    let mut away = desk.clone();
    away.laid.at.insert(W2, Point { x: 1100, ..beyond });
    away.lays();
    away.at(200);
    away.at(400);
    away.windows.close(W2).unwrap();
    away.at(1000);
    assert!(away.left().is_empty());
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    let [left] = desk.left()[..] else { panic!() };
    assert_eq!((left.id, left.only_on), (W2, Some(PlaceId(1))));
    desk.laid.hidden.insert(W3);
    desk.lays();
    desk.at(1010);
    assert_eq!(desk.left().len(), 1);
}

#[test]
fn a_closed_window_that_only_fades_stays_at_its_place() {
    let mut desk = closing(Style::Fade);
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    desk.at(1050);
    let [half] = desk.left()[..] else { panic!() };
    assert!((half.tints.come - 0.5).abs() < 0.01);
    assert_eq!(half.frame, frame(200.0, 100.0, 200.0, 100.0));
}

#[test]
fn a_closed_window_goes_on_from_what_is_seen_and_never_comes_back() {
    let mut desk = closing(Style::Pop(50));
    desk.laid.paces.insert(Animation::Open, LINE);
    desk.laid.opens = Style::Pop(50);
    desk.adds(W3, 500);
    desk.at(1000);
    desk.at(1050);
    desk.windows.close(W3).unwrap();
    desk.at(1050);
    let [start] = desk.left()[..] else { panic!() };
    assert!((start.tints.come - 0.5).abs() < 0.01);
    assert!(near(start.frame, frame(512.5, 12.5, 75.0, 75.0)));
    let past = Pace::Curve {
        ms: 100,
        ease: [300, 2000, 600, 500],
    };
    let mut desk = closing(Style::Fade);
    desk.laid.paces.insert(Animation::Close, past);
    desk.lays();
    desk.at(20);
    desk.windows.close(W2).unwrap();
    let mut gone = false;
    for ms in 0..100 {
        desk.at(1000 + ms);
        gone |= desk.left().is_empty();
        assert_eq!(desk.left().is_empty(), gone, "{ms}");
    }
    assert!(gone);
}

#[test]
fn a_closed_window_is_gone_from_its_first_clear_moment_however_few_frames_there_are() {
    let mut paces = vec![SPRING, LINE];
    paces.extend([1, 20, 50].map(|bounce| Pace::Spring { ms: 100, bounce }));
    for (first, second) in [(2000, 500), (1600, 1000), (-800, 2000), (400, 1800)] {
        paces.extend(
            [(300, 600), (0, 1000), (1000, 0)].map(|(near, far)| Pace::Curve {
                ms: 100,
                ease: [near, first, far, second],
            }),
        );
    }
    let mut early = 0;
    for pace in paces {
        let mut desk = closing(Style::Fade);
        desk.laid.paces.insert(Animation::Close, pace);
        desk.lays();
        desk.at(20);
        desk.windows.close(W2).unwrap();
        desk.at(1000);
        let [left] = &desk.motions.left[..] else {
            panic!()
        };
        let course = left.come.course.unwrap();
        let at = |us: u64| Moment(1_000_000 + us);
        let clear = |us: &u64| course.at(at(*us)).is_none_or(|([come], _)| come <= 0.0);
        let first = (1..2_000_000).find(clear).unwrap();
        early += u32::from(course.at(at(first)).is_some());
        for us in (1..200_000).step_by(37) {
            let gone = left.seen(at(us)).is_none();
            assert!(
                gone == (us >= first) || us.abs_diff(first) < 3,
                "{pace:?} {us}"
            );
        }
    }
    assert!(early > 6, "{early}");
}

#[test]
fn a_closed_window_whose_curve_only_touches_clear_ends_there() {
    let mut desk = closing(Style::Fade);
    let touches = Pace::Curve {
        ms: 512,
        ease: [0, 1400, 1000, 880],
    };
    desk.laid.paces.insert(Animation::Close, touches);
    desk.lays();
    desk.at(20);
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    desk.at(1349);
    assert_eq!(desk.left().len(), 1);
    desk.at(1432);
    assert!(desk.left().is_empty());
}

#[test]
fn a_window_without_a_picture_leaves_like_a_closed_one_and_ends_when_it_is_back() {
    let mut desk = closing(Style::Fade);
    desk.windows.sized(W2, None).unwrap();
    desk.at(1000);
    assert_eq!(desk.left().len(), 1);
    let mut other = Desk {
        windows: desk.windows.clone(),
        motions: desk.motions.clone(),
        laid: desk.laid.clone(),
        workspaces: desk.workspaces.clone(),
        ..desk
    };
    desk.windows.sized(W2, Some(size(200, 100))).unwrap();
    desk.at(1050);
    assert!(desk.left().is_empty());
    other.windows.sized(W2, Some(size(100, 100))).unwrap();
    other.laid.at.insert(W2, Point { x: 700, y: 600 });
    other.lays();
    other.at(1050);
    assert!(other.left().is_empty());
}

#[test]
fn a_hidden_window_leaves_nothing_and_takes_what_closed_under_it_along() {
    let mut desk = closing(Style::Fade);
    desk.laid.hidden.insert(W2);
    desk.lays();
    desk.at(1000);
    assert!(desk.left().is_empty());
    for x in [150, 600] {
        let mut desk = closing(Style::Fade);
        desk.adds(W3, x);
        desk.laid.at.insert(W3, Point { x, y: 50 });
        desk.lays();
        desk.at(20);
        desk.at(500);
        desk.windows.close(W3).unwrap();
        desk.at(1000);
        assert_eq!(desk.left().len(), 1);
        let mut shown = Desk {
            windows: desk.windows.clone(),
            motions: desk.motions.clone(),
            laid: desk.laid.clone(),
            workspaces: desk.workspaces.clone(),
            ..desk
        };
        desk.laid.hidden.insert(W2);
        desk.lays();
        desk.at(1010);
        assert_eq!(desk.left().is_empty(), x == 150);
        shown.laid.hidden.insert(W1);
        shown.lays();
        shown.at(1010);
        assert_eq!(shown.left().len(), 1);
        shown.laid.hidden.clear();
        shown.laid.at.insert(W1, Point { x, y: 0 });
        shown.lays();
        shown.at(1020);
        assert!(shown.left().is_empty());
    }
}

#[test]
fn nothing_closes_slowly_from_a_whole_screen_or_when_windows_jump_or_it_is_off() {
    let at_once = |change: &dyn Fn(&mut Desk)| {
        let mut desk = closing(Style::Fade);
        change(&mut desk);
        desk.windows.close(W2).unwrap();
        desk.at(1000);
        desk.left().is_empty()
    };
    assert!(!at_once(&|_| {}));
    assert!(at_once(&|desk| {
        desk.windows.sized(W2, Some(size(1000, 800))).unwrap();
        desk.laid.at.insert(W2, Point { x: 0, y: 0 });
        desk.lays();
        desk.at(500);
    }));
    assert!(at_once(&|desk| {
        desk.laid.paces.remove(&Animation::Close);
        desk.lays();
    }));
    let halfway = |change: &dyn Fn(&mut Desk)| {
        let mut desk = closing(Style::Fade);
        desk.windows.close(W2).unwrap();
        desk.at(1000);
        change(&mut desk);
        desk.left().len()
    };
    assert_eq!(halfway(&|desk| desk.follows(false, false)), 1);
    assert_eq!(halfway(&|desk| desk.follows(false, true)), 0);
    assert_eq!(halfway(&|desk| desk.motions.arrive()), 0);
    assert_eq!(halfway(&|desk| desk.motions.stop()), 0);
    let off = |desk: &mut Desk| {
        desk.laid.paces.remove(&Animation::Close);
        desk.lays();
        desk.follows(false, false);
    };
    assert_eq!(halfway(&off), 0);
    let moved = |desk: &mut Desk| {
        desk.windows.screens(&[screen(1, 50)]);
        desk.follows(false, false);
    };
    assert_eq!(halfway(&moved), 0);
}

#[test]
fn closed_windows_lie_where_they_lay_also_over_and_under_each_other() {
    let mut desk = closing(Style::Fade);
    desk.adds(W3, 500);
    desk.at(20);
    let places = |desk: &Desk| -> Vec<(u64, usize)> {
        desk.left()
            .iter()
            .map(|one| (one.id.0, one.before))
            .collect()
    };
    let mut other = Desk {
        windows: desk.windows.clone(),
        motions: desk.motions.clone(),
        laid: desk.laid.clone(),
        workspaces: desk.workspaces.clone(),
        ..desk
    };
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    assert_eq!(places(&desk), [(2, 1)]);
    desk.windows.close(W1).unwrap();
    desk.at(1010);
    assert_eq!(places(&desk), [(1, 0), (2, 0)]);
    desk.windows.close(W3).unwrap();
    desk.at(1020);
    assert_eq!(places(&desk), [(1, 0), (2, 0), (3, 0)]);
    other.windows.close(W3).unwrap();
    other.at(1000);
    assert_eq!(places(&other), [(3, 2)]);
    other.windows.close(W1).unwrap();
    other.windows.close(W2).unwrap();
    other.at(1010);
    assert_eq!(places(&other), [(1, 0), (2, 0), (3, 0)]);
}

#[test]
fn closed_windows_keep_their_order_when_those_that_stay_are_stacked_anew() {
    let mut desk = closing(Style::Fade);
    desk.adds(W3, 500);
    desk.at(20);
    let order = |desk: &Desk| -> Vec<u64> { desk.left().iter().map(|one| one.id.0).collect() };
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    desk.laid.stack = vec![W3, W1];
    desk.lays();
    desk.at(1010);
    desk.windows.close(W3).unwrap();
    desk.at(1020);
    assert_eq!(order(&desk), [3, 2]);
    desk.windows.close(W1).unwrap();
    desk.at(1030);
    assert_eq!(order(&desk), [3, 1, 2]);
}

#[test]
fn the_oldest_closed_windows_give_way_in_whatever_order_they_lie() {
    let many = || {
        let mut desk = closing(Style::Fade);
        for id in 10..30 {
            desk.adds(WindowId(id), 300);
        }
        desk.at(20);
        desk
    };
    let left = |desk: &Desk| -> Vec<u64> { desk.left().iter().map(|one| one.id.0).collect() };
    for apart in [0, 1] {
        let mut desk = many();
        for id in (10..30).rev() {
            desk.windows.close(WindowId(id)).unwrap();
            desk.at(30 + apart * (30 - id));
        }
        assert_eq!(left(&desk), (10..26).collect::<Vec<u64>>());
    }
    let mut desk = many();
    for id in 10..30 {
        desk.windows.close(WindowId(id)).unwrap();
    }
    desk.at(30);
    assert_eq!(left(&desk), (14..30).collect::<Vec<u64>>());
}

#[test]
fn a_closed_window_lies_over_the_wallpaper_and_under_the_bar() {
    let mut desk = desk(LINE);
    desk.laid.paces.insert(Animation::Close, LINE);
    for (id, layer) in [(1, Layer::Background), (2, Layer::Top)] {
        let id = crate::panels::PanelId(id);
        let wish = crate::panels::PanelWish {
            layer,
            size: size(1000, 30),
            ..Default::default()
        };
        desk.windows.open_panel(id, Some(PlaceId(1)), None).unwrap();
        desk.windows
            .panel_committed(id, wish, Some(size(1000, 30)))
            .unwrap();
    }
    desk.lays();
    desk.at(10);
    assert_eq!(desk.windows.drawn().len(), 3);
    desk.windows.close(W1).unwrap();
    desk.at(1000);
    assert_eq!(desk.left()[0].before, 1);
    assert_eq!(desk.windows.drawn().len(), 2);
}

#[test]
fn only_the_newest_closed_windows_are_kept_and_those_hidden_from_capture_are_known() {
    let mut desk = closing(Style::Fade);
    for id in 10..30 {
        desk.adds(WindowId(id), 300);
    }
    desk.laid.unseen.insert(WindowId(29));
    desk.lays();
    desk.at(20);
    for id in 10..29 {
        desk.windows.close(WindowId(id)).unwrap();
        desk.at(30);
    }
    let leaves = |id| desk.motions.leaves(id).is_some();
    assert!(leaves(WindowId(28)) && !leaves(W1));
    let left: Vec<u64> = desk.left().iter().map(|one| one.id.0).collect();
    assert_eq!(left, (13..29).collect::<Vec<u64>>());
    assert!(!desk.motions.shows_unseen());
    desk.windows.close(WindowId(29)).unwrap();
    assert!(!desk.windows.shows_unseen());
    desk.at(40);
    assert!(desk.motions.shows_unseen());
    assert!(desk.motions.keeps(WindowId(29)) && desk.motions.keeps(W1));
    assert!(!desk.motions.keeps(WindowId(10)));
    desk.at(200);
    assert!(!desk.motions.shows_unseen() && !desk.motions.keeps(WindowId(29)));
}

#[test]
fn a_closed_window_that_nobody_can_draw_hides_nothing_from_capture() {
    let mut desk = closing(Style::Fade);
    desk.laid.unseen.insert(W2);
    desk.lays();
    desk.at(20);
    desk.windows.close(W2).unwrap();
    desk.at(1000);
    assert!(desk.motions.closes() && desk.motions.shows_unseen());
    desk.motions.closes_only(|id| id == W2);
    assert_eq!(desk.left().len(), 1);
    desk.motions.closes_only(|id| id != W2);
    assert!(!desk.motions.closes() && !desk.motions.shows_unseen());
}

#[test]
fn a_closed_window_keeps_the_colours_it_had_on_the_way_when_it_closed() {
    for looks in [false, true] {
        let mut desk = closing(Style::Fade);
        desk.laid.paces.insert(Animation::Fade, LINE);
        desk.looks(W2).opacity = Opacity {
            focused: 100,
            other: 100,
        };
        desk.lays();
        desk.at(500);
        desk.looks(W2).opacity = Opacity {
            focused: 0,
            other: 0,
        };
        desk.lays();
        desk.at(1000);
        if looks {
            desk.at(1049);
        }
        desk.windows.close(W2).unwrap();
        desk.at(1050);
        desk.at(1100);
        let [half] = desk.left()[..] else { panic!() };
        assert!((half.tints.opacity - 0.5).abs() < 0.01, "{half:?}");
        assert!((half.tints.come - 0.5).abs() < 0.01, "{half:?}");
    }
}
