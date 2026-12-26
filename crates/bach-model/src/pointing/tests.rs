use super::*;

const A: WindowId = WindowId(1);
const B: WindowId = WindowId(2);
const LEFT: PlaceId = PlaceId(1);
const RIGHT: PlaceId = PlaceId(2);

fn at(x: i64, y: i64) -> Position {
    Position {
        x: x * UNIT,
        y: y * UNIT,
    }
}

fn all(_: WindowId) -> bool {
    true
}

fn points(pointing: &mut Pointing, window: Option<WindowId>, by_hand: bool) -> bool {
    pointing.beneath(window, by_hand);
    pointing.over(window)
}

fn drags(pointing: &mut Pointing, from: Position, held: bool) {
    pointing.stage(true);
    assert_eq!(pointing.land(from, held), Some(Op::Started));
}

type Units = Option<(i32, i32)>;

fn told_of_drag(pointing: &mut Pointing) -> (Units, Units, bool) {
    let news = pointing.news_of_drag();
    (news.place, news.moved, news.released)
}

fn edges(top: bool, bottom: bool, left: bool, right: bool) -> Edges {
    Edges {
        top,
        bottom,
        left,
        right,
    }
}

#[test]
fn the_window_under_the_pointer_is_told_once_with_a_leave_before_the_next_enter() {
    let mut pointing = Pointing::new();
    assert!(!pointing.waits());
    assert!(pointing.over(Some(A)));
    assert_eq!(pointing.news(all).hover, [Hover::Entered(A)]);
    assert!(!pointing.waits());
    assert!(!pointing.over(Some(A)));
    assert!(pointing.over(Some(B)));
    assert_eq!(pointing.news(all).hover, [Hover::Left, Hover::Entered(B)]);
    assert!(pointing.over(None));
    assert_eq!(pointing.news(all).hover, [Hover::Left]);
    assert!(!pointing.waits());
    assert!(pointing.news(all).hover.is_empty());
}

#[test]
fn only_where_the_pointer_is_when_the_round_begins_is_told() {
    let mut pointing = Pointing::new();
    pointing.over(Some(A));
    pointing.news(all);
    pointing.over(Some(B));
    pointing.over(None);
    pointing.over(Some(A));
    assert!(!pointing.waits());
    assert_eq!(pointing.news(all), Pointed::default());
}

#[test]
fn a_window_the_window_manager_does_not_know_yet_is_not_entered_until_it_does() {
    let mut pointing = Pointing::new();
    pointing.over(Some(A));
    assert!(pointing.news(|_| false).hover.is_empty());
    assert!(!pointing.waits());
    assert!(pointing.news(|_| false).hover.is_empty());
    assert_eq!(pointing.news(all).hover, [Hover::Entered(A)]);
    assert!(pointing.news(all).hover.is_empty());
}

#[test]
fn a_window_told_before_the_pointer_went_over_one_not_known_yet_is_left() {
    let mut pointing = Pointing::new();
    pointing.over(Some(B));
    pointing.news(all);
    pointing.over(Some(A));
    assert_eq!(pointing.news(|window| window != A).hover, [Hover::Left]);
    assert!(!pointing.waits());
    pointing.over(Some(B));
    pointing.over(Some(A));
    assert!(!pointing.waits());
    assert_eq!(pointing.news(all).hover, [Hover::Entered(A)]);
}

#[test]
fn clicks_are_told_in_the_order_of_each_window_s_last_click() {
    let mut pointing = Pointing::new();
    pointing.interacted(B);
    pointing.interacted(A);
    assert_eq!(pointing.news(all).acts, [Act::Clicked(B), Act::Clicked(A)]);
    pointing.interacted(A);
    pointing.interacted(B);
    pointing.interacted(A);
    assert_eq!(pointing.broken(), None);
    assert_eq!(pointing.news(all).acts, [Act::Clicked(B), Act::Clicked(A)]);
}

