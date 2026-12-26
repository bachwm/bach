use super::LIFTS_AFTER;
use crate::dwindle::Side;
use crate::geometry::{Dir, Rect};
use crate::keys::{Action, Drag};
use crate::master;
use crate::{FLOAT_STEP, KEPT_IN_VIEW, Layout, MAX_WORKSPACE, OutputId, Settings, WindowId, Wm};

type Change = fn(&mut Wm);

const LEFT: Rect = Rect::new(0, 0, 1000, 800);
const RIGHT: Rect = Rect::new(1000, 200, 1200, 600);

fn w(id: u64) -> WindowId {
    WindowId(id)
}

fn round(wm: &mut Wm) {
    let manage = wm.manage();
    for (id, width, height) in &manage.sizes {
        wm.window_dimensions(*id, *width, *height);
    }
    wm.render();
    assert_eq!(wm.broken(), None);
}

fn screen(wm: &mut Wm, id: u64, rect: Rect) {
    let output = OutputId(id);
    wm.output_added(output);
    wm.output_position(output, rect.x, rect.y);
    wm.output_dimensions(output, rect.width, rect.height);
    wm.output_identity(output, format!("screen {id}"));
}

fn with(layout: Layout) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings.gaps_outer = 0;
    settings.gaps_inner = 0;
    settings.layout = layout;
    let mut wm = Wm::new(settings);
    screen(&mut wm, 1, LEFT);
    screen(&mut wm, 2, RIGHT);
    round(&mut wm);
    wm
}

fn open(wm: &mut Wm, id: u64) {
    wm.window_opened(w(id));
    wm.window_identified(w(id), id + 100);
    round(wm);
}

fn act(wm: &mut Wm, action: Action) {
    wm.act(action);
    round(wm);
}

fn wm() -> Wm {
    let mut wm = with(Layout::Dwindle);
    open(&mut wm, 1);
    open(&mut wm, 2);
    act(&mut wm, Action::Workspace(2));
    open(&mut wm, 3);
    act(&mut wm, Action::Workspace(1));
    wm
}

fn grab(wm: &mut Wm, id: u64, drag: Drag) {
    wm.pointer_entered(Some(w(id)));
    wm.pointer_moved();
    wm.drag_wanted(drag);
    round(wm);
    wm.pointer_entered(None);
}

fn pull(wm: &mut Wm, from: (i32, i32), to: (i32, i32)) {
    wm.drag_at(to.0, to.1);
    wm.drag_moved(to.0 - from.0, to.1 - from.1);
    round(wm);
}

fn drop(wm: &mut Wm) {
    wm.drag_released();
    round(wm);
}

fn at(wm: &Wm, id: u64) -> Rect {
    wm.placement(w(id)).unwrap_or_default()
}

#[test]
fn a_tile_dragged_to_another_screen_is_tiled_there_on_the_side_it_is_dropped_on() {
    for (x, dragged, other) in [
        (
            1100,
            Rect::new(1000, 200, 600, 600),
            Rect::new(1600, 200, 600, 600),
        ),
        (
            2100,
            Rect::new(1600, 200, 600, 600),
            Rect::new(1000, 200, 600, 600),
        ),
    ] {
        let mut wm = wm();
        grab(&mut wm, 2, Drag::Move);
        pull(&mut wm, (700, 300), (900, 300));
        assert!(wm.is_floating(w(2)));
        assert_eq!(at(&wm, 1), LEFT);
        assert_eq!(wm.window_workspace(w(2)), Some(1));
        assert_eq!(wm.focused_output(), Some(OutputId(1)));
        pull(&mut wm, (700, 300), (x, 300));
        assert_eq!(wm.window_workspace(w(2)), Some(2));
        assert_eq!(wm.focused_output(), Some(OutputId(2)));
        assert_eq!(wm.focused_window(), Some(w(2)));
        assert_eq!(at(&wm, 2), Rect::new(500 + x - 700, 0, 500, 800));
        drop(&mut wm);
        assert!(!wm.is_floating(w(2)));
        assert_eq!(at(&wm, 2), dragged);
        assert_eq!(at(&wm, 3), other);
        assert_eq!(at(&wm, 1), LEFT);
        assert_eq!(wm.focused_window(), Some(w(2)));
        assert_eq!(wm.focused_output(), Some(OutputId(2)));
    }
}

#[test]
fn a_tile_dropped_on_its_own_screen_goes_beside_the_tile_under_the_pointer() {
    let mut wm = wm();
    open(&mut wm, 4);
    assert_eq!(at(&wm, 2), Rect::new(500, 0, 500, 400));
    grab(&mut wm, 4, Drag::Move);
    pull(&mut wm, (700, 600), (200, 100));
    drop(&mut wm);
    assert_eq!(at(&wm, 4), Rect::new(0, 0, 500, 400));
    assert_eq!(at(&wm, 1), Rect::new(0, 400, 500, 400));
    assert_eq!(at(&wm, 2), Rect::new(500, 0, 500, 800));
}

