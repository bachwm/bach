use super::*;
use crate::places::PlaceId;
use crate::windows::Shade;

const W1: WindowId = WindowId(1);
const W2: WindowId = WindowId(2);
const W3: WindowId = WindowId(3);

fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

fn spot(place: u64) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x: 0, y: 0 },
        size: size(1920, 1080),
    }
}

fn looks(rounds: &Rounds) -> Looks {
    rounds.laid().looks.get(&W1).copied().unwrap_or_default()
}

fn round(said: &[Said]) -> Option<(Kind, News)> {
    said.iter().find_map(|one| match one {
        Said::Round { kind, news, .. } => Some((*kind, news.clone())),
        _ => None,
    })
}

fn taken() -> Rounds {
    let mut rounds = Rounds::new();
    rounds.screens(&[spot(1)], Time(0));
    let said = rounds.take(Time(0), &Laid::default());
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Manage));
    assert!(rounds.done(Time(1)).iter().any(|one| matches!(
        one,
        Said::Round {
            kind: Kind::Render,
            ..
        }
    )));
    assert_eq!(rounds.done(Time(2)), vec![Said::Shown]);
    assert_eq!(rounds.broken(), None);
    rounds
}

fn sized_and_placed(rounds: &mut Rounds, id: WindowId, now: u64) {
    rounds.wish(Wish::Size(id, size(800, 600)));
    let said = rounds.done(Time(now));
    assert!(
        said.contains(&Said::Resize(vec![(id, size(800, 600))])),
        "{said:?}"
    );
    let said = rounds.redrawn_by(id, Time(now + 1));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    rounds.wish(Wish::Place(id, Point { x: 10, y: 20 }));
    assert!(rounds.done(Time(now + 2)).contains(&Said::Shown));
}

#[test]
fn a_new_window_opens_a_manage_round_and_is_shown_only_once_it_has_a_size_and_a_spot() {
    let mut rounds = taken();
    let said = rounds.window_opened(W1, Time(10));
    let (kind, news) = round(&said).unwrap();
    assert_eq!(kind, Kind::Manage);
    assert_eq!(news.opened, vec![W1]);
    assert!(rounds.shown().is_empty());
    sized_and_placed(&mut rounds, W1, 20);
    assert_eq!(
        rounds.shown(),
        vec![(W1, Point { x: 10, y: 20 }, size(800, 600))]
    );
    assert_eq!(rounds.broken(), None);
}

#[test]
fn what_happens_during_a_round_waits_for_the_next_one() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert!(rounds.window_opened(W2, Time(11)).is_empty());
    rounds.wish(Wish::Size(W1, size(800, 600)));
    rounds.done(Time(12));
    rounds.redrawn_by(W1, Time(13));
    let said = rounds.done(Time(14));
    assert_eq!(said.first(), Some(&Said::Shown));
    let (kind, news) = round(&said).unwrap();
    assert_eq!(kind, Kind::Manage);
    assert_eq!(news.opened, vec![W2]);
}

#[test]
fn a_round_not_finished_in_a_second_drops_the_manager_and_applies_nothing() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(1000));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    assert_eq!(rounds.deadline(), Some(Time(2000)));
    assert!(rounds.tick(Time(1999)).is_empty());
    assert_eq!(rounds.tick(Time(2000)), vec![Said::Dropped(Why::Late)]);
    assert!(!rounds.in_control());
    assert_eq!(rounds.placed(W1).and_then(|placed| placed.size), None);
    assert!(rounds.done(Time(2001)).is_empty());
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_malformed_wish_drops_the_manager_and_nothing_of_its_round_applies() {
    for bad in [
        Wish::Size(W1, size(0, 600)),
        Wish::Size(WindowId(99), size(800, 600)),
        Wish::Place(W1, Point { x: 0, y: 0 }),
    ] {
        let mut rounds = taken();
        rounds.window_opened(W1, Time(10));
        rounds.wish(Wish::Keyboard(Some(W1)));
        let said = rounds.wish(bad);
        assert!(
            matches!(said.as_slice(), [Said::Dropped(_)]),
            "{bad:?}: {said:?}"
        );
        assert!(!rounds.in_control());
        assert_eq!(rounds.keyboard(), None);
        assert_eq!(rounds.broken(), None);
    }
}

#[test]
fn a_wish_or_a_done_outside_a_round_drops_the_manager() {
    let mut rounds = taken();
    assert_eq!(
        rounds.wish(Wish::Keyboard(None)),
        vec![Said::Dropped(Why::OutOfRound)]
    );
    let mut rounds = taken();
    assert_eq!(rounds.done(Time(5)), vec![Said::Dropped(Why::OutOfRound)]);
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    rounds.done(Time(11));
    assert_eq!(rounds.done(Time(12)), vec![Said::Dropped(Why::OutOfRound)]);
}

#[test]
fn a_window_that_closes_during_a_round_loses_its_part_and_the_rest_applies() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    sized_and_placed(&mut rounds, W1, 20);
    rounds.window_opened(W2, Time(30));
    rounds.wish(Wish::Size(W1, size(640, 480)));
    rounds.wish(Wish::Size(W2, size(800, 600)));
    rounds.wish(Wish::Keyboard(Some(W2)));
    rounds.window_closed(W2, Time(31));
    let said = rounds.done(Time(32));
    assert!(
        said.contains(&Said::Resize(vec![(W1, size(640, 480))])),
        "{said:?}"
    );
    assert_eq!(rounds.keyboard(), None);
    assert_eq!(rounds.placed(W2), None);
    rounds.redrawn_by(W1, Time(33));
    let said = rounds.done(Time(34));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.closed, vec![W2]);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_wish_about_a_window_already_gone_changes_nothing() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    sized_and_placed(&mut rounds, W1, 20);
    rounds.window_opened(W2, Time(30));
    rounds.window_closed(W1, Time(31));
    assert!(rounds.wish(Wish::Size(W1, size(10, 10))).is_empty());
    assert!(rounds.wish(Wish::Keyboard(Some(W1))).is_empty());
    assert!(rounds.in_control());
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_window_opened_during_a_round_is_not_known_to_the_manager_until_told() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.window_opened(W2, Time(11));
    assert_eq!(
        rounds.wish(Wish::Size(W2, size(1, 1))),
        vec![Said::Dropped(Why::NeverTold(W2))]
    );
}

#[test]
fn apps_get_two_hundred_milliseconds_to_redraw_before_the_render_round() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    rounds.done(Time(100));
    assert_eq!(rounds.open(), None);
    assert_eq!(rounds.deadline(), Some(Time(300)));
    assert!(rounds.tick(Time(299)).is_empty());
    assert!(rounds.waits_to_redraw().eq([W1]));
    let said = rounds.tick(Time(300));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    assert_eq!(rounds.waits_to_redraw().count(), 0);
}

#[test]
fn a_screen_that_leaves_during_a_round_is_told_in_the_next() {
    let mut rounds = taken();
    rounds.screens(&[spot(1), spot(2)], Time(10));
    assert!(rounds.screens(&[spot(1)], Time(11)).is_empty());
    rounds.done(Time(12));
    let said = rounds.done(Time(13));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1)]));
}