#[test]
fn a_closed_window_is_left_without_a_word_and_its_news_go_with_it() {
    let mut pointing = Pointing::new();
    pointing.over(Some(A));
    pointing.news(all);
    pointing.interacted(A);
    pointing.requested(A, Request::Move);
    pointing.closed(A);
    assert!(!pointing.waits());
    assert_eq!(pointing.news(all), Pointed::default());
    pointing.over(Some(B));
    assert_eq!(pointing.news(all).hover, [Hover::Entered(B)]);
}

#[test]
fn clicks_and_requests_are_told_once_each_window_with_its_last_request() {
    let mut pointing = Pointing::new();
    assert!(pointing.interacted(A));
    pointing.interacted(A);
    pointing.interacted(B);
    pointing.requested(A, Request::Move);
    let corner = Request::Resize(edges(false, true, false, true));
    pointing.requested(A, corner);
    let news = pointing.news(all);
    assert_eq!(news.acts, [Act::Clicked(A), Act::Clicked(B)]);
    assert_eq!(news.requested, [(A, corner)]);
    assert_eq!(pointing.news(all), Pointed::default());
}

#[test]
fn a_lock_ends_a_request_that_was_not_told_yet() {
    let mut pointing = Pointing::new();
    pointing.requested(A, Request::Move);
    pointing.cancel();
    assert!(!pointing.waits());
    assert_eq!(pointing.news(all), Pointed::default());
}

#[test]
fn a_resize_with_no_edge_or_two_facing_edges_is_ignored() {
    let mut pointing = Pointing::new();
    for wrong in [
        edges(false, false, false, false),
        edges(true, true, false, false),
        edges(false, false, true, true),
    ] {
        assert!(!pointing.requested(A, Request::Resize(wrong)));
    }
    assert_eq!(pointing.broken(), None);
}

#[test]
fn at_most_so_many_windows_are_told_at_once() {
    let mut pointing = Pointing::new();
    for id in 0..=TOLD_AT_ONCE as u64 {
        pointing.interacted(WindowId(id));
        pointing.requested(WindowId(id), Request::Move);
    }
    assert_eq!(pointing.broken(), None);
    let news = pointing.news(all);
    assert_eq!(news.acts.len(), TOLD_AT_ONCE);
    assert_eq!(news.acts.first(), Some(&Act::Clicked(WindowId(1))));
    assert_eq!(
        news.acts.last(),
        Some(&Act::Clicked(WindowId(TOLD_AT_ONCE as u64)))
    );
    assert_eq!(news.requested.len(), TOLD_AT_ONCE);
    pointing.requested(WindowId(0), Request::Move);
    assert_eq!(pointing.news(all).requested.len(), 1);
}

#[test]
fn a_drag_starts_and_ends_only_when_its_manage_round_lands() {
    let mut pointing = Pointing::new();
    pointing.stage(true);
    assert!(!pointing.dragging());
    assert_eq!(pointing.land(at(10, 10), true), Some(Op::Started));
    assert!(pointing.dragging());
    pointing.stage(true);
    assert_eq!(pointing.land(at(50, 50), true), None);
    pointing.stage(true);
    pointing.stage(false);
    assert_eq!(pointing.land(at(50, 50), true), Some(Op::Ended));
    assert!(!pointing.dragging());
    pointing.stage(false);
    assert_eq!(pointing.land(at(50, 50), true), None);
    assert_eq!(pointing.land(at(50, 50), true), None);
}

#[test]
fn a_drag_tells_how_far_the_pointer_went_since_it_started_in_whole_units() {
    let mut pointing = Pointing::new();
    drags(&mut pointing, at(100, 100), true);
    pointing.news_of_drag();
    assert!(!pointing.waits());
    assert!(!pointing.moved(Position {
        x: 100 * UNIT + UNIT / 2,
        y: 100 * UNIT,
    }));
    pointing.moved(at(130, 90));
    pointing.moved(at(140, 80));
    assert_eq!(pointing.news_of_drag().moved, Some((40, -20)));
    assert!(!pointing.moved(at(140, 80)));
    pointing.moved(Position {
        x: 100 * UNIT - 1,
        y: 100 * UNIT,
    });
    assert_eq!(pointing.news_of_drag().moved, Some((-1, 0)));
}