#[test]
fn a_tile_that_is_only_clicked_stays_in_its_tile() {
    let mut wm = wm();
    let near = LIFTS_AFTER - 1;
    grab(&mut wm, 1, Drag::Move);
    pull(&mut wm, (100, 100), (100 + near, 100 - near));
    assert!(!wm.is_floating(w(1)));
    drop(&mut wm);
    assert_eq!(at(&wm, 1), Rect::new(0, 0, 500, 800));
    assert_eq!(wm.focused_window(), Some(w(1)));
    grab(&mut wm, 1, Drag::Move);
    pull(&mut wm, (100, 100), (100, 100 + LIFTS_AFTER));
    assert!(wm.is_floating(w(1)));
}

#[test]
fn a_floating_window_dragged_to_another_screen_stays_floating_where_it_is_dropped() {
    let mut wm = wm();
    act(&mut wm, Action::Float);
    let before = at(&wm, 2);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (1500, 400));
    drop(&mut wm);
    assert!(wm.is_floating(w(2)));
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    let there = before.moved(800, 100);
    assert_eq!(at(&wm, 2), Rect { y: 200, ..there });
    assert_eq!(at(&wm, 3), RIGHT);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (1500, 400), (700, 300));
    drop(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert_eq!(at(&wm, 2), Rect { y: 100, ..before });
}

#[test]
fn a_window_in_hand_follows_the_pointer_exactly_and_comes_back_in_reach_when_dropped() {
    let mut wm = wm();
    act(&mut wm, Action::Float);
    let before = at(&wm, 2);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (990, 300), (10, 0));
    assert_eq!(at(&wm, 2), before.moved(-980, -300));
    drop(&mut wm);
    let near = Rect {
        x: KEPT_IN_VIEW - before.width,
        y: 0,
        ..before
    };
    assert_eq!(at(&wm, 2), near);
}

#[test]
fn a_window_in_hand_goes_to_the_workspace_that_a_key_shows() {
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (600, 300));
    act(&mut wm, Action::Workspace(5));
    pull(&mut wm, (700, 300), (500, 300));
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert_eq!(at(&wm, 2), Rect::new(300, 0, 500, 800));
    drop(&mut wm);
    assert_eq!(at(&wm, 2), LEFT);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_key_that_sends_the_window_in_hand_away_lets_go_of_it() {
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (600, 300));
    wm.act(Action::SendToWorkspace(5));
    assert_eq!(wm.manage().drag, [false]);
    pull(&mut wm, (700, 300), (500, 300));
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert!(!wm.is_floating(w(2)));
    let mut wm = self::wm();
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (600, 300));
    act(&mut wm, Action::SendToScratchpad(String::new()));
    assert!(wm.is_stowed(w(2)));
    act(&mut wm, Action::Scratchpad(String::new()));
    assert_eq!(at(&wm, 2), Rect::new(250, 100, 500, 600));
}

#[test]
fn a_screen_covered_by_a_fullscreen_window_takes_no_window_from_the_hand() {
    let mut wm = wm();
    wm.fullscreen_requested(w(3), true);
    round(&mut wm);
    act(&mut wm, Action::Workspace(1));
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (1500, 300));
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert!(wm.is_fullscreen(w(3)));
    drop(&mut wm);
    assert_eq!(at(&wm, 2), Rect::new(500, 0, 500, 800));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_held_screen_takes_no_window_from_the_hand() {
    let mut wm = wm();
    wm.output_held(OutputId(2), true);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (1500, 300));
    drop(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
}

#[test]
fn a_tile_resized_with_the_mouse_floats_as_before() {
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Resize);
    assert!(!wm.is_floating(w(2)));
    pull(&mut wm, (700, 300), (1500, 200));
    drop(&mut wm);
    assert!(wm.is_floating(w(2)));
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert_eq!(at(&wm, 2), Rect::new(500, 0, 1300, 700));
}

#[test]
fn a_tile_pinned_or_floated_while_in_hand_stays_floating() {
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (600, 300));
    act(&mut wm, Action::Pin);
    drop(&mut wm);
    assert!(wm.is_pinned(w(2)));
    let mut wm = self::wm();
    grab(&mut wm, 2, Drag::Move);
    act(&mut wm, Action::Float);
    pull(&mut wm, (700, 300), (600, 300));
    drop(&mut wm);
    assert!(wm.is_floating(w(2)));
}

#[test]
fn a_pinned_window_dragged_to_another_screen_is_at_home_there() {
    let mut wm = wm();
    act(&mut wm, Action::Pin);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (1500, 400));
    drop(&mut wm);
    act(&mut wm, Action::Workspace(6));
    assert_eq!(wm.window_workspace(w(2)), Some(6));
    assert_eq!(wm.shown_workspace(OutputId(2)), Some(6));
    act(&mut wm, Action::Workspace(1));
    assert_eq!(wm.window_workspace(w(2)), Some(6));
}