#[test]
fn a_screen_held_through_a_blip_is_told_with_the_lit_ones_and_again_when_let_go() {
    let mut rounds = taken();
    rounds.screens(&[spot(1), spot(2)], Time(10));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.held(&[PlaceId(2)]);
    let said = rounds.screens(&[spot(1)], Time(20));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1)]));
    assert_eq!(news.held, Some(vec![PlaceId(2)]));
    rounds.done(Time(23));
    rounds.done(Time(24));
    rounds.held(&[]);
    let said = rounds.settle(Time(30));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1)]));
    assert_eq!(news.held, Some(Vec::new()));
    rounds.done(Time(31));
    rounds.done(Time(32));
    rounds.held(&[]);
    assert!(rounds.settle(Time(40)).is_empty());
}

fn under_a_bar(place: u64, bar: u32) -> (PlaceId, Rect) {
    let whole = spot(place);
    let at = Point {
        x: 0,
        y: i32::try_from(bar).unwrap(),
    };
    let size = size(whole.size.width, whole.size.height - bar);
    (whole.place, Rect { at, size })
}

#[test]
fn a_bar_opens_a_manage_round_that_tells_the_free_area_and_only_when_it_changed() {
    let mut rounds = taken();
    assert!(rounds.free(&[under_a_bar(1, 0)]));
    let said = rounds.settle(Time(10));
    let (kind, news) = round(&said).unwrap();
    assert_eq!(kind, Kind::Manage);
    assert_eq!(news.free, Some(vec![under_a_bar(1, 0)]));
    assert_eq!(news.screens, None);
    assert_eq!(news.held, None);
    assert!(!rounds.free(&[under_a_bar(1, 0)]));
    assert!(rounds.free(&[under_a_bar(1, 30)]));
    assert!(rounds.settle(Time(11)).is_empty());
    rounds.done(Time(12));
    let said = rounds.done(Time(13));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.free, Some(vec![under_a_bar(1, 30)]));
    assert_eq!(rounds.broken(), None);
    rounds.done(Time(14));
    assert_eq!(rounds.done(Time(15)), vec![Said::Shown]);
    assert!(!rounds.free(&[under_a_bar(1, 30)]));
    assert!(rounds.settle(Time(20)).is_empty());
}

#[test]
fn a_bar_that_comes_and_goes_during_a_round_is_never_told() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert!(rounds.free(&[under_a_bar(1, 30)]));
    assert!(rounds.settle(Time(11)).is_empty());
    assert!(rounds.free(&[]));
    assert!(rounds.settle(Time(12)).is_empty());
    rounds.done(Time(13));
    assert_eq!(rounds.done(Time(14)), vec![Said::Shown]);
}

#[test]
fn the_free_area_comes_with_every_change_of_the_screens_and_without_the_held_ones() {
    let mut rounds = taken();
    let both = [under_a_bar(1, 30), under_a_bar(2, 0)];
    rounds.free(&both);
    let said = rounds.screens(&[spot(1), spot(2)], Time(10));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1), spot(2)]));
    assert_eq!(news.free, Some(both.to_vec()));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.held(&[PlaceId(2)]);
    let said = rounds.screens(&[spot(1), spot(2)], Time(20));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.free, Some(vec![under_a_bar(1, 30)]));
}

#[test]
fn a_manager_that_takes_over_hears_the_free_areas_too() {
    let mut rounds = taken();
    rounds.free(&[under_a_bar(1, 30)]);
    rounds.settle(Time(10));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.drop_manager(Why::Gone);
    let said = rounds.take(Time(20), &Laid::default());
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.free, Some(vec![under_a_bar(1, 30)]));
}

#[test]
fn the_screen_for_new_panels_lands_with_its_round_and_ends_with_the_window_manager() {
    let mut rounds = taken();
    assert_eq!(rounds.panels_on(), None);
    rounds.dirty(Time(10));
    rounds.wish(Wish::PanelsOn(PlaceId(1)));
    rounds.wish(Wish::PanelsOn(PlaceId(2)));
    assert_eq!(rounds.panels_on(), None);
    rounds.done(Time(11));
    assert_eq!(rounds.panels_on(), Some(PlaceId(2)));
    assert_eq!(rounds.laid().panels_on, Some(PlaceId(2)));
    rounds.done(Time(12));
    rounds.dirty(Time(20));
    rounds.done(Time(21));
    rounds.done(Time(22));
    assert_eq!(rounds.panels_on(), Some(PlaceId(2)));
    rounds.dirty(Time(30));
    rounds.wish(Wish::PanelsOn(PlaceId(1)));
    rounds.drop_manager(Why::Gone);
    assert_eq!(rounds.panels_on(), Some(PlaceId(2)));
    rounds.take(Time(40), &Laid::default());
    assert_eq!(rounds.panels_on(), None);
}

#[test]
fn a_held_screen_that_keeps_its_spot_is_not_told_lit_until_its_monitor_is_back() {
    let mut rounds = taken();
    rounds.screens(&[spot(1), spot(2)], Time(10));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.held(&[PlaceId(2)]);
    let said = rounds.settle(Time(20));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1)]));
    assert_eq!(news.held, Some(vec![PlaceId(2)]));
    rounds.done(Time(21));
    rounds.done(Time(22));
    rounds.held(&[]);
    let said = rounds.settle(Time(30));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1), spot(2)]));
    assert_eq!(news.held, Some(Vec::new()));
}

#[test]
fn a_new_screen_is_told_while_held_places_keep_as_many_spots_as_there_may_be_screens() {
    let mut rounds = taken();
    let spots: Vec<Spot> = (1..=17).map(spot).collect();
    let held: Vec<PlaceId> = (1..=16).map(PlaceId).collect();
    rounds.held(&held);
    let said = rounds.screens(&spots, Time(10));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(17)]));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.held(&held[1..]);
    let said = rounds.settle(Time(20));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1), spot(17)]));
}

#[test]
fn a_dark_spot_beside_as_many_held_places_as_there_may_be_screens_stays_untold() {
    let mut rounds = taken();
    let spots: Vec<Spot> = (1..=18).map(spot).collect();
    let held: Vec<PlaceId> = (1..=17).map(PlaceId).collect();
    rounds.held(&held);
    let said = rounds.screens(&spots, Time(10));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(18)]));
}

#[test]
fn a_screen_held_during_a_round_is_told_in_the_next() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.held(&[PlaceId(2)]);
    assert!(rounds.settle(Time(11)).is_empty());
    rounds.done(Time(12));
    let said = rounds.done(Time(13));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.held, Some(vec![PlaceId(2)]));
}

#[test]
fn a_manager_that_takes_over_hears_the_held_screens_too() {
    let mut rounds = Rounds::new();
    rounds.screens(&[spot(1), spot(2)], Time(0));
    rounds.held(&[PlaceId(3), PlaceId(2), PlaceId(3)]);
    let said = rounds.take(Time(5), &Laid::default());
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.screens, Some(vec![spot(1)]));
    assert_eq!(news.held, Some(vec![PlaceId(2), PlaceId(3)]));
}

#[test]
fn the_stack_is_set_whole_and_rejects_a_window_twice() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.window_opened(W2, Time(13));
    rounds.done(Time(14));
    rounds.restack(&[W2, W1]);
    rounds.done(Time(15));
    assert_eq!(rounds.stack(), &[W2, W1]);
    rounds.window_opened(W3, Time(16));
    rounds.done(Time(17));
    assert_eq!(
        rounds.restack(&[W1, W1]),
        vec![Said::Dropped(Why::StackTwice(W1))]
    );
}