#[test]
fn a_drag_tells_where_the_pointer_is_at_first_and_each_time_it_reaches_another_unit() {
    let mut pointing = Pointing::new();
    pointing.moved(at(5, 5));
    assert_eq!(told_of_drag(&mut pointing), (None, None, false));
    let half = |x: i64| Position {
        x: x * UNIT + UNIT / 2,
        y: 100 * UNIT,
    };
    drags(&mut pointing, half(100), true);
    assert!(pointing.waits());
    assert_eq!(told_of_drag(&mut pointing), (Some((100, 100)), None, false));
    assert!(pointing.moved(at(101, 100)));
    assert_eq!(
        told_of_drag(&mut pointing),
        (Some((101, 100)), Some((1, 0)), false)
    );
    assert!(!pointing.moved(half(101)));
    assert!(pointing.moved(at(-3, 100)));
    assert_eq!(pointing.news_of_drag().place, Some((-3, 100)));
    assert!(pointing.moved(half(-4)));
    assert_eq!(pointing.news_of_drag().place, Some((-4, 100)));
}

#[test]
fn the_place_less_the_way_of_a_drag_is_where_it_started_whatever_the_fractions() {
    let point = |x: i64, y: i64| Position {
        x: x * UNIT / 10,
        y: y * UNIT / 10,
    };
    for start in 0..10 {
        for hand in [-31, -7, -1, 1, 4, 9, 16] {
            for screen in [0, 3, 7, -12] {
                let from = point(1000 + start, -1000 - start);
                let mut pointing = Pointing::new();
                drags(&mut pointing, from, true);
                let (began, _, _) = told_of_drag(&mut pointing);
                pointing.moved(point(1000 + start + hand, -1000 - start - hand));
                let (place, way, _) = told_of_drag(&mut pointing);
                let (place, way) = (place.or(began).unwrap(), way.unwrap_or_default());
                assert_eq!(Some((place.0 - way.0, place.1 - way.1)), began);
                pointing.screens_carry(point(0, 0), point(screen, screen));
                assert_eq!(pointing.news_of_drag().moved, None);
                pointing.screens_carry(point(screen, screen), point(0, 0));
                assert_eq!(pointing.news_of_drag().moved, None);
                pointing.moved(from);
                let (back, none, _) = told_of_drag(&mut pointing);
                assert_eq!(back.or(Some(place)), began);
                assert_eq!(none.unwrap_or(way), (0, 0));
            }
        }
    }
}

#[test]
fn an_end_and_a_start_in_one_round_make_a_new_drag() {
    let mut pointing = Pointing::new();
    drags(&mut pointing, at(10, 10), true);
    pointing.moved(at(20, 10));
    pointing.buttons(false);
    pointing.news_of_drag();
    pointing.stage(false);
    pointing.stage(true);
    assert_eq!(pointing.land(at(50, 50), true), Some(Op::Started));
    assert_eq!(told_of_drag(&mut pointing), (Some((50, 50)), None, false));
    pointing.moved(at(51, 50));
    assert_eq!(pointing.news_of_drag().moved, Some((1, 0)));
    pointing.stage(false);
    pointing.stage(true);
    pointing.stage(false);
    assert_eq!(pointing.land(at(50, 50), true), Some(Op::Ended));
    assert!(!pointing.dragging());
    pointing.stage(false);
    pointing.stage(true);
    assert_eq!(pointing.land(at(50, 50), true), Some(Op::Started));
    pointing.stage(false);
    pointing.stage(true);
    assert!(pointing.cancel());
    assert_eq!(told_of_drag(&mut pointing), (None, None, true));
}