#[test]
fn a_tile_whose_app_closes_in_the_hand_ends_the_drag() {
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (1500, 400));
    wm.window_closed(w(2));
    assert_eq!(wm.manage().drag, [false]);
    assert_eq!(wm.tiled_windows(2), vec![w(3)]);
}

#[test]
fn in_the_master_layout_a_window_goes_where_it_is_dropped_in_the_column() {
    let order = |x: i32, y: i32| {
        let mut wm = with(Layout::Master);
        for id in 1..=4 {
            open(&mut wm, id);
        }
        grab(&mut wm, 4, Drag::Move);
        pull(&mut wm, (700, 700), (x, y));
        drop(&mut wm);
        wm.tiled_windows(1)
    };
    assert_eq!(order(100, 700), [4, 1, 2, 3].map(w));
    assert_eq!(order(700, 100), [1, 4, 2, 3].map(w));
    assert_eq!(order(700, 300), [1, 2, 4, 3].map(w));
    assert_eq!(order(700, 500), [1, 2, 4, 3].map(w));
    assert_eq!(order(700, 650), [1, 2, 3, 4].map(w));
}

#[test]
fn a_window_dropped_beside_a_lonely_master_goes_to_the_side_of_the_pointer() {
    let place = |x: i32| master::dropped(&[w(1)], None, LEFT, 0, master::DEFAULT_SHARE, (x, 10));
    assert_eq!(place(499), Some((w(1), Side::Before)));
    assert_eq!(place(500), Some((w(1), Side::After)));
    let none = master::dropped(&[], None, LEFT, 0, master::DEFAULT_SHARE, (0, 0));
    assert_eq!(none, None);
}

#[test]
fn a_tile_dropped_on_an_empty_screen_fills_it() {
    let mut wm = with(Layout::Dwindle);
    open(&mut wm, 1);
    grab(&mut wm, 1, Drag::Move);
    pull(&mut wm, (100, 300), (1500, 300));
    drop(&mut wm);
    assert_eq!(at(&wm, 1), RIGHT);
    assert_eq!(wm.shown_workspace(OutputId(1)), Some(1));
}

fn click(wm: &mut Wm, id: u64, drag: Drag) {
    grab(wm, id, drag);
    drop(wm);
}

#[test]
fn a_click_with_either_button_leaves_a_window_as_it_is() {
    let maximized_float = |wm: &mut Wm| {
        act(wm, Action::Float);
        act(wm, Action::Resize(Dir::Left));
        act(wm, Action::Maximize);
    };
    let states: [fn(&mut Wm); 4] = [
        |_| {},
        |wm| act(wm, Action::Maximize),
        |wm| act(wm, Action::Float),
        maximized_float,
    ];
    for state in states {
        for drag in [Drag::Move, Drag::Resize] {
            let mut clicked = wm();
            state(&mut clicked);
            let mut left = wm();
            state(&mut left);
            let seen = at(&left, 2);
            click(&mut clicked, 2, drag);
            assert_eq!(at(&clicked, 2), seen);
            assert_eq!(clicked.is_floating(w(2)), left.is_floating(w(2)));
            assert_eq!(clicked.is_maximized(w(2)), left.is_maximized(w(2)));
            if left.is_maximized(w(2)) {
                act(&mut clicked, Action::Maximize);
                act(&mut left, Action::Maximize);
            }
            assert_eq!(at(&clicked, 2), at(&left, 2));
            assert_eq!(at(&clicked, 1), at(&left, 1));
        }
    }
}

#[test]
fn a_maximized_window_comes_along_once_the_pointer_went_far_enough() {
    let mut wm = wm();
    act(&mut wm, Action::Float);
    act(&mut wm, Action::Maximize);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (100, 100), (100 + LIFTS_AFTER - 1, 100));
    assert!(wm.is_maximized(w(2)));
    pull(&mut wm, (100, 100), (100 + LIFTS_AFTER, 100));
    assert!(!wm.is_maximized(w(2)));
    assert_eq!(at(&wm, 2), LEFT.moved(LIFTS_AFTER, 0));
}

#[test]
fn an_arrow_key_that_moves_or_sends_the_window_in_hand_lets_go_of_it() {
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Move);
    wm.act(Action::Move(Dir::Right));
    assert_eq!(wm.manage().drag, [false]);
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    pull(&mut wm, (700, 300), (700 - LIFTS_AFTER, 300));
    drop(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    assert!(!wm.is_floating(w(2)));
    for (key, by) in [
        (Action::Move(Dir::Right), (FLOAT_STEP, 0)),
        (Action::Resize(Dir::Right), (0, 0)),
    ] {
        for first in [0, 30] {
            let mut wm = self::wm();
            act(&mut wm, Action::Float);
            let before = at(&wm, 2);
            grab(&mut wm, 2, Drag::Move);
            pull(&mut wm, (700, 300), (700 - first, 300));
            act(&mut wm, key.clone());
            let there = at(&wm, 2);
            assert_eq!((there.x, there.y), (before.x - first + by.0, before.y));
            assert_eq!(there.width > before.width, by == (0, 0));
            pull(&mut wm, (700, 300), (600, 300));
            drop(&mut wm);
            assert_eq!(at(&wm, 2), there);
        }
    }
}