#[test]
fn a_manager_that_takes_over_hears_every_window_and_screen() {
    let mut rounds = Rounds::new();
    rounds.screens(&[spot(1)], Time(0));
    rounds.window_opened(W1, Time(0));
    rounds.window_opened(W2, Time(0));
    assert!(!rounds.in_control());
    let said = rounds.take(Time(5), &Laid::default());
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.opened, vec![W1, W2]);
    assert_eq!(news.screens, Some(vec![spot(1)]));
    rounds.drop_manager(Why::Late);
    let said = rounds.take(Time(6), &Laid::default());
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.opened, vec![W1, W2]);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn the_last_applied_layout_stays_when_the_manager_is_dropped() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    sized_and_placed(&mut rounds, W1, 20);
    rounds.window_changed(W1, Time(30));
    rounds.wish(Wish::Size(W1, size(1, 1)));
    rounds.drop_manager(Why::Late);
    assert_eq!(
        rounds.shown(),
        vec![(W1, Point { x: 10, y: 20 }, size(800, 600))]
    );
}

#[test]
fn a_keyboard_wish_about_a_closed_window_keeps_the_one_before() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.window_opened(W2, Time(13));
    rounds.wish(Wish::Keyboard(Some(W1)));
    rounds.window_closed(W2, Time(14));
    assert!(rounds.wish(Wish::Keyboard(Some(W2))).is_empty());
    rounds.done(Time(15));
    assert_eq!(rounds.keyboard(), Some(W1));
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_done_that_comes_after_the_second_drops_the_manager_in_either_round() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(1000));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    assert_eq!(rounds.done(Time(2000)), vec![Said::Dropped(Why::Late)]);
    assert_eq!(rounds.placed(W1).and_then(|placed| placed.size), None);
    let mut rounds = taken();
    rounds.window_opened(W1, Time(1000));
    rounds.done(Time(1001));
    rounds.wish(Wish::Place(W1, Point { x: 5, y: 5 }));
    assert_eq!(rounds.done(Time(2001)), vec![Said::Dropped(Why::Late)]);
    assert_eq!(rounds.placed(W1).and_then(|placed| placed.at), None);
}

#[test]
fn a_window_that_came_and_went_unannounced_is_never_known_to_the_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.window_opened(W2, Time(11));
    rounds.window_closed(W2, Time(12));
    assert_eq!(
        rounds.wish(Wish::Size(W2, size(10, 10))),
        vec![Said::Dropped(Why::NeverTold(W2))]
    );
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.window_opened(W2, Time(11));
    rounds.window_closed(W2, Time(12));
    rounds.done(Time(13));
    assert_eq!(
        rounds.restack(&[W2]),
        vec![Said::Dropped(Why::NeverTold(W2))]
    );
}

#[test]
fn a_closed_window_stays_harmless_for_the_round_that_tells_it_and_the_cycle_after() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    rounds.done(Time(12));
    rounds.window_opened(W2, Time(13));
    rounds.window_closed(W1, Time(14));
    rounds.done(Time(15));
    let said = rounds.done(Time(16));
    let (_, news) = round(&said).unwrap();
    assert_eq!(news.closed, vec![W1]);
    assert!(rounds.wish(Wish::Size(W1, size(10, 10))).is_empty());
    rounds.done(Time(17));
    rounds.done(Time(18));
    rounds.window_changed(W2, Time(19));
    assert!(rounds.wish(Wish::Size(W1, size(10, 10))).is_empty());
    rounds.done(Time(20));
    rounds.done(Time(21));
    rounds.window_changed(W2, Time(22));
    assert_eq!(
        rounds.wish(Wish::Size(W1, size(10, 10))),
        vec![Said::Dropped(Why::NeverTold(W1))]
    );
    assert!(!rounds.in_control());
}

#[test]
fn maximized_resizing_and_tiled_land_with_their_manage_round() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    let left = Edges {
        left: true,
        top: true,
        ..Edges::default()
    };
    assert_eq!(rounds.wish(Wish::Maximized(W1, true)), vec![]);
    assert_eq!(rounds.wish(Wish::Resizing(W1, true)), vec![]);
    assert_eq!(rounds.wish(Wish::Tiled(W1, left)), vec![]);
    assert_eq!(rounds.placed(W1), Some(Placed::default()));
    rounds.done(Time(11));
    let placed = rounds.placed(W1).unwrap();
    assert!(placed.maximized);
    assert!(placed.resizing);
    assert_eq!(placed.tiled, left);
    assert!(!placed.fullscreen);
    rounds.done(Time(12));
    rounds.dirty(Time(13));
    rounds.wish(Wish::Maximized(W1, false));
    rounds.wish(Wish::Resizing(W1, false));
    rounds.done(Time(14));
    let placed = rounds.placed(W1).unwrap();
    assert!(!placed.maximized);
    assert!(!placed.resizing);
    assert_eq!(placed.tiled, left);
    assert_eq!(
        placed.told(),
        Placed {
            at: None,
            hidden: false,
            ..placed
        }
    );
}

#[test]
fn a_window_state_wish_in_the_render_round_drops_the_window_manager() {
    for wish in [
        Wish::Maximized(W1, true),
        Wish::Resizing(W1, true),
        Wish::Tiled(W1, Edges::default()),
    ] {
        let mut rounds = taken();
        rounds.window_opened(W1, Time(10));
        rounds.done(Time(11));
        assert_eq!(rounds.open(), Some(Kind::Render));
        assert_eq!(
            rounds.wish(wish),
            vec![Said::Dropped(Why::WrongRound(Kind::Render))]
        );
        assert!(!rounds.in_control());
    }
}

#[test]
fn a_new_manager_starts_with_no_window_maximized_resizing_or_tiled() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Maximized(W1, true));
    rounds.wish(Wish::Tiled(
        W1,
        Edges {
            right: true,
            ..Edges::default()
        },
    ));
    rounds.done(Time(11));
    rounds.drop_manager(Why::Gone);
    rounds.take(Time(20), &Laid::default());
    assert_eq!(rounds.placed(W1), Some(Placed::default()));
}

#[test]
fn fullscreen_lands_with_its_round_and_not_with_a_dropped_one() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Fullscreen(W1, true));
    rounds.done(Time(11));
    assert_eq!(
        rounds.placed(W1).map(|placed| placed.fullscreen),
        Some(true)
    );
    rounds.done(Time(12));
    rounds.window_changed(W1, Time(13));
    rounds.wish(Wish::Fullscreen(W1, false));
    rounds.drop_manager(Why::Late);
    assert_eq!(
        rounds.placed(W1).map(|placed| placed.fullscreen),
        Some(true)
    );
}

#[test]
fn a_stacking_order_of_closed_windows_only_keeps_the_one_before() {
    let mut rounds = taken();
    for (id, at) in [(W1, 10), (W2, 20), (W3, 30)] {
        rounds.window_opened(id, Time(at));
        rounds.done(Time(at + 1));
        rounds.done(Time(at + 2));
    }
    rounds.window_changed(W1, Time(40));
    rounds.done(Time(41));
    rounds.restack(&[W2, W1]);
    rounds.window_closed(W3, Time(42));
    assert!(rounds.restack(&[W3]).is_empty());
    rounds.done(Time(43));
    assert_eq!(rounds.stack(), &[W2, W1]);
}