#[test]
fn a_drag_that_is_cut_short_tells_its_release_unless_it_was_told() {
    let released = |pointing: &mut Pointing| {
        let waits = pointing.waits();
        assert_eq!(pointing.news_of_drag().released, waits);
        assert!(!pointing.waits());
        waits
    };
    let mut pointing = Pointing::new();
    assert!(!pointing.cancel());
    assert!(!released(&mut pointing));
    pointing.stage(true);
    assert!(!pointing.cancel());
    assert!(released(&mut pointing));
    drags(&mut pointing, at(100, 100), true);
    assert!(pointing.cancel());
    assert!(released(&mut pointing));
    drags(&mut pointing, at(100, 100), false);
    assert!(released(&mut pointing));
    pointing.stage(false);
    assert!(pointing.cancel());
    assert!(!released(&mut pointing));
    pointing.refuse();
    assert!(released(&mut pointing));
    pointing.refuse();
    pointing.reset();
    assert!(!released(&mut pointing));
}

#[test]
fn the_release_of_every_button_is_told_once_during_a_drag() {
    let mut pointing = Pointing::new();
    assert!(!pointing.buttons(false));
    drags(&mut pointing, at(0, 0), true);
    pointing.news_of_drag();
    assert!(!pointing.buttons(true));
    assert!(pointing.buttons(false));
    assert!(pointing.news_of_drag().released);
    pointing.buttons(true);
    pointing.buttons(false);
    assert!(!pointing.news_of_drag().released);
}

#[test]
fn a_drag_begun_with_no_button_held_tells_the_release_at_once() {
    let mut pointing = Pointing::new();
    drags(&mut pointing, at(0, 0), false);
    assert!(pointing.waits());
    assert!(pointing.news_of_drag().released);
}

#[test]
fn a_window_manager_that_goes_leaves_no_drag_and_nothing_to_tell_but_where_the_pointer_is() {
    let mut pointing = Pointing::new();
    pointing.over(Some(A));
    pointing.news(all);
    pointing.interacted(A);
    drags(&mut pointing, at(0, 0), true);
    pointing.stage(false);
    assert!(pointing.reset());
    assert!(!pointing.dragging());
    assert_eq!(pointing.land(at(0, 0), true), None);
    assert_eq!(told_of_drag(&mut pointing), (None, None, false));
    assert_eq!(pointing.news(all).hover, [Hover::Entered(A)]);
    assert!(!pointing.reset());
}

#[test]
fn a_cancelled_drag_forgets_what_was_staged() {
    let mut pointing = Pointing::new();
    pointing.stage(true);
    assert!(!pointing.cancel());
    assert_eq!(pointing.land(at(0, 0), true), None);
    drags(&mut pointing, at(0, 0), true);
    assert!(pointing.news_of_drag().released);
    pointing.moved(at(5, 0));
    pointing.stage(false);
    assert!(pointing.cancel());
    assert_eq!(pointing.land(at(0, 0), true), None);
    assert!(!pointing.waits());
}

#[test]
fn a_drag_that_a_lock_ends_tells_the_way_it_had_not_told_yet_and_nothing_after() {
    let mut pointing = Pointing::new();
    drags(&mut pointing, at(10, 10), true);
    pointing.moved(at(15, 10));
    assert_eq!(pointing.news_of_drag().place, Some((15, 10)));
    pointing.moved(at(30, 5));
    assert!(pointing.cancel());
    pointing.moved(at(90, 90));
    assert!(!pointing.cancel());
    pointing.refuse();
    assert_eq!(
        told_of_drag(&mut pointing),
        (Some((30, 5)), Some((20, -5)), true)
    );
    assert!(!pointing.waits());
    assert_eq!(told_of_drag(&mut pointing), (None, None, false));
}

#[test]
fn a_drag_tells_no_way_the_pointer_went_after_the_release() {
    for told_at_once in [true, false] {
        let mut pointing = Pointing::new();
        drags(&mut pointing, at(10, 10), true);
        pointing.moved(at(15, 10));
        pointing.buttons(false);
        if told_at_once {
            assert!(pointing.news_of_drag().released);
        }
        pointing.moved(at(90, 90));
        let (place, moved, released) = told_of_drag(&mut pointing);
        let left = (!told_at_once).then_some(((15, 10), (5, 0)));
        assert_eq!(place.zip(moved), left);
        assert_eq!(released, !told_at_once);
        assert!(!pointing.waits());
    }
}

