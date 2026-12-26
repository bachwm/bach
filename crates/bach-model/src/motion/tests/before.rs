use super::*;

impl Desk {
    fn outgrown(&self) -> Option<Outgrown> {
        self.motions.outgrown().next()
    }

    fn keeps(&mut self) -> Outgrown {
        let outgrown = self.outgrown().expect("an old picture to keep");
        self.motions.kept(outgrown, true);
        outgrown
    }

    fn old(&self) -> Option<Old> {
        let drawn = self.windows.drawn();
        let one = drawn.iter().find(|one| one.part == Part::Window(W1))?;
        self.motions.carried(W1, one.at, one.size)?.before
    }

    fn grown(&self) -> Option<(f64, f64)> {
        let (at, size) = (Point { x: 0, y: 0 }, size(10, 10));
        let carried = self.motions.carried(WindowId(2), at, size)?;
        let exact = |at: f64| (at * 1000.0).round() / 1000.0;
        Some((exact(carried.grows?), exact(carried.to.width)))
    }
}

fn old(width: u32, height: u32, fresh: f64) -> Option<Old> {
    let size = size(width, height);
    Some(Old { size, fresh })
}

fn resizing() -> (Desk, Outgrown) {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    let kept = desk.keeps();
    desk.answers(300, 80);
    desk.follows(true, false);
    (desk, kept)
}

#[test]
fn the_old_picture_is_shown_alone_until_the_round_and_gives_way_in_half_the_time() {
    let (mut desk, kept) = resizing();
    assert_eq!(kept.size, size(100, 80));
    assert_eq!(desk.outgrown(), None);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.now = 1100;
    desk.follows(true, false);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.lays();
    desk.at(1200);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.at(1225);
    assert_eq!(desk.old(), old(100, 80, 0.5));
    desk.at(1260);
    assert_eq!(desk.old(), old(100, 80, 1.0));
    assert_eq!(desk.motions.before(W1), Some(kept.number));
    assert_eq!(desk.at(1300), None);
    desk.at(1301);
    assert_eq!(desk.motions.before(W1), None);
}

#[test]
fn an_old_picture_that_could_not_be_kept_is_neither_shown_nor_asked_for_again() {
    let mut desk = desk(LINE);
    desk.asks(300, 80);
    let outgrown = desk.outgrown().unwrap();
    desk.motions.kept(outgrown, false);
    assert_eq!((desk.outgrown(), desk.motions.before(W1)), (None, None));
    desk.answers(300, 80);
    desk.follows(true, false);
    assert!(desk.seen().is_some());
    assert_eq!(desk.old(), None);
}

#[test]
fn a_window_resized_on_its_way_keeps_all_that_is_seen_and_fades_from_that() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(50, 100);
    let first = desk.keeps();
    desk.answers(50, 100);
    desk.lays();
    desk.at(1010);
    desk.at(1035);
    assert_eq!(desk.old(), old(100, 80, 0.5));
    desk.asks(60, 40);
    let second = desk.outgrown().unwrap();
    assert_eq!((second.size, second.shows), (size(100, 100), size(50, 100)));
    assert!(second.mixed && !first.mixed);
    assert_eq!(desk.motions.before(W1), Some(first.number));
    assert_eq!(desk.old(), old(100, 80, 0.5));
    desk.motions.kept(second, true);
    assert_eq!(desk.motions.before(W1), Some(second.number));
    desk.asks(100, 100);
    assert_eq!(desk.outgrown(), None);
    desk.answers(100, 100);
    desk.now = 1080;
    desk.follows(true, false);
    assert_eq!(desk.old(), old(100, 100, 0.0));
    desk.lays();
    desk.at(1090);
    assert_eq!(desk.old(), old(100, 100, 0.0));
    desk.at(1115);
    assert_eq!(desk.old(), old(100, 100, 0.5));
}

#[test]
fn a_window_whose_look_cannot_be_kept_on_its_way_goes_on_with_its_first_old_picture() {
    let (mut desk, first) = resizing();
    desk.lays();
    desk.at(1010);
    desk.at(1035);
    desk.asks(200, 80);
    let second = desk.outgrown().unwrap();
    desk.motions.kept(second, false);
    assert_eq!(desk.outgrown(), None);
    assert_eq!(desk.motions.before(W1), Some(first.number));
    assert_eq!(desk.old(), old(100, 80, 0.5));
}

