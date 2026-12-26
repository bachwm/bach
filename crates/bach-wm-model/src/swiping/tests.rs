use super::*;
use crate::geometry::{Dir, Rect};
use crate::keys::{Action, KEY_0, LOGO};
use crate::rules::{Match, Place, Rule, Wanted};
use crate::tests::{add_output, at, o, open, press, round, w, wm};
use crate::{Manage, PointerTo, Render};

const WIDE: i32 = 1920;
const HIGH: i32 = 1080;

fn on_three() -> Wm {
    let mut wm = wm();
    for number in 1..=3 {
        press(&mut wm, KEY_0 + number, LOGO);
        open(&mut wm, u64::from(number));
    }
    press(&mut wm, KEY_0 + 2, LOGO);
    wm
}

fn moves(wm: &mut Wm, dy: f64) -> (Manage, Render) {
    wm.time_is(wm.now + Duration::from_millis(200));
    wm.swipe_passed(wm.now, 0.0, dy);
    round(wm)
}

fn lifts(wm: &mut Wm, dy: f64, cancelled: bool) {
    wm.time_is(wm.now + Duration::from_millis(200));
    wm.swipe_passed(wm.now, 0.0, dy);
    wm.swipe_ended(cancelled);
}

fn held(beside: Option<u32>, by: i32) -> Vec<(OutputId, View)> {
    vec![(o(1), View::Held { beside, by })]
}

fn let_go(speed: i32) -> Vec<(OutputId, View)> {
    let (ms, bounce) = LETS_GO;
    vec![(o(1), View::LetGo { speed, ms, bounce })]
}

#[test]
fn the_view_goes_with_the_fingers_to_the_workspace_on_either_side() {
    let mut wm = on_three();
    wm.swipe_began();
    assert_eq!(moves(&mut wm, -9.0).1.views, []);
    assert_eq!(moves(&mut wm, -10.0).1.views, held(None, 0));
    let (manage, render) = moves(&mut wm, -160.0);
    assert_eq!(render.views, held(Some(3), HIGH / 2));
    assert_eq!((render.shown, manage.focus), (vec![], None));
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    assert_eq!(moves(&mut wm, -160.0).1.views, []);
    assert_eq!(moves(&mut wm, 140.0).1.views, held(Some(1), -HIGH / 2));
    assert_eq!(moves(&mut wm, 5000.0).1.views, held(Some(1), -HIGH));
}

#[test]
fn a_swipe_past_the_middle_changes_the_workspace_and_a_shorter_one_goes_back() {
    for (dy, cancelled, shows) in [
        (-165.0, false, 3),
        (-155.0, false, 2),
        (165.0, false, 1),
        (-300.0, true, 2),
    ] {
        let mut wm = on_three();
        wm.swipe_began();
        moves(&mut wm, dy);
        lifts(&mut wm, dy, cancelled);
        assert_eq!(round(&mut wm).1.views, let_go(0), "{dy}");
        assert_eq!(wm.shown_workspace(o(1)), Some(shows), "{dy}");
        assert_eq!(wm.focused_window(), Some(w(u64::from(shows))));
        assert_eq!(round(&mut wm).1.views, []);
    }
}

#[test]
fn a_quick_flick_is_enough_and_one_turned_back_at_the_end_is_none() {
    for (to, shows, sign) in [([-30.0, -70.0], 3, 1), ([-250.0, -190.0], 2, -1)] {
        for rounds_between in [true, false] {
            let mut wm = on_three();
            wm.swipe_began();
            let view = |wm: &mut Wm| round(wm).1.views;
            for (dy, ms) in to.into_iter().zip([40, 80]) {
                wm.swipe_passed(Duration::from_millis(ms), 1.0, dy);
                if rounds_between {
                    view(&mut wm);
                }
            }
            if !rounds_between {
                view(&mut wm);
            }
            wm.swipe_ended(false);
            let speed = (to[0] - to[1]) / SWIPE_ACROSS / 0.04 * f64::from(HIGH);
            assert_eq!(view(&mut wm), let_go(units(speed)));
            assert_eq!(units(speed).signum(), sign);
            assert_eq!(wm.shown_workspace(o(1)), Some(shows));
        }
    }
}