#[test]
fn a_screen_that_takes_the_pointer_along_changes_the_place_of_a_drag_and_not_its_way() {
    let mut pointing = Pointing::new();
    pointing.screens_carry(at(0, 0), at(9, 9));
    drags(&mut pointing, at(10, 10), true);
    pointing.moved(at(15, 10));
    pointing.news_of_drag();
    pointing.screens_carry(at(15, 10), at(415, 90));
    assert!(pointing.moved(at(415, 90)));
    assert_eq!(told_of_drag(&mut pointing), (Some((415, 90)), None, false));
    pointing.moved(at(416, 88));
    assert_eq!(
        told_of_drag(&mut pointing),
        (Some((416, 88)), Some((6, -2)), false)
    );
}

#[test]
fn the_place_where_a_drag_ended_goes_along_with_its_screen_until_it_is_told() {
    let ends: [fn(&mut Pointing); 2] = [
        |pointing| {
            pointing.buttons(false);
        },
        |pointing| {
            pointing.cancel();
        },
    ];
    let screen_goes = |pointing: &mut Pointing| {
        pointing.screens_carry_ends(|point| Position {
            x: point.x + 300 * UNIT,
            ..point
        });
        pointing.screens_carry(at(500, 0), at(600, 0));
    };
    for end in ends {
        for told_before in [true, false] {
            let mut pointing = Pointing::new();
            drags(&mut pointing, at(10, 10), true);
            pointing.moved(at(15, 10));
            let mut way = Some((5, 0));
            if told_before {
                assert_eq!(told_of_drag(&mut pointing), (Some((15, 10)), way, false));
                way = None;
            }
            end(&mut pointing);
            screen_goes(&mut pointing);
            assert_eq!(told_of_drag(&mut pointing), (Some((315, 10)), way, true));
            screen_goes(&mut pointing);
            assert!(!pointing.waits());
        }
    }
}

fn told(pointing: &mut Pointing) -> (Vec<Hover>, Vec<Act>) {
    let news = pointing.news(all);
    assert_eq!(pointing.broken(), None);
    (news.hover, news.acts)
}

fn onto(window: WindowId) -> Vec<Hover> {
    vec![Hover::Left, Hover::Entered(window)]
}

#[test]
fn a_pointer_that_moved_onto_a_window_is_told_apart_from_a_window_that_came_under_it() {
    let mut pointing = Pointing::new();
    assert!(points(&mut pointing, Some(A), true));
    let first = (vec![Hover::Entered(A)], vec![Act::Moved]);
    assert_eq!(told(&mut pointing), first);
    assert!(!points(&mut pointing, Some(A), true));
    assert!(points(&mut pointing, Some(B), false));
    assert_eq!(told(&mut pointing), (onto(B), vec![]));
    assert!(!points(&mut pointing, Some(B), false));
    assert!(points(&mut pointing, Some(B), true));
    assert!(points(&mut pointing, Some(B), false));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Moved]));
    assert!(!points(&mut pointing, Some(B), true));
    assert!(points(&mut pointing, None, true));
    assert_eq!(told(&mut pointing), (vec![Hover::Left], vec![]));
    assert!(!points(&mut pointing, None, true));
}

#[test]
fn a_move_that_was_not_told_yet_does_not_count_for_the_next_window() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    points(&mut pointing, Some(B), false);
    assert_eq!(told(&mut pointing), (vec![Hover::Entered(B)], vec![]));
    points(&mut pointing, Some(A), true);
    pointing.closed(A);
    points(&mut pointing, Some(B), false);
    assert_eq!(told(&mut pointing), (vec![], vec![]));
}