#[test]
fn a_window_in_hand_that_fills_the_screen_or_tiles_again_is_let_go() {
    let wishes: [fn(&mut Wm); 5] = [
        |wm| act(wm, Action::Fullscreen),
        |wm| act(wm, Action::Maximize),
        |wm| wm.fullscreen_requested(w(2), true),
        |wm| wm.maximize_requested(w(2), true),
        |wm| act(wm, Action::Float),
    ];
    for (which, wish) in wishes.into_iter().enumerate() {
        let mut wm = wm();
        grab(&mut wm, 2, Drag::Move);
        pull(&mut wm, (700, 300), (200, 100));
        wish(&mut wm);
        round(&mut wm);
        assert!(wm.drag.is_none(), "{which}");
        assert!(!wm.is_floating(w(2)));
        assert_eq!(wm.tiled_windows(1), [2, 1].map(w), "{which}");
        let whole = if which == 4 {
            Rect::new(0, 0, 500, 800)
        } else {
            LEFT
        };
        assert_eq!(at(&wm, 2), whole, "{which}");
    }
    let mut wm = wm();
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (700, 300), (600, 300));
    wm.maximize_requested(w(2), false);
    wm.fullscreen_requested(w(2), false);
    assert!(wm.in_hand(w(2)));
}

#[test]
fn a_workspace_moved_to_another_screen_leaves_the_window_in_hand_under_the_pointer() {
    let taken = || {
        let mut wm = wm();
        act(&mut wm, Action::Float);
        let before = at(&wm, 2);
        grab(&mut wm, 2, Drag::Move);
        pull(&mut wm, (700, 300), (690, 300));
        act(&mut wm, Action::MoveWorkspace(Dir::Right));
        assert_eq!(wm.shown_workspace(OutputId(2)), Some(1));
        (wm, before)
    };
    let (mut wm, before) = taken();
    pull(&mut wm, (700, 300), (689, 300));
    let here = wm.shown_workspace(OutputId(1));
    assert_eq!(wm.window_workspace(w(2)), here);
    assert_eq!(at(&wm, 2), before.moved(-11, 0));
    drop(&mut wm);
    assert_eq!(at(&wm, 2), before.moved(-11, 0));
    let (mut wm, before) = taken();
    drop(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert_eq!(at(&wm, 2), before.moved(RIGHT.x - 10, RIGHT.y));
}

#[test]
fn a_workspace_moved_away_before_the_drag_begins_leaves_the_window_under_the_pointer() {
    for (floats, hand) in [(true, 1), (false, LIFTS_AFTER)] {
        let mut wm = wm();
        if floats {
            act(&mut wm, Action::Float);
        }
        let before = at(&wm, 2);
        grab(&mut wm, 2, Drag::Move);
        wm.drag_at(700, 300);
        act(&mut wm, Action::MoveWorkspace(Dir::Right));
        assert_eq!(wm.screen_id(w(2)), Some(OutputId(2)));
        assert!(RIGHT.contains(at(&wm, 2).x, at(&wm, 2).y));
        pull(&mut wm, (700, 300), (700 + hand, 300));
        let here = wm.shown_workspace(OutputId(1));
        assert_eq!(wm.window_workspace(w(2)), here);
        assert_eq!(at(&wm, 2), before.moved(hand, 0));
    }
}

#[test]
fn a_window_taken_by_its_menu_keeps_its_distance_from_the_pointer() {
    let mut wm = wm();
    act(&mut wm, Action::Float);
    let before = at(&wm, 2);
    assert!(!before.contains(5, 5));
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (5, 5), (6, 7));
    assert_eq!(at(&wm, 2), before.moved(1, 2));
}

#[test]
fn a_window_taken_again_before_the_end_of_the_last_drag_was_told_ends_it_and_begins_anew() {
    let again: [fn(&mut Wm); 2] = [
        |wm| wm.drag_wanted(Drag::Move),
        |wm| wm.drag_requested(w(2), Drag::Move, 0),
    ];
    for again in again {
        let mut wm = wm();
        act(&mut wm, Action::Float);
        let before = at(&wm, 2);
        grab(&mut wm, 2, Drag::Move);
        wm.pointer_entered(Some(w(2)));
        wm.pointer_moved();
        wm.drag_released();
        again(&mut wm);
        assert_eq!(wm.manage().drag, [false, true]);
        wm.render();
        assert!(wm.manage().drag.is_empty());
        wm.render();
        pull(&mut wm, (700, 300), (720, 300));
        assert_eq!(at(&wm, 2), before.moved(20, 0));
        wm.drag_released();
        assert_eq!(wm.manage().drag, [false]);
    }
}