#[test]
fn a_finish_of_the_other_kind_or_outside_a_round_drops_the_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.finish(Kind::Render, Time(11)),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    assert!(!rounds.in_control());

    let mut rounds = taken();
    assert_eq!(
        rounds.finish(Kind::Manage, Time(10)),
        vec![Said::Dropped(Why::OutOfRound)]
    );

    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    rounds.finish(Kind::Manage, Time(11));
    assert_eq!(rounds.open(), None);
    assert_eq!(
        rounds.finish(Kind::Render, Time(12)),
        vec![Said::Dropped(Why::OutOfRound)]
    );
}

#[test]
fn a_finish_of_the_open_kind_ends_the_round_like_done() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    let said = rounds.finish(Kind::Manage, Time(11));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    assert_eq!(rounds.finish(Kind::Render, Time(12)), vec![Said::Shown]);
    assert!(rounds.in_control());
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_dirty_manager_gets_a_manage_round_with_no_news_once_the_round_it_is_in_ends() {
    let mut rounds = taken();
    let said = rounds.dirty(Time(10));
    assert_eq!(round(&said), Some((Kind::Manage, News::default())));
    rounds.dirty(Time(11));
    let said = rounds.finish(Kind::Manage, Time(12));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    let said = rounds.finish(Kind::Render, Time(13));
    assert_eq!(said.first(), Some(&Said::Shown));
    assert_eq!(round(&said), Some((Kind::Manage, News::default())));
    rounds.finish(Kind::Manage, Time(14));
    assert_eq!(rounds.finish(Kind::Render, Time(15)), vec![Said::Shown]);
    assert_eq!(rounds.deadline(), None);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn being_dirty_means_nothing_without_a_manager_and_is_forgotten_when_it_is_dropped() {
    let mut rounds = Rounds::new();
    assert_eq!(rounds.dirty(Time(0)), Vec::new());
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.dirty(Time(11));
    rounds.drop_manager(Why::Gone);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_manager_that_takes_an_empty_session_still_gets_its_first_round() {
    let mut rounds = Rounds::new();
    let said = rounds.take(Time(0), &Laid::default());
    let news = News {
        main: Some(None),
        ..News::default()
    };
    assert_eq!(round(&said), Some((Kind::Manage, news)));
}

#[test]
fn a_window_not_yet_told_stays_on_top_through_a_stacking_order_that_leaves_it_out() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.finish(Kind::Manage, Time(11));
    rounds.window_opened(W2, Time(12));
    assert_eq!(rounds.restack(&[W1]), Vec::new());
    let said = rounds.finish(Kind::Render, Time(13));
    assert_eq!(said.first(), Some(&Said::Shown));
    assert_eq!(rounds.stack(), [W1, W2]);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_manager_that_takes_over_and_asks_the_same_size_waits_for_the_redraw_again() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    let said = rounds.finish(Kind::Manage, Time(11));
    assert!(said.contains(&Said::Resize(vec![(W1, size(800, 600))])));
    rounds.drop_manager(Why::Stopped);
    rounds.take(Time(20), &Laid::default());
    rounds.wish(Wish::Size(W1, size(800, 600)));
    let said = rounds.finish(Kind::Manage, Time(21));
    assert!(
        said.contains(&Said::Resize(vec![(W1, size(800, 600))])),
        "{said:?}"
    );
    assert_eq!(rounds.open(), None);
    let said = rounds.redrawn_by(W1, Time(22));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_manager_that_takes_over_starts_from_the_layout_that_stands() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.window_opened(W2, Time(10));
    rounds.window_opened(W3, Time(10));
    rounds.wish(Wish::Fullscreen(W1, true));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    rounds.finish(Kind::Manage, Time(11));
    rounds.redrawn_by(W1, Time(12));
    rounds.wish(Wish::Place(W2, Point { x: 1, y: 1 }));
    rounds.finish(Kind::Render, Time(13));
    assert!(rounds.placed(W1).unwrap().fullscreen);
    rounds.drop_manager(Why::Stopped);
    let standing = Laid {
        stack: vec![W3, WindowId(9), W1, W1],
        at: [
            (W1, Point { x: 10, y: 20 }),
            (W3, Point { x: 5, y: 5 }),
            (WindowId(9), Point { x: 0, y: 0 }),
        ]
        .into(),
        size: [(W1, size(800, 600))].into(),
        hidden: [W3].into(),
        unseen: [W2, WindowId(9)].into(),
        keyboard: Some(W1),
        ..Laid::default()
    };
    rounds.take(Time(20), &standing);
    assert_eq!(rounds.stack(), [W3, W1, W2]);
    assert_eq!(
        rounds.placed(W1),
        Some(Placed {
            size: Some(size(800, 600)),
            at: Some(Point { x: 10, y: 20 }),
            hidden: false,
            ..Placed::default()
        })
    );
    assert!(rounds.placed(W3).unwrap().hidden);
    assert_eq!(
        rounds.placed(W2),
        Some(Placed {
            unseen: true,
            ..Placed::default()
        })
    );
    assert_eq!(rounds.keyboard(), Some(W1));
    let laid = rounds.laid();
    assert_eq!(laid.stack, [W3, W1, W2]);
    assert_eq!(
        laid.at,
        [(W1, Point { x: 10, y: 20 }), (W3, Point { x: 5, y: 5 })].into()
    );
    assert_eq!(laid.size, standing.size);
    assert_eq!(laid.hidden, standing.hidden);
    assert_eq!(laid.unseen, [W2].into());
    assert_eq!(laid.keyboard, Some(W1));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    let said = rounds.finish(Kind::Manage, Time(21));
    assert!(said.contains(&Said::Resize(vec![(W1, size(800, 600))])));
    assert_eq!(rounds.broken(), None);
    rounds.drop_manager(Why::Stopped);
    rounds.take(
        Time(30),
        &Laid {
            keyboard: Some(WindowId(9)),
            ..Laid::default()
        },
    );
    assert_eq!(rounds.keyboard(), None);
    assert_eq!(rounds.stack(), [W3, W1, W2]);
    assert_eq!(rounds.placed(W1), Some(Placed::default()));
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_finished_manage_round_says_its_number_before_anything_else() {
    let mut rounds = taken();
    let said = rounds.window_opened(W1, Time(10));
    let Some(Said::Round { number, .. }) = said.first().cloned() else {
        panic!("{said:?}");
    };
    rounds.wish(Wish::Size(W1, size(800, 600)));
    let said = rounds.done(Time(11));
    assert_eq!(said.first(), Some(&Said::Managed(number)));
    rounds.redrawn_by(W1, Time(12));
    let said = rounds.done(Time(13));
    assert!(!said.iter().any(|one| matches!(one, Said::Managed(_))));
}

#[test]
fn binding_changes_belong_to_the_manage_round() {
    for wish in [Wish::Bindings, Wish::Pointer, Wish::PanelsOn(PlaceId(1))] {
        wishes_without_a_window_belong_to_the_manage_round(wish);
    }
}

fn wishes_without_a_window_belong_to_the_manage_round(wish: Wish) {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert!(rounds.wish(wish).is_empty());
    assert!(rounds.in_control());
    let said = rounds.done(Time(11));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    assert_eq!(
        rounds.wish(wish),
        vec![Said::Dropped(Why::WrongRound(Kind::Render))]
    );
    let mut rounds = taken();
    assert_eq!(rounds.wish(wish), vec![Said::Dropped(Why::OutOfRound)]);
}

#[test]
fn workspace_changes_belong_to_the_render_round() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.wish(Wish::Workspaces),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    let said = rounds.done(Time(11));
    assert_eq!(round(&said).map(|(kind, _)| kind), Some(Kind::Render));
    assert!(rounds.wish(Wish::Workspaces).is_empty());
    assert!(rounds.in_control());
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    let mut rounds = taken();
    assert_eq!(
        rounds.wish(Wish::Workspaces),
        vec![Said::Dropped(Why::OutOfRound)]
    );
}

#[test]
fn finished_rounds_are_counted_and_a_late_one_is_named_open_at_the_drop() {
    let mut rounds = taken();
    assert!(rounds.counted().is_empty());
    rounds.window_opened(W1, Time(1000));
    rounds.done(Time(1005));
    assert_eq!(
        rounds.counted(),
        ["window manager rounds: 2 manage, 1 render, the longest manage 3 at 5 ms"]
    );
    rounds.done(Time(1010));
    rounds.window_changed(W1, Time(1020));
    assert_eq!(rounds.done(Time(2020)), vec![Said::Dropped(Why::Late)]);
    let lines = rounds.counted();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        "window manager rounds: 0 manage, 1 render, the longest render 4 at 5 ms"
    );
    assert_eq!(
        lines[1],
        "the window manager's last rounds: manage 1 1 ms, render 2 1 ms, manage 3 5 ms, render 4 5 ms; manage 5 open"
    );
}