#[test]
fn a_move_over_a_window_not_told_yet_is_told_with_it() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    let news = pointing.news(|_| false);
    assert!(news.hover.is_empty() && news.acts.is_empty());
    assert!(!points(&mut pointing, Some(A), true));
    let first = (vec![Hover::Entered(A)], vec![Act::Moved]);
    assert_eq!(told(&mut pointing), first);
}

#[test]
fn a_window_manager_that_takes_over_is_not_told_a_move_from_before() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.reset();
    assert_eq!(told(&mut pointing), (vec![Hover::Entered(A)], vec![]));
    assert!(points(&mut pointing, Some(A), true));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Moved]));
}

#[test]
fn a_move_onto_a_window_that_cannot_hear_the_pointer_yet_is_told_once_it_can() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), false);
    pointing.news(all);
    pointing.beneath(Some(B), true);
    assert!(!pointing.over(Some(A)));
    assert_eq!(told(&mut pointing), (vec![], vec![]));
    assert!(points(&mut pointing, Some(B), false));
    assert_eq!(told(&mut pointing), (onto(B), vec![Act::Moved]));
    pointing.beneath(Some(A), true);
    pointing.over(Some(B));
    pointing.beneath(Some(WindowId(3)), false);
    pointing.over(Some(B));
    points(&mut pointing, Some(A), false);
    assert_eq!(told(&mut pointing), (onto(A), vec![]));
}

#[test]
fn a_move_that_was_told_is_not_told_again_when_a_menu_lets_go_of_the_pointer() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.news(all);
    pointing.beneath(Some(A), false);
    pointing.over(None);
    assert_eq!(told(&mut pointing), (vec![Hover::Left], vec![]));
    points(&mut pointing, Some(A), false);
    assert_eq!(told(&mut pointing), (vec![Hover::Entered(A)], vec![]));
    assert!(points(&mut pointing, Some(A), true));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Moved]));
}

#[test]
fn moves_and_clicks_are_told_in_the_order_they_came() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.news(all);
    pointing.interacted(A);
    points(&mut pointing, Some(B), true);
    let click_first = (onto(B), vec![Act::Clicked(A), Act::Moved]);
    assert_eq!(told(&mut pointing), click_first);
    points(&mut pointing, Some(A), true);
    pointing.interacted(A);
    let move_first = (onto(A), vec![Act::Moved, Act::Clicked(A)]);
    assert_eq!(told(&mut pointing), move_first);
    points(&mut pointing, Some(B), true);
    pointing.interacted(B);
    points(&mut pointing, Some(A), true);
    let back_again = (vec![], vec![Act::Clicked(B), Act::Moved]);
    assert_eq!(told(&mut pointing), back_again);
}

#[test]
fn a_move_within_a_window_under_a_menu_is_told_once_the_menu_lets_go() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.news(all);
    pointing.over(None);
    pointing.beneath(Some(A), true);
    pointing.over(None);
    assert_eq!(told(&mut pointing), (vec![Hover::Left], vec![]));
    assert!(points(&mut pointing, Some(A), false));
    let back = (vec![Hover::Entered(A)], vec![Act::Moved]);
    assert_eq!(told(&mut pointing), back);
}

#[test]
fn no_move_is_told_while_something_is_carried_not_even_back_onto_where_it_began() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.news(all);
    pointing.holds_moves_back(true);
    for beneath in [B, A] {
        pointing.beneath(Some(beneath), true);
        assert!(!pointing.over(Some(A)));
        assert_eq!(told(&mut pointing), (vec![], vec![]));
    }
    pointing.holds_moves_back(false);
    assert!(points(&mut pointing, Some(A), false));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Moved]));
}