#[test]
fn a_resize_goes_on_when_its_window_or_its_screen_goes_elsewhere() {
    let changes: [(Change, (i32, i32)); 2] = [
        (
            |wm| act(wm, Action::MoveWorkspace(Dir::Right)),
            (RIGHT.x, RIGHT.y),
        ),
        (|wm| wm.output_position(OutputId(1), -1000, 50), (-1000, 50)),
    ];
    for (change, (x, y)) in changes {
        for first in [0, -50] {
            let mut wm = wm();
            act(&mut wm, Action::Float);
            act(&mut wm, Action::Move(Dir::Left));
            let before = at(&wm, 2);
            grab(&mut wm, 2, Drag::Resize);
            wm.drag_moved(first, 0);
            round(&mut wm);
            change(&mut wm);
            wm.drag_at(500, 700);
            round(&mut wm);
            let narrower = |by: i32| Rect {
                width: before.width - by,
                ..before.moved(x, y)
            };
            assert_eq!(at(&wm, 2), narrower(-first));
            wm.drag_moved(-60, 0);
            round(&mut wm);
            assert_eq!(at(&wm, 2), narrower(60));
        }
    }
}

#[test]
fn a_resize_that_begins_while_its_window_is_out_of_sight_keeps_the_other_edges() {
    let changes: [(Change, Change); 2] = [
        (
            |wm| wm.output_held(OutputId(1), true),
            |wm| wm.output_held(OutputId(1), false),
        ),
        (
            |wm| {
                wm.act(Action::Workspace(5));
                wm.output_position(OutputId(1), -40, 0);
            },
            |wm| {
                wm.output_position(OutputId(1), 0, 0);
                wm.act(Action::Workspace(1));
            },
        ),
    ];
    for (goes, comes) in changes {
        for floats in [true, false] {
            let mut wm = wm();
            if floats {
                act(&mut wm, Action::Float);
                act(&mut wm, Action::Move(Dir::Left));
            }
            let before = at(&wm, 2);
            grab(&mut wm, 2, Drag::Resize);
            wm.drag_at(700, 300);
            round(&mut wm);
            goes(&mut wm);
            wm.drag_at(1500, 400);
            round(&mut wm);
            pull(&mut wm, (1500, 400), (1490, 400));
            drop(&mut wm);
            comes(&mut wm);
            round(&mut wm);
            let wanted = Rect {
                width: before.width - 10,
                ..before
            };
            assert_eq!(at(&wm, 2), wanted);
        }
    }
}

#[test]
fn the_window_in_hand_is_above_the_windows_of_every_screen_and_below_a_fullscreen_one() {
    for (from, to, held, other) in [(1, 2, 2, 3), (2, 1, 3, 2)] {
        let mut wm = wm();
        act(&mut wm, Action::Workspace(from));
        wm.window_opened(w(9));
        wm.window_identified(w(9), 109);
        wm.window_parent(w(9), Some(w(held)));
        round(&mut wm);
        act(&mut wm, Action::Workspace(to));
        open(&mut wm, 5);
        act(&mut wm, Action::Float);
        grab(&mut wm, held, Drag::Move);
        let ends = |wm: &Wm| wm.stack().into_iter().rev().take(2).collect::<Vec<_>>();
        assert_eq!(ends(&wm) == [9, held].map(w), from > to);
        pull(&mut wm, (700, 300), (700 + LIFTS_AFTER, 300));
        assert_eq!(ends(&wm), [9, held].map(w));
        let over_there = if to == 2 { 1100 } else { 100 };
        wm.drag_at(over_there, 300);
        round(&mut wm);
        assert_eq!(wm.window_workspace(w(held)), Some(to));
        assert_eq!(wm.window_workspace(w(9)), Some(from));
        assert_eq!(ends(&wm), [9, held].map(w));
        act(&mut wm, Action::Workspace(to));
        wm.drag_at(if to == 2 { 100 } else { 1100 }, 300);
        round(&mut wm);
        assert_eq!(ends(&wm), [9, held].map(w));
        wm.fullscreen_requested(w(other), true);
        round(&mut wm);
        assert_eq!(wm.stack().last(), Some(&w(other)));
        assert_eq!(wm.stack().iter().rev().nth(2), Some(&w(held)));
    }
}