#[test]
fn an_old_picture_is_wanted_for_a_second_and_only_while_windows_glide() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    desk.at(1999);
    assert!(desk.outgrown().is_some());
    desk.at(2000);
    assert_eq!(desk.outgrown(), None);
    desk.answers(300, 80);
    desk.at(2001);
    assert!(desk.seen().is_some());
    assert_eq!(desk.old(), None);

    desk.at(3000);
    desk.laid.paces = BTreeMap::from([(Animation::Fade, LINE)]);
    desk.lays();
    desk.at(3001);
    desk.asks(100, 80);
    assert_eq!(desk.outgrown(), None);
}

#[test]
fn an_old_picture_is_not_shown_to_an_app_that_answers_much_later() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    desk.keeps();
    desk.lays();
    desk.at(1999);
    assert!(desk.motions.before(W1).is_some());
    desk.at(2000);
    assert_eq!(desk.motions.before(W1), None);
}

fn opening() -> Desk {
    let mut desk = desk(LINE);
    desk.laid.paces.insert(Animation::Open, LINE);
    desk.laid.opens = Style::Pop(50);
    desk.lays();
    desk.at(0);
    desk.windows.open(WindowId(2)).unwrap();
    let laid = &mut desk.laid;
    laid.stack.push(WindowId(2));
    laid.at.insert(WindowId(2), Point { x: 300, y: 20 });
    desk.windows
        .sized(WindowId(2), Some(size(200, 100)))
        .unwrap();
    desk.lays();
    desk.at(1000);
    desk
}

#[test]
fn a_window_is_scaled_as_a_whole_only_while_it_opens() {
    let mut desk = opening();
    desk.at(1050);
    assert_eq!(desk.grown(), Some((0.75, 150.0)));
    desk.at(1101);
    assert_eq!(desk.grown(), None);
}

#[test]
fn a_window_that_takes_its_size_unasked_and_one_that_is_gone_have_no_old_picture() {
    let (mut desk, _) = resizing();
    desk.lays();
    desk.at(1010);
    desk.at(1200);
    desk.draws(200, 80);
    desk.at(1210);
    assert_eq!((desk.outgrown(), desk.old()), (None, None));
    desk.asks(100, 80);
    desk.keeps();
    desk.windows.close(W1).unwrap();
    desk.at(1220);
    assert_eq!((desk.outgrown(), desk.motions.before(W1)), (None, None));
}

#[test]
fn a_window_moved_while_it_grows_open_goes_on_growing_from_what_is_seen() {
    let mut desk = opening();
    desk.at(1050);
    assert_eq!(desk.grown(), Some((0.75, 150.0)));
    desk.laid.at.insert(WindowId(2), Point { x: 100, y: 20 });
    desk.lays();
    desk.at(1050);
    assert_eq!(desk.grown(), Some((0.75, 150.0)));
    desk.at(1100);
    assert_eq!(desk.grown(), Some((0.875, 175.0)));
    desk.at(1151);
    assert_eq!(desk.grown(), None);
}

#[test]
fn an_app_that_picks_its_own_size_in_a_round_that_moves_it_shows_no_old_picture() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    desk.keeps();
    desk.answers(100, 80);
    desk.draws(200, 80);
    desk.moves(110, 20);
    let start = desk.at(1000).unwrap();
    assert!(near(start, frame(10.0, 20.0, 200.0, 80.0)), "{start:?}");
    assert_eq!((desk.old(), desk.motions.before(W1)), (None, None));
}

#[test]
fn an_old_picture_goes_with_its_motion_although_a_later_size_is_unanswered() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    let first = desk.serial;
    desk.keeps();
    desk.lays();
    desk.asks(200, 80);
    desk.keeps();
    desk.lays();
    desk.at(1010);
    desk.answers_the(first, 300, 80);
    desk.at(1020);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.at(1070);
    assert!(desk.motions.before(W1).is_some());
    desk.at(1121);
    assert_eq!((desk.seen(), desk.motions.before(W1)), (None, None));
    desk.answers(200, 80);
    let start = desk.at(1130).unwrap();
    assert!(near(start, frame(10.0, 20.0, 300.0, 80.0)), "{start:?}");
    assert_eq!(desk.old(), None);
}