#[test]
fn before_a_binding_only_what_the_hands_did_with_windows_told_already_is_told() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.interacted(A);
    pointing.interacted(B);
    pointing.requested(A, Request::Move);
    pointing.stage(true);
    pointing.land(at(0, 0), true);
    pointing.moved(at(5, 5));
    let early = pointing.news_of_hands(|window| window == A);
    assert_eq!(early.hover, [Hover::Entered(A)]);
    assert_eq!(early.acts, [Act::Moved, Act::Clicked(A)]);
    assert!(early.requested.is_empty());
    assert!(pointing.waits());
    let news = pointing.news(all);
    assert!(news.hover.is_empty());
    assert_eq!(news.acts, [Act::Clicked(B)]);
    assert_eq!(news.requested, [(A, Request::Move)]);
    assert!(early.moved.is_none() && news.moved.is_none());
    assert_eq!(pointing.news_of_drag().moved, Some((5, 5)));
    pointing.interacted(B);
    pointing.news(|window| window == A);
    assert_eq!(pointing.news(all), Pointed::default());
}

#[test]
fn a_move_made_before_a_press_is_told_while_the_button_is_held_and_not_again_after_it() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    pointing.holds_moves_back(true);
    points(&mut pointing, Some(A), false);
    pointing.interacted(A);
    let early = pointing.news_of_hands(all);
    assert_eq!(early.hover, [Hover::Entered(A)]);
    assert_eq!(early.acts, [Act::Moved, Act::Clicked(A)]);
    pointing.holds_moves_back(false);
    assert!(!points(&mut pointing, Some(A), false));
    assert_eq!(told(&mut pointing), (vec![], vec![]));
}

#[test]
fn a_move_made_during_one_press_is_told_during_the_next_one_before_its_click() {
    let mut pointing = Pointing::new();
    points(&mut pointing, Some(A), true);
    told(&mut pointing);
    pointing.holds_moves_back(true);
    pointing.interacted(A);
    pointing.beneath(Some(B), true);
    pointing.over(Some(A));
    pointing.holds_moves_back(false);
    points(&mut pointing, Some(B), false);
    pointing.holds_moves_back(true);
    points(&mut pointing, Some(B), false);
    pointing.interacted(B);
    let early = pointing.news_of_hands(all);
    assert_eq!(early.hover, [Hover::Left, Hover::Entered(B)]);
    assert_eq!(early.acts, [Act::Clicked(A), Act::Moved, Act::Clicked(B)]);
    pointing.holds_moves_back(false);
    assert!(!points(&mut pointing, Some(B), false));
    assert_eq!(told(&mut pointing), (vec![], vec![]));
}

fn lands(pointing: &mut Pointing, screen: PlaceId, by_hand: bool) -> bool {
    pointing.bare(Some(screen), by_hand, false);
    points(pointing, None, by_hand)
}

fn enters(pointing: &mut Pointing, window: WindowId) -> bool {
    pointing.bare(None, true, false);
    points(pointing, Some(window), true)
}

#[test]
fn a_pointer_that_moved_onto_a_bare_screen_is_told_once_until_it_was_elsewhere() {
    let mut pointing = Pointing::new();
    assert!(lands(&mut pointing, LEFT, true));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(LEFT)]));
    assert!(!lands(&mut pointing, LEFT, true));
    assert_eq!(told(&mut pointing), (vec![], vec![]));
    assert!(lands(&mut pointing, RIGHT, true));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(RIGHT)]));
    enters(&mut pointing, A);
    let entered = (vec![Hover::Entered(A)], vec![Act::Moved]);
    assert_eq!(told(&mut pointing), entered);
    assert!(lands(&mut pointing, RIGHT, true));
    let back = (vec![Hover::Left], vec![Act::Arrived(RIGHT)]);
    assert_eq!(told(&mut pointing), back);
}

#[test]
fn a_bare_screen_that_came_under_a_still_pointer_is_told_with_the_first_move() {
    let mut pointing = Pointing::new();
    assert!(!lands(&mut pointing, LEFT, false));
    assert!(lands(&mut pointing, LEFT, true));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(LEFT)]));
    assert!(!lands(&mut pointing, RIGHT, false));
    assert_eq!(told(&mut pointing), (vec![], vec![]));
    assert!(lands(&mut pointing, RIGHT, true));
    pointing.reset();
    assert_eq!(told(&mut pointing), (vec![], vec![]));
    assert!(lands(&mut pointing, RIGHT, true));
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(RIGHT)]));
}