#[test]
fn a_tile_dropped_in_the_gaps_shares_the_nearest_tile_in_sight() {
    let tiled = |point: (i32, i32)| {
        let mut tree = crate::dwindle::Dwindle::default();
        for id in 1..=3 {
            tree.insert(w(id), Some(w(id - 1)));
        }
        tree.drop_at(w(4), None, LEFT, 20, point);
        tree.layout(LEFT, 0)
            .into_iter()
            .find(|tile| tile.window == w(4))
            .map(|tile| tile.rect)
    };
    assert_eq!(tiled((501, 400)), Some(Rect::new(0, 400, 500, 400)));
    assert_eq!(tiled((499, 390)), Some(Rect::new(0, 0, 500, 400)));
    assert_eq!(tiled((509, 396)), Some(Rect::new(500, 0, 250, 400)));
    assert_eq!(tiled((754, 100)), Some(Rect::new(500, 0, 250, 400)));
    assert_eq!(tiled((755, 100)), Some(Rect::new(750, 0, 250, 400)));
}

#[test]
fn the_shape_in_sight_says_whether_a_tile_is_shared_side_by_side() {
    let area = Rect::new(0, 0, 1602, 800);
    let tiled = |gap: i32, point: (i32, i32)| {
        let mut tree = crate::dwindle::Dwindle::default();
        tree.insert(w(1), None);
        tree.insert(w(2), Some(w(1)));
        tree.drop_at(w(3), None, area, gap, point);
        let tiles = tree.layout(area, 0);
        let tile = tiles.iter().find(|tile| tile.window == w(3));
        tile.map(|tile| tile.rect)
    };
    assert_eq!(tiled(20, (10, 790)), Some(Rect::new(0, 400, 801, 400)));
    assert_eq!(tiled(20, (780, 10)), Some(Rect::new(0, 0, 801, 400)));
    assert_eq!(tiled(0, (10, 790)), Some(Rect::new(0, 0, 400, 800)));
}

#[test]
fn an_arrow_key_that_ends_a_drag_goes_by_where_the_tile_was_dropped() {
    let moved = |released: Option<bool>| {
        let mut wm = wm();
        grab(&mut wm, 2, Drag::Move);
        pull(&mut wm, (510, 300), (480, 300));
        if let Some(round_between) = released {
            wm.drag_released();
            if round_between {
                round(&mut wm);
            }
            assert_eq!(wm.tiled_windows(1), [2, 1].map(w));
        }
        act(&mut wm, Action::Move(Dir::Right));
        assert!(!wm.is_floating(w(2)));
        (wm.window_workspace(w(2)), at(&wm, 2), at(&wm, 1))
    };
    let right_half = Rect::new(500, 0, 500, 800);
    let swapped = (Some(1), right_half, Rect::new(0, 0, 500, 800));
    for released in [Some(true), Some(false), None] {
        assert_eq!(moved(released), swapped, "{released:?}");
    }
}

#[test]
fn a_tile_dropped_on_a_maximized_one_shares_the_tile_in_sight() {
    let dropped = |layout: Layout, big: u64, point: (i32, i32)| {
        let mut wm = with(layout);
        open(&mut wm, 1);
        open(&mut wm, 2);
        act(&mut wm, Action::Workspace(2));
        open(&mut wm, 3);
        open(&mut wm, 4);
        wm.maximize_requested(w(big), true);
        round(&mut wm);
        act(&mut wm, Action::Workspace(1));
        grab(&mut wm, 2, Drag::Move);
        pull(&mut wm, (700, 300), point);
        assert_eq!(at(&wm, big), RIGHT);
        drop(&mut wm);
        assert!(!wm.is_maximized(w(big)));
        (wm.tiled_windows(2), at(&wm, 2))
    };
    let (left, right) = ((1100, 300), (2100, 300));
    let half = |x: i32| Rect::new(x, 200, 300, 600);
    for (big, point, order, there) in [
        (3, left, [2, 3, 4], half(1000)),
        (3, right, [3, 2, 4], half(1300)),
        (4, left, [3, 2, 4], half(1600)),
        (4, right, [3, 4, 2], half(1900)),
    ] {
        let wanted = (order.map(w).to_vec(), there);
        assert_eq!(dropped(Layout::Dwindle, big, point), wanted);
    }
    for (big, point, order) in [
        (3, (2100, 700), [2, 3, 4]),
        (4, (1100, 300), [3, 2, 4]),
        (4, (1100, 700), [3, 4, 2]),
    ] {
        let (windows, _) = dropped(Layout::Master, big, point);
        assert_eq!(windows, order.map(w));
    }
    for (big, point, order) in [
        (3, left, [2, 3, 4]),
        (3, right, [3, 2, 4]),
        (4, left, [3, 2, 4]),
        (4, right, [3, 4, 2]),
    ] {
        let (windows, _) = dropped(Layout::Scrolling, big, point);
        assert_eq!(windows, order.map(w));
    }
}