#[test]
fn a_round_is_not_late_for_the_time_in_which_bach_itself_stood_still() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(1000));
    rounds.stood(Time(1000), Time(3800));
    assert!(rounds.tick(Time(3800)).is_empty());
    assert_eq!(rounds.deadline(), Some(Time(3800 + ROUND_MS)));
    assert!(rounds.tick(Time(4799)).is_empty());
    assert!(!rounds.done(Time(4799)).is_empty());
    assert!(rounds.in_control());

    let mut rounds = taken();
    rounds.window_opened(W1, Time(1000));
    rounds.stood(Time(1400), Time(1900));
    assert_eq!(rounds.deadline(), Some(Time(1500 + ROUND_MS)));
    assert_eq!(rounds.tick(Time(2500)), vec![Said::Dropped(Why::Late)]);
}

#[test]
fn a_bach_that_stands_still_again_and_again_does_not_keep_a_round_open_for_ever() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(0));
    for now in (1500..12_000).step_by(1500) {
        rounds.stood(Time(now - 1500), Time(now));
        assert_eq!(rounds.tick(Time(now)), Vec::new(), "at {now}");
    }
    rounds.stood(Time(10_500), Time(12_000));
    assert_eq!(rounds.tick(Time(12_000)), vec![Said::Dropped(Why::Late)]);
}

#[test]
fn a_round_that_opens_during_a_standstill_pays_only_for_what_it_saw_of_it() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(8900));
    rounds.stood(Time(0), Time(9000));
    assert_eq!(rounds.deadline(), Some(Time(9000 + ROUND_MS)));
    rounds.stood(Time(9000), Time(18_900));
    assert!(rounds.tick(Time(18_900)).is_empty());
    assert_eq!(rounds.deadline(), Some(Time(18_900 + ROUND_MS)));
    rounds.stood(Time(18_900), Time(19_900));
    assert_eq!(rounds.tick(Time(19_900)), vec![Said::Dropped(Why::Late)]);
}

#[test]
fn a_round_that_was_given_more_time_is_late_only_after_that() {
    let mut rounds = taken();
    rounds.gives_more(5000);
    rounds.window_opened(W1, Time(1000));
    assert_eq!(rounds.deadline(), Some(Time(6000 + ROUND_MS)));
    assert!(rounds.tick(Time(6999)).is_empty());
    assert!(!rounds.done(Time(6999)).is_empty());
    rounds.done(Time(7000));
    rounds.window_changed(W1, Time(8000));
    assert!(rounds.tick(Time(13_999)).is_empty());
    assert_eq!(rounds.tick(Time(14_000)), vec![Said::Dropped(Why::Late)]);
}

#[test]
fn a_standstill_before_a_round_gives_it_nothing() {
    let mut rounds = taken();
    rounds.stood(Time(0), Time(5000));
    rounds.window_opened(W1, Time(5000));
    assert_eq!(rounds.deadline(), Some(Time(5000 + ROUND_MS)));

    let mut rounds = taken();
    rounds.window_opened(W1, Time(500));
    rounds.stood(Time(0), Time(500));
    assert!(rounds.tick(Time(540)).is_empty());
    assert_eq!(rounds.deadline(), Some(Time(500 + ROUND_MS)));
}

#[test]
fn a_done_while_apps_redraw_names_the_redraw_at_the_drop() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.wish(Wish::Size(W1, size(800, 600)));
    assert!(
        rounds
            .done(Time(20))
            .contains(&Said::Resize(vec![(W1, size(800, 600))]))
    );
    assert_eq!(rounds.done(Time(21)), vec![Said::Dropped(Why::OutOfRound)]);
    let lines = rounds.counted();
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            "the window manager's last rounds: manage 1 1 ms, render 2 1 ms, manage 3 10 ms; apps redrawing after manage 3"
        ),
        "{lines:?}"
    );
}

#[test]
fn hiding_from_capture_lands_with_its_render_round_and_is_never_told_to_the_app() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.wish(Wish::Unseen(W1, true)),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert_eq!(rounds.open(), Some(Kind::Render));
    assert!(rounds.wish(Wish::Hide(W1, true)).is_empty());
    assert!(rounds.wish(Wish::Unseen(W1, true)).is_empty());
    assert!(!rounds.placed(W1).unwrap().unseen);
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    let placed = rounds.placed(W1).unwrap();
    assert!(placed.unseen && placed.hidden);
    assert!(!placed.told().unseen);
    assert_eq!(rounds.laid().unseen, [W1].into());
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    rounds.wish(Wish::Unseen(W1, false));
    assert_eq!(rounds.tick(Time(2000)), vec![Said::Dropped(Why::Late)]);
    assert!(rounds.placed(W1).unwrap().unseen);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn hiding_a_window_never_told_from_capture_drops_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert_eq!(
        rounds.wish(Wish::Unseen(W2, true)),
        vec![Said::Dropped(Why::NeverTold(W2))]
    );
}