#[test]
fn no_old_picture_is_wanted_while_windows_jump() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.follows(false, true);
    desk.asks(300, 80);
    assert_eq!(desk.outgrown(), None);
    desk.answers(300, 80);
    desk.follows(false, true);
    desk.lays();
    desk.at(1010);
    desk.asks(100, 80);
    assert!(desk.outgrown().is_some());
}

#[test]
fn an_answer_that_comes_right_after_a_second_glides_without_an_old_picture() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    desk.keeps();
    desk.lays();
    desk.at(1999);
    assert!(desk.motions.before(W1).is_some());
    desk.now = 2001;
    desk.answers(300, 80);
    let start = desk.at(2001).unwrap();
    assert!(near(start, frame(10.0, 20.0, 100.0, 80.0)), "{start:?}");
    assert_eq!((desk.old(), desk.motions.before(W1)), (None, None));
}

#[test]
fn a_window_asked_again_after_its_round_was_shown_keeps_what_it_shows_by_then() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    let first = desk.keeps();
    desk.lays();
    desk.at(1300);
    desk.asks(200, 80);
    let second = desk.keeps();
    assert!(second.number != first.number && !second.mixed);
    assert_eq!(second.size, size(100, 80));
    assert_eq!(desk.motions.before(W1), Some(second.number));
    desk.at(2100);
    assert_eq!(desk.motions.before(W1), Some(second.number));
    desk.answers(200, 80);
    desk.follows(true, false);
    assert_eq!(desk.old(), old(100, 80, 0.0));
}

#[test]
fn a_prompt_answer_whose_round_is_shown_late_still_fades_from_its_old_picture() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    desk.keeps();
    desk.now = 1150;
    desk.answers(300, 80);
    for ms in [1150, 1900, 2050] {
        desk.now = ms;
        desk.follows(true, false);
        assert_eq!(desk.old(), old(100, 80, 0.0), "{ms}");
    }
    desk.lays();
    desk.at(2060);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.at(2085);
    assert_eq!(desk.old(), old(100, 80, 0.5));
}

#[test]
fn what_was_seen_on_the_way_stays_after_the_motion_until_the_next_round() {
    let (mut desk, _) = resizing();
    desk.lays();
    desk.at(1010);
    desk.at(1035);
    desk.asks(200, 80);
    let second = desk.keeps();
    assert!(second.mixed);
    for ms in [1100, 1200, 1900] {
        desk.at(ms);
        assert_eq!(desk.old(), old(300, 80, 0.0), "{ms}");
        assert!(desk.motions.moving(), "{ms}");
    }
    let mut late = desk.clone();
    late.at(2036);
    assert_eq!((late.old(), late.motions.moving()), (None, false));
    desk.answers(200, 80);
    desk.follows(true, false);
    assert_eq!(desk.old(), old(300, 80, 0.0));
    desk.lays();
    desk.at(1910);
    assert_eq!(desk.old(), old(300, 80, 0.0));
    desk.at(1935);
    assert_eq!(desk.old(), old(300, 80, 0.5));
}

#[test]
fn an_answer_is_measured_from_its_own_request_and_not_from_the_last_one() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    let first = desk.serial;
    desk.keeps();
    desk.lays();
    desk.at(1700);
    desk.asks(200, 80);
    desk.keeps();
    desk.lays();
    desk.at(2000);
    desk.now = 2100;
    desk.answers_the(first, 300, 80);
    let start = desk.at(2100).unwrap();
    assert!(near(start, frame(10.0, 20.0, 100.0, 80.0)), "{start:?}");
    assert_eq!((desk.old(), desk.motions.before(W1)), (None, None));
}

#[test]
fn what_was_seen_on_the_way_gives_way_to_the_live_window_once_its_round_is_shown_in_vain() {
    let (mut desk, _) = resizing();
    desk.lays();
    desk.at(1010);
    desk.at(1035);
    desk.asks(200, 80);
    let mixed = desk.keeps();
    desk.at(1200);
    assert_eq!(desk.old(), old(300, 80, 0.0));
    desk.lays();
    desk.at(1235);
    assert_eq!((desk.old(), desk.motions.moving()), (None, false));
    let live = desk.keeps();
    assert!(live.number != mixed.number && !live.mixed);
    assert_eq!(live.size, size(300, 80));
    desk.now = 1300;
    desk.answers(200, 80);
    desk.at(1300);
    assert_eq!(desk.old(), old(300, 80, 0.0));
}