#[test]
fn past_the_last_workspace_the_view_gives_a_little_and_goes_back() {
    let mut wm = on_three();
    press(&mut wm, KEY_0 + 3, LOGO);
    wm.swipe_began();
    assert_eq!(moves(&mut wm, -160.0).1.views, held(None, HIGH / 12));
    assert_eq!(moves(&mut wm, -900.0).1.views, held(None, HIGH / 6));
    wm.swipe_ended(false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
}

#[test]
fn only_the_workspaces_of_the_screen_in_focus_count() {
    let mut wm = on_three();
    add_output(&mut wm, 2, Rect::new(WIDE, 0, 1000, 800));
    round(&mut wm);
    wm.pointer_arrived(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(4));
    wm.swipe_began();
    let view = View::Held {
        beside: None,
        by: -67,
    };
    assert_eq!(moves(&mut wm, 160.0).1.views, [(o(2), view)]);
    wm.swipe_ended(false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(4));
}

#[test]
fn a_swipe_to_the_side_does_nothing_without_a_strip_even_when_it_turns() {
    for layout in [Layout::Dwindle, Layout::Master] {
        let mut wm = on_three();
        wm.settings.layout = layout;
        wm.swipe_began();
        wm.swipe_passed(wm.now, 12.0, -8.0);
        assert_eq!(moves(&mut wm, -300.0).1.views, []);
        wm.swipe_ended(false);
        assert_eq!(round(&mut wm).1.rows, []);
        assert_eq!(wm.shown_workspace(o(1)), Some(2));
    }
}

#[test]
fn a_key_takes_the_view_from_the_hand() {
    let mut wm = on_three();
    wm.swipe_began();
    moves(&mut wm, -160.0);
    wm.act(Action::Workspace(1));
    assert_eq!(round(&mut wm).1.views, let_go(0));
    assert_eq!(moves(&mut wm, -300.0).1.views, []);
    wm.swipe_ended(false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn a_new_swipe_right_after_the_last_waits_for_the_round_that_lets_go() {
    let mut wm = on_three();
    wm.swipe_began();
    moves(&mut wm, -200.0);
    lifts(&mut wm, -200.0, false);
    wm.swipe_began();
    wm.swipe_passed(wm.now, 0.0, 70.0);
    let render = round(&mut wm).1;
    assert_eq!((render.views, render.again), (let_go(0), true));
    let by = units(-0.2 * f64::from(HIGH));
    let render = round(&mut wm).1;
    assert_eq!((render.views, render.again), (held(Some(2), by), false));
}

#[test]
fn the_windows_beside_get_their_sizes_and_places_while_they_stay_hidden() {
    let mut wm = on_three();
    wm.output_free(o(1), Rect::new(0, 40, WIDE, 1000));
    round(&mut wm);
    let sized = |plan: &Manage| plan.sizes.iter().map(|(id, ..)| *id).collect::<Vec<_>>();
    wm.swipe_began();
    let (manage, render) = moves(&mut wm, -100.0);
    assert_eq!(sized(&manage), [w(3)]);
    assert_eq!(render.positions, [(w(3), 10, 50)]);
    assert_eq!((render.shown, wm.placement(w(3))), (vec![], None));
    let (manage, render) = moves(&mut wm, 100.0);
    assert_eq!(sized(&manage), [w(1)]);
    assert_eq!(render.positions, [(w(1), 10, 50)]);
}

#[test]
fn a_pinned_window_is_on_no_workspace_while_the_view_is_held() {
    for commits in [true, false] {
        let mut wm = on_three();
        open(&mut wm, 9);
        wm.act(Action::Float);
        wm.act(Action::Pin);
        round(&mut wm);
        assert!(wm.is_pinned(w(9)));
        wm.swipe_began();
        let (_, render) = moves(&mut wm, -200.0);
        assert_eq!(render.window_workspaces, [(w(9), None)]);
        lifts(&mut wm, -200.0, !commits);
        let (_, render) = round(&mut wm);
        let on = if commits { 3 } else { 2 };
        assert_eq!(render.window_workspaces, [(w(9), Some(on))]);
        assert!(at(&wm, 9).width > 0);
    }
}

#[test]
fn without_motion_only_the_end_counts_and_off_means_nothing() {
    for (fingers, shows) in [(Some(3), 3), (None, 2)] {
        let mut wm = on_three();
        wm.settings.motion = Motion::Off;
        wm.settings.workspace_swipe = fingers;
        wm.swipe_began();
        assert_eq!(moves(&mut wm, -200.0).1.views, []);
        lifts(&mut wm, -200.0, false);
        assert_eq!(round(&mut wm).1.views, []);
        assert_eq!(wm.shown_workspace(o(1)), Some(shows));
    }
}

#[test]
fn a_view_let_go_runs_at_the_pace_of_a_change_when_that_is_a_spring() {
    let mut wm = on_three();
    let spring = Pace::Spring {
        ms: 450,
        bounce: 12,
    };
    wm.settings.animations.workspace = Some(spring);
    wm.swipe_began();
    moves(&mut wm, -50.0);
    lifts(&mut wm, -50.0, false);
    let view = View::LetGo {
        speed: 0,
        ms: 450,
        bounce: 12,
    };
    assert_eq!(round(&mut wm).1.views, [(o(1), view)]);
}

#[test]
fn a_floating_window_never_shown_before_gets_its_place_when_its_workspace_is_beside() {
    let mut wm = on_three();
    let mut settings = wm.settings().clone();
    settings.rules = vec![Rule {
        matches: vec![Match {
            app_id: Some("chat".to_string()),
            ..Match::default()
        }],
        wanted: Wanted {
            place: Some(Place::Workspace(3)),
            focus: Some(false),
            float: Some(true),
            ..Wanted::default()
        },
        ..Rule::default()
    }];
    wm.settings_changed(settings);
    round(&mut wm);
    wm.window_opened(w(7));
    wm.window_app_id(w(7), Some("chat".to_string()));
    round(&mut wm);
    wm.window_dimensions(w(7), 400, 200);
    assert_eq!(round(&mut wm).1.positions, []);
    wm.swipe_began();
    let (_, render) = moves(&mut wm, -100.0);
    let place = (w(7), (WIDE - 400) / 2, (1080 - 200) / 2);
    assert_eq!(render.positions, [place]);
    assert_eq!((render.shown, wm.placement(w(7))), (vec![], None));
}

#[test]
fn only_the_way_since_the_last_turn_gives_the_speed() {
    for (steps, shows) in [
        (
            vec![(-70, 10), (-160, 35), (-220, 60), (-205, 80), (-180, 100)],
            2,
        ),
        (vec![(-100, 10), (-20, 40), (-40, 60), (-90, 100)], 3),
        (vec![(-30, 10), (-60, 30), (-90, 50), (-88, 58)], 3),
    ] {
        let mut wm = on_three();
        wm.swipe_began();
        for (dy, ms) in &steps {
            wm.swipe_passed(Duration::from_millis(*ms), 0.0, f64::from(*dy));
        }
        let (dy, ms) = steps[steps.len() - 1];
        wm.swipe_passed(Duration::from_millis(ms + 5), 0.0, f64::from(dy));
        wm.swipe_ended(false);
        round(&mut wm);
        assert_eq!(wm.shown_workspace(o(1)), Some(shows), "{steps:?}");
    }
}

#[test]
fn the_mouse_goes_along_with_a_swipe_that_changes_the_workspace() {
    for (dy, cancelled, to) in [
        (-165.0, false, Some(3)),
        (-155.0, false, None),
        (-300.0, true, None),
    ] {
        let mut wm = on_three();
        wm.swipe_began();
        assert_eq!(moves(&mut wm, dy).1.pointer, None);
        lifts(&mut wm, dy, cancelled);
        let to = to.map(|id| PointerTo::Window(w(id)));
        assert_eq!(round(&mut wm).1.pointer, to, "{dy}");
        assert_eq!(round(&mut wm).1.pointer, None);
    }
}

#[test]
fn a_mouse_that_goes_to_another_screen_ends_the_swipe_and_takes_none_along() {
    for waits in [false, true] {
        let mut wm = on_three();
        add_output(&mut wm, 2, Rect::new(WIDE, 0, 1000, 800));
        round(&mut wm);
        wm.pointer_arrived(o(2));
        press(&mut wm, KEY_0 + 5, LOGO);
        open(&mut wm, 5);
        press(&mut wm, KEY_0 + 4, LOGO);
        open(&mut wm, 4);
        press(&mut wm, KEY_0 + 2, LOGO);
        let shown = |wm: &Wm| [o(1), o(2)].map(|on| wm.shown_workspace(on));
        assert_eq!(shown(&wm), [Some(2), Some(4)]);
        wm.swipe_began();
        if !waits {
            moves(&mut wm, -190.0);
        }
        wm.pointer_entered(Some(w(4)));
        wm.pointer_moved();
        lifts(&mut wm, -190.0, false);
        assert_eq!(round(&mut wm).1.pointer, None);
        assert_eq!(shown(&wm), [Some(2), Some(4)]);
        assert_eq!(wm.focused_window(), Some(w(4)));
    }
}

fn strip(ids: std::ops::RangeInclusive<u64>) -> Wm {
    let mut wm = wm();
    wm.settings.layout = Layout::Scrolling;
    wm.settings.gaps_inner = 10;
    wm.settings.look.border.width = 0;
    round(&mut wm);
    for id in ids {
        open(&mut wm, id);
    }
    wm
}

fn xs(wm: &Wm) -> Vec<i32> {
    let windows = wm.tiled_windows(wm.shown_workspace(o(1)).unwrap());
    windows
        .into_iter()
        .map(|id| wm.placement(id).unwrap().x)
        .collect()
}

fn pulls(wm: &mut Wm, dx: f64) -> Render {
    wm.time_is(wm.now + Duration::from_millis(200));
    wm.swipe_passed(wm.now, dx, 0.0);
    round(wm).1
}

fn drops(wm: &mut Wm, dx: f64, cancelled: bool) -> Render {
    wm.time_is(wm.now + Duration::from_millis(200));
    wm.swipe_passed(wm.now, dx, 0.0);
    wm.swipe_ended(cancelled);
    round(wm).1
}

fn row_let_go(speed: i32) -> Vec<(OutputId, Row)> {
    let (ms, bounce) = (300, 10);
    vec![(o(1), Row::LetGo { speed, ms, bounce })]
}

#[test]
fn a_swipe_to_the_side_takes_the_strip_along_and_leaves_the_focus() {
    let mut wm = strip(1..=4);
    assert_eq!(xs(&wm), [-1900, -945, 10, 965]);
    wm.swipe_began();
    assert_eq!(pulls(&mut wm, 9.0).rows, []);
    let render = pulls(&mut wm, 210.0);
    let by = 317;
    assert_eq!(render.rows, [(o(1), Row::Held)]);
    assert_eq!(xs(&wm), [by - 1900, by - 945, by + 10, by + 965]);
    assert_eq!(render.positions.len(), 4);
    assert_eq!((wm.focused_window(), render.views), (Some(w(4)), vec![]));
    assert_eq!(pulls(&mut wm, 910.0).rows, [(o(1), Row::Held)]);
    assert_eq!(xs(&wm)[3], 965 + 1425);
    assert_eq!(wm.focused_window(), Some(w(4)));
}

#[test]
fn past_the_end_the_strip_gives_a_little_and_comes_back() {
    let mut wm = strip(1..=4);
    wm.swipe_began();
    pulls(&mut wm, -310.0);
    assert_eq!(xs(&wm)[3], 965 - 475 / 6);
    pulls(&mut wm, -30_000.0);
    assert_eq!(xs(&wm)[3], 965 - 1900 / 6);
    let render = drops(&mut wm, -30_000.0, false);
    assert_eq!((render.rows, xs(&wm)[3]), (row_let_go(0), 965));
    assert_eq!(round(&mut wm).1.rows, []);
}

#[test]
fn a_strip_let_go_comes_to_rest_at_the_edge_of_a_column() {
    for (dx, rests, focus) in [
        (10.0, 1910, 4),
        (300.0, 1910, 4),
        (330.0, 955, 3),
        (890.0, 955, 3),
        (930.0, 0, 2),
        (3000.0, 0, 2),
    ] {
        let mut wm = strip(1..=4);
        wm.swipe_began();
        pulls(&mut wm, dx);
        let render = drops(&mut wm, dx, false);
        assert_eq!(render.rows, row_let_go(0), "{dx}");
        let stands = [0, 955, 1910, 2865].map(|x| 10 + x - rests);
        assert_eq!(xs(&wm), stands, "{dx}");
        assert_eq!(wm.focused_window(), Some(w(focus)), "{dx}");
        round(&mut wm);
        assert_eq!(xs(&wm), stands, "{dx}");
    }
}

#[test]
fn a_flick_takes_the_strip_further_than_the_hand_went_unless_it_is_cancelled() {
    for (cancelled, rests) in [(false, 955), (true, 1910)] {
        let mut wm = strip(1..=4);
        wm.swipe_began();
        for (ms, dx) in [(40, 40.0), (80, 100.0)] {
            wm.swipe_passed(Duration::from_millis(ms), dx, 1.0);
        }
        round(&mut wm);
        wm.swipe_ended(cancelled);
        let speed = if cancelled { 0 } else { -2375 };
        assert_eq!(round(&mut wm).1.rows, row_let_go(speed));
        assert_eq!(xs(&wm)[0], 10 - rests);
    }
}

#[test]
fn a_key_takes_the_strip_from_the_hand_and_shows_the_column_it_chose() {
    let mut wm = strip(1..=4);
    wm.swipe_began();
    pulls(&mut wm, 910.0);
    wm.act(Action::Focus(Dir::Left));
    assert_eq!(round(&mut wm).1.rows, row_let_go(0));
    assert_eq!(wm.focused_window(), Some(w(3)));
    let stands = xs(&wm);
    assert!(stands[2] >= 10 && stands[2] + 945 <= WIDE - 10);
    assert_eq!(pulls(&mut wm, 100.0).rows, []);
    wm.swipe_ended(false);
    round(&mut wm);
    assert_eq!(xs(&wm), stands);
}

#[test]
fn a_new_swipe_right_after_the_last_waits_until_the_strip_was_let_go() {
    let mut wm = strip(1..=4);
    wm.swipe_began();
    pulls(&mut wm, 910.0);
    wm.swipe_ended(false);
    wm.swipe_began();
    wm.swipe_passed(wm.now, 70.0, 0.0);
    let render = round(&mut wm).1;
    assert!(render.again && matches!(render.rows[..], [(_, Row::LetGo { .. })]));
    assert_eq!(xs(&wm)[3], 965 + 955);
    let render = round(&mut wm).1;
    assert_eq!(
        (render.rows, render.again),
        (vec![(o(1), Row::Held)], false)
    );
    assert_eq!(xs(&wm)[3], 965 + 955 + 95);
}

#[test]
fn a_hand_that_turns_round_beyond_the_end_of_the_strip_does_not_throw_it() {
    let mut wm = strip(1..=4);
    wm.swipe_began();
    for (ms, dx) in [(0, -610.0), (40, -510.0)] {
        wm.swipe_passed(Duration::from_millis(ms), dx, 1.0);
    }
    round(&mut wm);
    let stands = xs(&wm);
    wm.swipe_ended(false);
    let render = round(&mut wm).1;
    let [(_, Row::LetGo { speed, .. })] = render.rows[..] else {
        panic!("{:?}", render.rows)
    };
    assert!((-1000..0).contains(&speed), "{speed}");
    assert_eq!(xs(&wm)[0], 10 - 1910);
    assert!(stands[0] < xs(&wm)[0]);
    assert_eq!(wm.focused_window(), Some(w(4)));
}

#[test]
fn a_restart_in_the_middle_of_a_swipe_finds_the_strip_where_it_rested() {
    let mut wm = strip(1..=5);
    for id in 1..=5 {
        wm.window_identified(w(id), id + 100);
        wm.windows.get_mut(&w(id)).unwrap().share = Some(crate::strip::WIDTH_WHOLE / 3);
    }
    round(&mut wm);
    wm.act(Action::Focus(Dir::Left));
    round(&mut wm);
    let rested = xs(&wm);
    wm.swipe_began();
    pulls(&mut wm, 110.0);
    assert_ne!(xs(&wm), rested);
    let note = wm.note();
    let mut next = Wm::new(wm.settings.clone());
    next.output_added(o(1));
    next.output_dimensions(o(1), WIDE, HIGH);
    for id in 1..=5 {
        next.window_opened(w(id));
        next.window_identified(w(id), id + 100);
    }
    next.note_read(&note);
    round(&mut next);
    assert_eq!(xs(&next), rested);
}

#[test]
fn a_floating_window_keeps_the_keyboard_while_the_strip_goes_away_under_it() {
    let mut wm = strip(1..=5);
    wm.act(Action::Float);
    round(&mut wm);
    wm.swipe_began();
    pulls(&mut wm, 3000.0);
    drops(&mut wm, 3000.0, false);
    assert_eq!(wm.focused_window(), Some(w(5)));
    assert_eq!(xs(&wm)[0], 10);
    round(&mut wm);
    assert_eq!(xs(&wm)[0], 10);
    wm.window_closed(w(5));
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn nothing_scrolls_under_a_window_that_covers_the_strip() {
    for action in [Action::Fullscreen, Action::Maximize] {
        let mut wm = strip(1..=4);
        wm.act(action);
        round(&mut wm);
        wm.swipe_began();
        let render = pulls(&mut wm, 500.0);
        assert_eq!((render.rows, render.positions), (vec![], vec![]));
    }
}

#[test]
fn without_full_motion_the_strip_follows_the_hand_and_stands_at_once() {
    for motion in [Motion::Reduced, Motion::Off] {
        let mut wm = strip(1..=4);
        wm.settings.motion = motion;
        wm.swipe_began();
        assert_eq!(pulls(&mut wm, 310.0).rows, []);
        assert_eq!(xs(&wm)[3], 965 + 475);
        assert_eq!(drops(&mut wm, 910.0, false).rows, []);
        assert_eq!(xs(&wm)[3], 965 + 955);
    }
}

#[test]
fn a_strip_with_a_column_in_the_middle_starts_from_there_and_rests_at_an_edge() {
    for (dx, begun) in [(40.0, 487 + 47), (-40.0, 487 - 47 / 6)] {
        let mut wm = strip(1..=4);
        wm.act(Action::CenterWindow);
        round(&mut wm);
        assert_eq!(xs(&wm)[3], 487);
        wm.swipe_began();
        pulls(&mut wm, dx);
        assert!((xs(&wm)[3] - begun).abs() <= 1, "{:?}", xs(&wm));
        drops(&mut wm, dx, true);
        assert_eq!((xs(&wm)[3], wm.focused_window()), (965, Some(w(4))));
    }
}

#[test]
fn a_strip_shorter_than_the_screen_gives_a_little_and_goes_back_to_the_middle() {
    let mut wm = strip(1..=1);
    assert_eq!(xs(&wm), [487]);
    wm.swipe_began();
    pulls(&mut wm, 310.0);
    assert_eq!(xs(&wm), [487 + 475 / 6]);
    drops(&mut wm, 310.0, false);
    assert_eq!((xs(&wm), wm.focused_window()), (vec![487], Some(w(1))));
}