#[test]
fn only_the_last_bare_screen_is_told_and_none_when_the_pointer_went_on_to_a_window() {
    let mut pointing = Pointing::new();
    lands(&mut pointing, LEFT, true);
    lands(&mut pointing, RIGHT, true);
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(RIGHT)]));
    lands(&mut pointing, LEFT, true);
    enters(&mut pointing, B);
    let entered = (vec![Hover::Entered(B)], vec![Act::Moved]);
    assert_eq!(told(&mut pointing), entered);
    lands(&mut pointing, LEFT, true);
    lands(&mut pointing, RIGHT, false);
    assert_eq!(told(&mut pointing), (vec![Hover::Left], vec![]));
}

#[test]
fn a_bare_screen_is_told_after_the_clicks_made_before_it_and_right_before_a_binding() {
    let mut pointing = Pointing::new();
    enters(&mut pointing, A);
    pointing.news(all);
    pointing.interacted(A);
    lands(&mut pointing, RIGHT, true);
    let early = pointing.news_of_hands(all);
    assert_eq!(early.hover, [Hover::Left]);
    assert_eq!(early.acts, [Act::Clicked(A), Act::Arrived(RIGHT)]);
    assert!(!pointing.waits());
    assert_eq!(pointing.news(all), Pointed::default());
    lands(&mut pointing, LEFT, true);
    for id in 0..=TOLD_AT_ONCE as u64 {
        pointing.interacted(WindowId(id));
    }
    assert_eq!(pointing.broken(), None);
    let acts = pointing.news(all).acts;
    assert_eq!(acts.len(), TOLD_AT_ONCE + 1);
    assert_eq!(acts.first(), Some(&Act::Arrived(LEFT)));
}

#[test]
fn a_bare_screen_reached_while_a_menu_or_a_button_keeps_the_pointer_is_told_after_it() {
    let mut pointing = Pointing::new();
    enters(&mut pointing, A);
    pointing.news(all);
    let mut goes = |screen, by_hand, kept| {
        pointing.bare(screen, by_hand, kept);
        pointing.beneath(None, by_hand);
        let waits = pointing.over(Some(A));
        let told = told(&mut pointing);
        assert_eq!(waits, told != (vec![], vec![]));
        told.1
    };
    assert!(goes(Some(RIGHT), true, true).is_empty());
    assert!(goes(Some(RIGHT), false, true).is_empty());
    assert_eq!(goes(Some(RIGHT), false, false), [Act::Arrived(RIGHT)]);
    assert!(goes(Some(RIGHT), true, true).is_empty());
    assert!(goes(Some(LEFT), true, true).is_empty());
    assert!(goes(None, true, true).is_empty());
    assert!(goes(None, false, false).is_empty());
}

#[test]
fn a_bare_screen_reached_before_a_press_is_told_while_the_button_is_held() {
    let mut pointing = Pointing::new();
    pointing.bare(Some(LEFT), true, false);
    pointing.bare(Some(LEFT), false, true);
    assert!(pointing.waits());
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(LEFT)]));
    pointing.bare(Some(RIGHT), true, true);
    pointing.bare(Some(RIGHT), false, false);
    pointing.bare(Some(RIGHT), false, true);
    assert!(pointing.waits());
    assert_eq!(told(&mut pointing), (vec![], vec![Act::Arrived(RIGHT)]));
}

#[test]
fn where_the_hand_went_counts_until_the_next_manage_round_also_once_it_is_told() {
    let mut pointing = Pointing::new();
    assert!(!pointing.hand_went());
    points(&mut pointing, Some(A), true);
    assert!(pointing.hand_went());
    pointing.news_of_hands(all);
    assert!(pointing.hand_went());
    pointing.news(all);
    assert!(!pointing.hand_went());
    pointing.clicked();
    pointing.news_of_hands(all);
    assert!(pointing.hand_went());
    pointing.news(all);
    assert!(!pointing.hand_went());
}