#[test]
fn a_border_lands_with_its_render_round_and_one_too_wide_drops_the_window_manager() {
    let border = Border {
        width: 3,
        focused: Shade {
            from: 0xffff_0000,
            to: 0xff00_ff00,
        },
        other: Shade::plain(0xff00_00ff),
        angle: FULL_TURN - 1,
    };
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.wish(Wish::Border(W1, border)),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::Border(W1, border)).is_empty());
    assert_eq!(looks(&rounds).border.width, 0);
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    assert_eq!(looks(&rounds).border, border);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    let gone = Border { width: 0, ..border };
    assert!(rounds.wish(Wish::Border(W1, gone)).is_empty());
    rounds.done(Time(15));
    assert_eq!(looks(&rounds).border.width, 0);
    rounds.dirty(Time(16));
    rounds.done(Time(17));
    let wide = Border {
        width: BORDER_MOST + 1,
        ..border
    };
    assert_eq!(
        rounds.wish(Wish::Border(W1, wide)),
        vec![Said::Dropped(Why::Border(W1))]
    );
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_border_whose_gradient_turns_all_the_way_round_drops_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    let border = Border {
        width: 3,
        angle: FULL_TURN,
        ..Border::default()
    };
    assert_eq!(
        rounds.wish(Wish::Border(W1, border)),
        vec![Said::Dropped(Why::Border(W1))]
    );
}

#[test]
fn corners_land_with_their_render_round_and_a_radius_over_64_drops_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.wish(Wish::Corners(W1, 8)),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::Corners(W1, CORNERS_MOST)).is_empty());
    assert_eq!(looks(&rounds).corners, 0);
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    assert_eq!(looks(&rounds).corners, CORNERS_MOST);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    assert!(rounds.wish(Wish::Corners(W1, 0)).is_empty());
    rounds.done(Time(15));
    assert_eq!(looks(&rounds).corners, 0);
    rounds.dirty(Time(16));
    rounds.done(Time(17));
    assert_eq!(
        rounds.wish(Wish::Corners(W1, CORNERS_MOST + 1)),
        vec![Said::Dropped(Why::Corners(W1))]
    );
    assert_eq!(rounds.broken(), None);
}

#[test]
fn a_shadow_and_a_glow_land_with_their_render_round_and_one_too_big_drops_the_window_manager() {
    let shadow = Halo {
        size: HALO_MOST,
        color: 0x6600_0000,
        x: -100,
        y: 100,
    };
    let glow = Halo {
        size: 12,
        color: 0xff00_ff00,
        ..Halo::default()
    };
    for wish in [Wish::Shadow(W1, shadow), Wish::Glow(W1, glow)] {
        let mut rounds = taken();
        rounds.window_opened(W1, Time(10));
        assert_eq!(
            rounds.wish(wish),
            vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
        );
    }
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::Shadow(W1, shadow)).is_empty());
    assert!(rounds.wish(Wish::Glow(W1, glow)).is_empty());
    assert!(rounds.laid().looks.is_empty());
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    assert_eq!(looks(&rounds).shadow, shadow);
    assert_eq!(looks(&rounds).glow, glow);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    let none = Halo::default();
    assert!(rounds.wish(Wish::Shadow(W1, none)).is_empty());
    rounds.done(Time(15));
    assert_eq!(looks(&rounds).shadow.drawn(), None);
    assert_eq!(looks(&rounds).glow, glow);
    for wrong in [
        Halo { size: 101, ..glow },
        Halo { x: 101, ..glow },
        Halo { y: -101, ..glow },
        Halo {
            y: i32::MIN,
            ..glow
        },
    ] {
        for wish in [Wish::Shadow(W1, wrong), Wish::Glow(W1, wrong)] {
            let mut rounds = rounds.clone();
            rounds.dirty(Time(16));
            rounds.done(Time(17));
            assert_eq!(rounds.wish(wish), vec![Said::Dropped(Why::Halo(W1))]);
        }
    }
}

#[test]
fn opacity_and_dimming_land_with_their_render_round_and_over_100_drops_the_window_manager() {
    let opacity = Opacity {
        focused: 100,
        other: 0,
    };
    for wish in [Wish::Opacity(W1, opacity), Wish::Dimming(W1, 15)] {
        let mut rounds = taken();
        rounds.window_opened(W1, Time(10));
        assert_eq!(
            rounds.wish(wish),
            vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
        );
    }
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::Opacity(W1, opacity)).is_empty());
    assert!(rounds.wish(Wish::Dimming(W1, 100)).is_empty());
    assert!(rounds.laid().looks.is_empty());
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    assert_eq!(looks(&rounds).opacity, opacity);
    assert_eq!(looks(&rounds).dimming, 100);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    for wrong in [
        Wish::Dimming(W1, 101),
        Wish::Opacity(
            W1,
            Opacity {
                focused: 101,
                ..opacity
            },
        ),
        Wish::Opacity(
            W1,
            Opacity {
                other: 101,
                ..opacity
            },
        ),
    ] {
        let said = rounds.clone().wish(wrong);
        assert_eq!(said, vec![Said::Dropped(Why::Opacity(W1))]);
    }
    let whole = Opacity::default();
    assert!(rounds.wish(Wish::Opacity(W1, whole)).is_empty());
    assert!(rounds.wish(Wish::Dimming(W1, 0)).is_empty());
    rounds.done(Time(15));
    assert!(rounds.laid().looks.is_empty());
}

#[test]
fn the_blur_for_apps_that_ask_lands_with_its_render_round_and_ends_with_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.clone().wish(Wish::AppsBlur(8)),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::AppsBlur(9)).is_empty());
    assert!(rounds.wish(Wish::AppsBlur(64)).is_empty());
    assert_eq!(rounds.laid().apps_blur, 0);
    rounds.done(Time(12));
    assert_eq!(rounds.laid().apps_blur, 64);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    assert_eq!(
        rounds.clone().wish(Wish::AppsBlur(65)),
        vec![Said::Dropped(Why::AppsBlur)]
    );
    rounds.done(Time(15));
    assert_eq!(rounds.laid().apps_blur, 64);
    let standing = rounds.laid();
    rounds.drop_manager(Why::Stopped);
    rounds.take(Time(16), &standing);
    assert_eq!(rounds.laid().apps_blur, 0);
}

#[test]
fn a_blur_lands_with_its_render_round_and_one_over_64_drops_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    assert_eq!(
        rounds.clone().wish(Wish::Blur(W1, 8)),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::Blur(W1, 64)).is_empty());
    assert_eq!(looks(&rounds).blur, 0);
    assert_eq!(rounds.done(Time(12)), vec![Said::Shown]);
    assert_eq!(looks(&rounds).blur, 64);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    assert_eq!(
        rounds.clone().wish(Wish::Blur(W1, 65)),
        vec![Said::Dropped(Why::Blur(W1))]
    );
    assert!(rounds.wish(Wish::Blur(W1, 0)).is_empty());
    rounds.done(Time(15));
    assert_eq!(looks(&rounds).blur, 0);
}

#[test]
fn real_blur_lands_with_its_render_round_and_ends_with_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    for wish in [Wish::RealBlur(W1, true), Wish::AppsRealBlur(true)] {
        assert_eq!(
            rounds.clone().wish(wish),
            vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
        );
    }
    rounds.done(Time(11));
    assert!(rounds.wish(Wish::RealBlur(W1, true)).is_empty());
    assert!(rounds.wish(Wish::AppsRealBlur(true)).is_empty());
    let real = |rounds: &Rounds| (looks(rounds).real_blur, rounds.laid().apps_real_blur);
    assert_eq!(real(&rounds), (false, false));
    rounds.done(Time(12));
    assert_eq!(real(&rounds), (true, true));
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    assert!(rounds.wish(Wish::RealBlur(W1, false)).is_empty());
    rounds.done(Time(15));
    assert_eq!(real(&rounds), (false, true));
    let standing = rounds.laid();
    rounds.drop_manager(Why::Stopped);
    rounds.take(Time(16), &standing);
    assert_eq!(real(&rounds), (false, false));
}