#[test]
fn a_window_dropped_on_a_monitor_in_the_round_in_which_it_came_lands_there() {
    for floats in [false, true] {
        let mut wm = wm();
        if floats {
            act(&mut wm, Action::Float);
        }
        grab(&mut wm, 2, Drag::Move);
        pull(&mut wm, (700, 300), (690, 300));
        let before = at(&wm, 2);
        screen(&mut wm, 3, Rect::new(2200, 0, 1000, 800));
        wm.drag_at(2700, 300);
        wm.drag_moved(2000, 0);
        wm.drag_released();
        round(&mut wm);
        let there = wm.shown_workspace(OutputId(3));
        assert!(there.is_some());
        assert_eq!(wm.window_workspace(w(2)), there);
        let filled = Rect::new(2200, 0, 1000, 800);
        let wanted = if floats {
            before.moved(2010, 0)
        } else {
            filled
        };
        assert_eq!(at(&wm, 2), wanted);
    }
}

#[test]
fn a_window_dropped_on_a_monitor_in_the_round_in_which_a_workspace_comes_free_for_it_lands_there() {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings.ties = (2..=MAX_WORKSPACE)
        .map(|number| (number, "screen 1".to_string()))
        .collect();
    let mut wm = Wm::new(settings);
    screen(&mut wm, 1, LEFT);
    round(&mut wm);
    act(&mut wm, Action::Workspace(1));
    open(&mut wm, 1);
    act(&mut wm, Action::Workspace(2));
    open(&mut wm, 2);
    screen(&mut wm, 2, RIGHT);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(OutputId(2)), None);
    grab(&mut wm, 2, Drag::Move);
    wm.window_closed(w(1));
    wm.drag_at(1500, 400);
    wm.drag_moved(1000, 0);
    drop(&mut wm);
    assert_eq!(wm.shown_workspace(OutputId(2)), Some(1));
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert_eq!(wm.focused_output(), Some(OutputId(2)));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_dropped_on_a_monitor_as_its_workspace_goes_to_the_one_it_is_tied_to_stays_there() {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.ties = std::iter::once((3, "screen 2".to_string())).collect();
    let mut wm = Wm::new(settings);
    screen(&mut wm, 1, LEFT);
    round(&mut wm);
    act(&mut wm, Action::Workspace(3));
    open(&mut wm, 1);
    wm.output_held(OutputId(1), true);
    round(&mut wm);
    screen(&mut wm, 2, RIGHT);
    round(&mut wm);
    act(&mut wm, Action::Workspace(1));
    open(&mut wm, 2);
    grab(&mut wm, 2, Drag::Move);
    pull(&mut wm, (1500, 400), (1520, 400));
    assert_eq!(wm.shown_workspace(OutputId(1)), Some(3));
    wm.output_held(OutputId(1), false);
    wm.drag_at(500, 400);
    wm.drag_moved(-1000, 0);
    drop(&mut wm);
    assert_eq!(wm.screen_id(w(1)), Some(OutputId(2)));
    assert_eq!(wm.screen_id(w(2)), Some(OutputId(1)));
    assert_eq!(wm.focused_output(), Some(OutputId(1)));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_in_hand_whose_monitor_goes_in_the_round_of_its_drop_lands_under_the_pointer() {
    let mut wm = wm();
    act(&mut wm, Action::Workspace(2));
    act(&mut wm, Action::Float);
    grab(&mut wm, 3, Drag::Move);
    pull(&mut wm, (1500, 500), (1510, 500));
    let before = at(&wm, 3);
    wm.output_removed(OutputId(2));
    wm.drag_at(500, 400);
    wm.drag_released();
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(3)), wm.shown_workspace(OutputId(1)));
    let wanted = before.moved(-1010, -100);
    assert_eq!(at(&wm, 3), wanted);
}

#[test]
fn a_click_during_which_its_screen_moves_changes_nothing_and_a_drag_goes_on_from_there() {
    let states: [fn(&mut Wm); 3] = [
        |wm| act(wm, Action::Maximize),
        |wm| {
            act(wm, Action::Float);
            act(wm, Action::Maximize);
        },
        |wm| act(wm, Action::Float),
    ];
    for state in states {
        let shifted = |hand: i32| {
            let mut wm = wm();
            state(&mut wm);
            grab(&mut wm, 2, Drag::Move);
            wm.output_position(OutputId(1), -100, 0);
            wm.drag_at(600 + hand, 300);
            if hand != 0 {
                wm.drag_moved(hand, 0);
            }
            round(&mut wm);
            wm
        };
        let mut left = wm();
        state(&mut left);
        let mut clicked = shifted(0);
        assert_eq!(at(&clicked, 2), at(&left, 2).moved(-100, 0));
        assert_eq!(clicked.is_maximized(w(2)), left.is_maximized(w(2)));
        let dragged = shifted(20);
        assert!(!dragged.is_maximized(w(2)));
        assert_eq!(at(&dragged, 2), at(&left, 2).moved(-80, 0));
        drop(&mut clicked);
        if left.is_maximized(w(2)) {
            act(&mut clicked, Action::Maximize);
            act(&mut left, Action::Maximize);
        }
        assert_eq!(clicked.is_floating(w(2)), left.is_floating(w(2)));
        assert_eq!(at(&clicked, 2), at(&left, 2).moved(-100, 0));
    }
}