#[test]
fn an_old_picture_may_be_stale_only_after_its_round_was_shown_in_vain() {
    let mut desk = desk(LINE);
    let stale = |desk: &Desk| desk.motions.may_be_stale().next();
    desk.at(1000);
    desk.asks(300, 80);
    assert_eq!(stale(&desk), None);
    let kept = desk.keeps();
    assert_eq!(stale(&desk), None);
    desk.lays();
    desk.at(1300);
    assert_eq!(stale(&desk), Some(kept));
    desk.answers(300, 80);
    assert_eq!(stale(&desk), Some(kept));
    desk.at(1310);
    assert_eq!(stale(&desk), None);
    assert_eq!(desk.old(), old(100, 80, 0.0));
}

#[test]
fn a_late_answer_on_the_way_does_not_take_over_the_fade_of_the_one_before() {
    let mut desk = desk(Pace::Curve {
        ms: 1000,
        ease: [0, 0, 1000, 1000],
    });
    desk.asks(300, 80);
    let first = desk.serial;
    desk.keeps();
    desk.lays();
    desk.at(300);
    desk.asks(200, 80);
    desk.keeps();
    desk.lays();
    desk.at(890);
    desk.now = 900;
    desk.answers_the(first, 300, 80);
    desk.at(900);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.at(1300);
    assert!(desk.old().is_some());
    desk.now = 1350;
    desk.answers(200, 80);
    assert!(desk.at(1350).is_some());
    assert_eq!((desk.old(), desk.motions.before(W1)), (None, None));
}

#[test]
fn an_old_picture_stands_alone_from_the_request_until_its_round_is_shown() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    assert_eq!(desk.old(), None);
    desk.keeps();
    desk.at(1100);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    assert!(desk.motions.moving());
    desk.lays();
    desk.at(1200);
    assert_eq!((desk.old(), desk.motions.moving()), (None, false));
}

#[test]
fn a_window_asked_again_after_a_round_without_an_old_picture_has_a_second_of_its_own() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    let first = desk.outgrown().unwrap();
    desk.motions.lost(first);
    desk.lays();
    desk.at(1500);
    desk.asks(200, 80);
    let second = desk.keeps();
    assert_ne!(second.number, first.number);
    desk.at(2400);
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.now = 2450;
    desk.answers(200, 80);
    desk.at(2450);
    assert_eq!(desk.old(), old(100, 80, 0.0));
}

#[test]
fn an_old_picture_that_serves_a_second_request_waits_a_second_from_that() {
    let mut desk = desk(LINE);
    desk.at(1000);
    desk.asks(300, 80);
    let first = desk.keeps();
    desk.at(1900);
    desk.asks(200, 80);
    desk.at(2800);
    assert_eq!(desk.motions.before(W1), Some(first.number));
    assert_eq!(desk.old(), old(100, 80, 0.0));
    desk.at(3000);
    assert_eq!(desk.motions.before(W1), None);
}

#[test]
fn a_picture_of_the_way_that_comes_after_its_round_does_not_take_over() {
    let mut desk = desk(Pace::Curve {
        ms: 1000,
        ease: [0, 0, 1000, 1000],
    });
    desk.asks(300, 80);
    desk.keeps();
    desk.answers(300, 80);
    desk.lays();
    desk.at(0);
    desk.at(300);
    desk.asks(200, 80);
    let mixed = desk.outgrown().unwrap();
    assert!(mixed.mixed);
    desk.lays();
    desk.at(400);
    assert_eq!(desk.outgrown(), None);
    desk.motions.kept(mixed, true);
    assert_eq!(desk.old().unwrap().size, size(100, 80));
    desk.at(1100);
    let live = desk.keeps();
    assert!(!live.mixed && live.number != mixed.number);
    assert_eq!((live.size, desk.old()), (size(300, 80), None));
    desk.now = 1200;
    desk.answers(200, 80);
    desk.at(1200);
    assert_eq!(desk.old(), old(300, 80, 0.0));
}