#[test]
fn a_window_is_kept_on_a_screen_from_its_render_round_until_the_window_manager_goes() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    let keep = Wish::OnlyOn(W1, Some(PlaceId(2)));
    assert_eq!(
        rounds.clone().wish(keep),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    rounds.done(Time(11));
    assert!(rounds.wish(keep).is_empty());
    let on = |rounds: &Rounds| rounds.laid().only_on.get(&W1).copied();
    assert_eq!(on(&rounds), None);
    rounds.done(Time(12));
    assert_eq!(on(&rounds), Some(PlaceId(2)));
    let standing = rounds.laid();
    let mut next = rounds.clone();
    next.drop_manager(Why::Stopped);
    next.take(Time(16), &standing);
    assert_eq!(on(&next), None);
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    assert!(rounds.wish(Wish::OnlyOn(W1, None)).is_empty());
    rounds.done(Time(15));
    assert_eq!(on(&rounds), None);
}

#[test]
fn an_animation_lands_with_its_render_round_and_one_out_of_bounds_drops_the_window_manager() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    let pace = Pace::Spring {
        ms: 300,
        bounce: 10,
    };
    let wish = Wish::Animate(Animation::Move, Some(pace));
    assert_eq!(
        rounds.clone().wish(wish),
        vec![Said::Dropped(Why::WrongRound(Kind::Manage))]
    );
    rounds.done(Time(11));
    assert!(rounds.wish(wish).is_empty());
    assert!(rounds.laid().paces.is_empty());
    rounds.done(Time(12));
    assert_eq!(rounds.laid().paces.get(&Animation::Move), Some(&pace));
    rounds.dirty(Time(13));
    rounds.done(Time(14));
    let wrong = Pace::Spring {
        ms: 300,
        bounce: 51,
    };
    assert_eq!(
        rounds
            .clone()
            .wish(Wish::Animate(Animation::Move, Some(wrong))),
        vec![Said::Dropped(Why::Animation)]
    );
    let mut off = rounds.clone();
    assert!(off.wish(Wish::Animate(Animation::Move, None)).is_empty());
    off.done(Time(15));
    assert!(off.laid().paces.is_empty());
    rounds.done(Time(15));
    let standing = rounds.laid();
    assert_eq!(standing.paces.len(), 1);
    rounds.drop_manager(Why::Stopped);
    rounds.take(Time(16), &standing);
    assert!(rounds.laid().paces.is_empty());
}

#[test]
fn a_held_view_stands_until_it_is_let_go_or_its_screen_goes() {
    let mut rounds = taken();
    let held = View::Held {
        beside: None,
        by: 40,
    };
    let let_go = |ms| View::LetGo {
        speed: 5,
        pace: Pace::Spring { ms, bounce: 0 },
    };
    let mut renders = |wishes: &[Wish], screens: &[Spot], at: u64| {
        rounds.screens(screens, Time(at));
        rounds.dirty(Time(at));
        rounds.done(Time(at + 1));
        for wish in wishes {
            assert_eq!(rounds.wish(*wish), vec![]);
        }
        rounds.done(Time(at + 2));
        rounds.laid().views
    };
    let one = BTreeMap::from([(PlaceId(1), held)]);
    let both = [Wish::View(PlaceId(1), held), Wish::View(PlaceId(7), held)];
    assert_eq!(renders(&both, &[spot(1)], 10), one);
    assert_eq!(renders(&[], &[spot(1)], 20), one);
    let gone = [Wish::View(PlaceId(1), let_go(200))];
    let run = BTreeMap::from([(PlaceId(1), let_go(200))]);
    assert_eq!(renders(&gone, &[spot(1)], 30), run);
    assert_eq!(renders(&[], &[spot(1)], 34), BTreeMap::new());
    assert_eq!(renders(&both, &[spot(1)], 37), one);
    assert_eq!(renders(&[], &[spot(2)], 40), BTreeMap::new());
    rounds.dirty(Time(50));
    rounds.done(Time(51));
    let said = rounds.wish(Wish::View(PlaceId(2), let_go(0)));
    assert_eq!(said, vec![Said::Dropped(Why::Animation)]);
}

#[test]
fn a_row_is_in_the_hand_only_for_the_round_that_says_so() {
    let mut rounds = taken();
    let let_go = |ms| Row::LetGo {
        speed: 5,
        pace: Pace::Spring { ms, bounce: 0 },
    };
    for (at, row) in [(10, Some(Row::Held)), (20, None), (30, Some(let_go(200)))] {
        rounds.dirty(Time(at));
        rounds.done(Time(at + 1));
        if let Some(row) = row {
            assert_eq!(rounds.wish(Wish::Row(PlaceId(1), row)), vec![]);
        }
        rounds.done(Time(at + 2));
        let rows: Vec<Row> = rounds.laid().rows.into_values().collect();
        assert_eq!(rows, Vec::from_iter(row));
    }
    rounds.dirty(Time(50));
    rounds.done(Time(51));
    let said = rounds.wish(Wish::Row(PlaceId(1), let_go(0)));
    assert_eq!(said, vec![Said::Dropped(Why::Animation)]);
}

#[test]
fn an_overview_stays_open_until_it_is_told_to_close() {
    let mut rounds = taken();
    let runs = |open, ms| Overview::Runs {
        open,
        speed: 0,
        pace: Pace::Spring { ms, bounce: 0 },
    };
    let shows = |rounds: &Rounds| rounds.laid().overviews.into_values().next();
    let steps = [
        (
            Some(Overview::Held { by: 9 }),
            Some(Overview::Held { by: 9 }),
        ),
        (None, Some(Overview::Held { by: 9 })),
        (Some(runs(true, 200)), Some(runs(true, 200))),
        (None, Some(Overview::Open)),
        (Some(runs(false, 200)), Some(runs(false, 200))),
        (None, None),
    ];
    for (at, (wish, shown)) in (10..).step_by(10).zip(steps) {
        rounds.dirty(Time(at));
        rounds.done(Time(at + 1));
        if let Some(wish) = wish {
            for place in [1, 9] {
                let said = rounds.wish(Wish::Overview(PlaceId(place), wish));
                assert_eq!(said, vec![]);
            }
        }
        rounds.done(Time(at + 2));
        assert_eq!(shows(&rounds), shown);
        assert!(rounds.laid().overviews.len() < 2);
    }
    rounds.dirty(Time(80));
    rounds.done(Time(81));
    let said = rounds.wish(Wish::Overview(PlaceId(1), runs(true, 0)));
    assert_eq!(said, vec![Said::Dropped(Why::Animation)]);
}