#[test]
fn a_click_whose_screen_goes_or_changes_its_size_moves_nothing_until_the_hand_does() {
    let there = (1500, 400);
    let changes: [(Change, (i32, i32), Rect); 3] = [
        (
            |wm| wm.output_held(OutputId(1), true),
            there,
            Rect::new(1250, 0, 500, 800),
        ),
        (
            |wm| wm.output_removed(OutputId(1)),
            there,
            Rect::new(1250, 0, 500, 800),
        ),
        (
            |wm| wm.output_dimensions(OutputId(1), 500, 400),
            (350, 150),
            Rect::new(250, 0, 250, 400),
        ),
    ];
    for (change, (x, y), stood) in changes {
        let mut wm = wm();
        grab(&mut wm, 2, Drag::Move);
        wm.drag_at(700, 300);
        round(&mut wm);
        change(&mut wm);
        wm.drag_at(x, y);
        round(&mut wm);
        assert!(!wm.is_floating(w(2)));
        assert_eq!(wm.window_workspace(w(2)), Some(1));
        wm.drag_at(x + 20, y);
        wm.drag_moved(20, 0);
        round(&mut wm);
        assert!(wm.in_hand(w(2)));
        assert_eq!(at(&wm, 2), stood.moved(20, 0));
    }
}

#[test]
fn a_click_on_the_part_of_a_window_that_reaches_over_a_screen_that_goes_moves_nothing() {
    let mut wm = with(Layout::Dwindle);
    open(&mut wm, 1);
    act(&mut wm, Action::Float);
    grab(&mut wm, 1, Drag::Move);
    pull(&mut wm, (500, 400), (900, 400));
    drop(&mut wm);
    let before = at(&wm, 1);
    assert!(before.right() > RIGHT.x);
    grab(&mut wm, 1, Drag::Move);
    wm.drag_at(1050, 400);
    round(&mut wm);
    wm.output_removed(OutputId(2));
    wm.drag_at(500, 400);
    round(&mut wm);
    assert_eq!(at(&wm, 1), before);
    wm.drag_at(503, 400);
    wm.drag_moved(3, 0);
    round(&mut wm);
    assert_eq!(at(&wm, 1), before.moved(3, 0));
}

#[test]
fn a_screen_that_moves_before_the_drag_begins_moves_its_start_along() {
    for (hand, floats) in [(1, true), (1, false), (LIFTS_AFTER, false)] {
        let mut wm = wm();
        if floats {
            act(&mut wm, Action::Float);
        }
        let before = at(&wm, 2).moved(-300, 0);
        wm.pointer_entered(Some(w(2)));
        wm.pointer_moved();
        wm.drag_wanted(Drag::Move);
        wm.manage();
        wm.output_position(OutputId(1), -300, 0);
        wm.drag_at(400 + hand, 300);
        wm.drag_moved(hand, 0);
        round(&mut wm);
        let goes = floats || hand == LIFTS_AFTER;
        assert_eq!(wm.in_hand(w(2)), goes);
        assert_eq!(at(&wm, 2), before.moved(if goes { hand } else { 0 }, 0));
    }
}

#[test]
fn in_the_column_the_half_of_the_window_in_sight_counts() {
    let windows = [1, 2, 3].map(w);
    let share = master::DEFAULT_SHARE;
    let place =
        |gap: i32, point: (i32, i32)| master::dropped(&windows, None, LEFT, gap, share, point);
    assert_eq!(place(5, (700, 197)), Some((w(2), Side::Before)));
    assert_eq!(place(5, (700, 199)), Some((w(2), Side::After)));
    assert_eq!(place(0, (700, 199)), Some((w(2), Side::Before)));
    assert_eq!(place(40, (485, 500)), Some((w(1), Side::Before)));
    assert_eq!(place(40, (515, 500)), Some((w(3), Side::Before)));
    assert_eq!(place(40, (700, 395)), Some((w(2), Side::After)));
    assert_eq!(place(40, (700, 405)), Some((w(3), Side::Before)));
}

#[test]
fn an_app_that_wants_to_be_maximized_behind_the_focus_does_not_catch_what_is_dropped() {
    let dropped = |asks: bool| {
        let mut wm = with(Layout::Dwindle);
        for id in 1..=4 {
            open(&mut wm, id);
        }
        grab(&mut wm, 3, Drag::Move);
        pull(&mut wm, (900, 700), (850, 650));
        round(&mut wm);
        wm.fullscreen_requested(w(1), true);
        if asks {
            wm.maximize_requested(w(2), true);
            assert_eq!(wm.focused_window(), Some(w(1)));
        }
        wm.drag_at(100, 100);
        drop(&mut wm);
        round(&mut wm);
        [1, 2, 3, 4].map(|id| at(&wm, id))
    };
    assert_eq!(dropped(true), dropped(false));
}