#[test]
fn cards_run_only_in_the_round_that_says_so_and_the_backdrop_stays() {
    let mut rounds = taken();
    let thrown = |ms| Thrown {
        speed: 7,
        pace: Pace::Spring { ms, bounce: 0 },
    };
    let backdrop = |blur, dimming| Backdrop {
        blur,
        dimming,
        color: 0x12_3456,
    };
    rounds.dirty(Time(10));
    rounds.done(Time(11));
    rounds.wish(Wish::CardsRun(PlaceId(1), thrown(200)));
    rounds.wish(Wish::Backdrop(backdrop(20, 40)));
    rounds.done(Time(12));
    let laid = rounds.laid();
    assert_eq!(laid.cards_run.get(&PlaceId(1)), Some(&thrown(200)));
    assert_eq!(laid.backdrop, backdrop(20, 40));
    rounds.dirty(Time(20));
    rounds.done(Time(21));
    rounds.done(Time(22));
    let laid = rounds.laid();
    assert!(laid.cards_run.is_empty());
    assert_eq!(laid.backdrop, backdrop(20, 40));
    let bad = [
        (Wish::CardsRun(PlaceId(1), thrown(0)), Why::Animation),
        (Wish::Backdrop(backdrop(65, 0)), Why::Backdrop),
        (Wish::Backdrop(backdrop(0, 101)), Why::Backdrop),
    ];
    for (wish, why) in bad {
        let mut rounds = rounds.clone();
        rounds.dirty(Time(30));
        rounds.done(Time(31));
        assert_eq!(rounds.wish(wish), vec![Said::Dropped(why)]);
    }
}

#[test]
fn the_pointer_is_brought_once_when_the_render_round_that_asked_is_shown() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    rounds.done(Time(11));
    assert!(
        rounds
            .wish(Wish::Bring(Goal::Screen(PlaceId(1))))
            .is_empty()
    );
    assert!(rounds.wish(Wish::Bring(Goal::Window(W1))).is_empty());
    assert_eq!(rounds.brings(), None);
    assert_eq!(rounds.done(Time(12)).first(), Some(&Said::Shown));
    assert_eq!(rounds.brings(), Some(Goal::Window(W1)));
    assert_eq!(rounds.brings(), None);
    rounds.dirty(Time(20));
    rounds.done(Time(21));
    rounds.wish(Wish::Bring(Goal::Window(W1)));
    rounds.window_closed(W1, Time(22));
    rounds.done(Time(23));
    assert_eq!(rounds.brings(), None);
}

#[test]
fn bringing_the_pointer_belongs_to_the_render_round_and_names_a_window_that_was_told() {
    let mut rounds = taken();
    rounds.window_opened(W1, Time(10));
    let early = rounds.clone().wish(Wish::Bring(Goal::Window(W1)));
    assert_eq!(early, [Said::Dropped(Why::WrongRound(Kind::Manage))]);
    rounds.done(Time(11));
    let never = rounds.wish(Wish::Bring(Goal::Window(WindowId(99))));
    assert_eq!(never, [Said::Dropped(Why::NeverTold(WindowId(99)))]);
}

fn main_told(said: &[Said]) -> Option<Option<PlaceId>> {
    round(said).and_then(|(_, news)| news.main)
}

fn finished(rounds: &mut Rounds) {
    rounds.done(Time(0));
    for _ in 0..8 {
        if rounds.open().is_some() {
            rounds.done(Time(0));
        }
    }
    assert_eq!(rounds.open(), None);
    assert_eq!(rounds.broken(), None);
}

#[test]
fn the_main_screen_is_told_in_the_first_round_and_when_it_is_another_one() {
    let mut rounds = Rounds::new();
    rounds.wants_main(&[PlaceId(2)]);
    rounds.screens(&[spot(1)], Time(0));
    let said = rounds.take(Time(0), &Laid::default());
    assert_eq!(main_told(&said), Some(Some(PlaceId(1))));
    finished(&mut rounds);

    let said = rounds.screens(&[spot(1), spot(2)], Time(0));
    assert_eq!(main_told(&said), Some(Some(PlaceId(2))));
    finished(&mut rounds);

    let said = rounds.dirty(Time(0));
    assert_eq!(main_told(&said), None);
    finished(&mut rounds);

    rounds.wants_main(&[PlaceId(1)]);
    let said = rounds.settle(Time(0));
    assert_eq!(round(&said).unwrap().1.screens, None);
    assert_eq!(main_told(&said), Some(Some(PlaceId(1))));
    rounds.wants_main(&[PlaceId(2)]);
    assert_eq!(rounds.settle(Time(0)), []);
    finished(&mut rounds);
    assert_eq!(rounds.told_main, Some(Some(PlaceId(2))));

    let said = rounds.screens(&[], Time(0));
    assert_eq!(main_told(&said), Some(None));
}

#[test]
fn a_screen_that_only_wobbles_is_not_the_main_one_meanwhile_unless_all_are_dark() {
    let mut rounds = taken();
    rounds.screens(&[spot(1), spot(2)], Time(0));
    finished(&mut rounds);
    rounds.held(&[PlaceId(1)]);
    assert_eq!(rounds.main_screen(), Some(PlaceId(2)));
    rounds.held(&[PlaceId(1), PlaceId(2)]);
    assert_eq!(rounds.main_screen(), Some(PlaceId(1)));
    rounds.held(&[]);
    assert_eq!(rounds.main_screen(), Some(PlaceId(1)));
}

#[test]
fn a_screen_whose_absence_nobody_was_told_keeps_its_age() {
    let all = [spot(1), spot(2)];
    let mut rounds = taken();
    rounds.screens(&all, Time(0));
    finished(&mut rounds);

    rounds.dirty(Time(0));
    rounds.screens(&[spot(2)], Time(0));
    assert_eq!(rounds.main_screen(), Some(PlaceId(2)));
    rounds.screens(&all, Time(0));
    finished(&mut rounds);
    assert_eq!(rounds.main_screen(), Some(PlaceId(1)));

    rounds.screens(&[spot(2)], Time(0));
    finished(&mut rounds);
    rounds.screens(&all, Time(0));
    finished(&mut rounds);
    assert_eq!(rounds.main_screen(), Some(PlaceId(2)));

    rounds.drop_manager(Why::Late);
    rounds.take(Time(0), &Laid::default());
    assert_eq!(rounds.told_main, Some(Some(PlaceId(2))));
}

#[test]
fn without_a_window_manager_every_absence_counts() {
    let all = [spot(1), spot(2)];
    let mut rounds = Rounds::new();
    rounds.screens(&all, Time(0));
    assert_eq!(rounds.main_screen(), Some(PlaceId(1)));
    rounds.screens(&[spot(2)], Time(0));
    rounds.screens(&all, Time(0));
    assert_eq!(rounds.main_screen(), Some(PlaceId(2)));
}

#[test]
fn a_main_screen_that_the_window_manager_never_saw_is_told_once_it_is_lit() {
    let mut rounds = Rounds::new();
    rounds.held(&[PlaceId(1)]);
    rounds.screens(&[spot(1)], Time(0));
    assert_eq!(rounds.main_screen(), Some(PlaceId(1)));
    let said = rounds.take(Time(0), &Laid::default());
    assert_eq!(main_told(&said), Some(None));
    finished(&mut rounds);
    rounds.held(&[]);
    let said = rounds.settle(Time(0));
    assert_eq!(main_told(&said), Some(Some(PlaceId(1))));
    finished(&mut rounds);
    rounds.held(&[PlaceId(1)]);
    assert_eq!(main_told(&rounds.settle(Time(0))), None);
}
