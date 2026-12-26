use std::time::Duration;

use super::*;
use crate::keys::{
    Action, BindingId, Drag, KEY_0, KEY_DOWN, KEY_ESCAPE, KEY_LEFT, KEY_RETURN, KEY_RIGHT, KEY_UP,
    LOGO, SHIFT,
};
use crate::tests::{add_output, binding, o, open, press, round, w, wm};
use crate::{Dress, Manage, Render};

const BACKDROP: Backdrop = Backdrop {
    blur: 24,
    dimming: 45,
    color: 0,
};

const LETTER_O: u32 = 0x6f;
const WIDTH: u32 = 538;
const LEFT: i32 = 691;
const PITCH: f64 = 356.4;
const TOP: f64 = 64.8 + (1080.0 * 0.914 - 3.0 * PITCH + 54.0) / 2.0;
const LETS_GO: (u32, u32) = (300, 0);

fn on_two() -> Wm {
    let mut wm = wm();
    for number in 1..=2 {
        press(&mut wm, KEY_0 + number, LOGO);
        open(&mut wm, u64::from(number));
    }
    wm
}

fn on_many(count: u32) -> Wm {
    let mut wm = wm();
    for number in 1..=count {
        wm.act(Action::Workspace(number));
        open(&mut wm, u64::from(number));
    }
    wm
}

fn toggles(wm: &mut Wm) -> (Manage, Render) {
    let id = binding(wm, LETTER_O, LOGO);
    wm.key_pressed(id);
    round(wm)
}

fn inside(wm: &Wm, keysym: u32) -> BindingId {
    let bindings = &wm.settings().bindings;
    let mut keys = bindings.keys();
    let found = keys.find(|(id, _, key)| bindings.is_of_overview(*id) && key.keysym == keysym);
    found.unwrap().0
}

fn hits(wm: &mut Wm, keysym: u32) -> (Manage, Render) {
    let id = inside(wm, keysym);
    wm.key_pressed(id);
    round(wm)
}

fn passes(wm: &mut Wm, dx: f64, dy: f64) -> (Manage, Render) {
    wm.time_is(wm.now + Duration::from_millis(200));
    wm.swipe_passed(wm.now, dx, dy);
    round(wm)
}

fn lifts(wm: &mut Wm, dx: f64, dy: f64, cancelled: bool) -> (Manage, Render) {
    wm.time_is(wm.now + Duration::from_millis(200));
    wm.swipe_passed(wm.now, dx, dy);
    wm.swipe_ended(cancelled);
    round(wm)
}

fn runs(open: bool, speed: i32) -> Vec<(OutputId, Zoom)> {
    let (ms, bounce) = LETS_GO;
    let zoom = Zoom::LetGo {
        open,
        speed,
        ms,
        bounce,
    };
    vec![(o(1), zoom)]
}

fn held(by: i32) -> Vec<(OutputId, Zoom)> {
    vec![(o(1), Zoom::Held { by })]
}

fn card(y: f64) -> Card {
    Card {
        x: LEFT,
        y: units(y),
        width: WIDTH,
    }
}

fn click(wm: &mut Wm, at: (i32, i32), moved: (i32, i32)) -> (Manage, Render) {
    let buttons = wm.settings().bindings.buttons();
    let pick = buttons.iter().position(|one| one.drag == Drag::Pick);
    wm.button_pressed(pick.unwrap());
    let (manage, _) = round(wm);
    assert_eq!(manage.drag, [true]);
    wm.drag_at(at.0, at.1);
    wm.drag_moved(moved.0, moved.1);
    wm.drag_released();
    round(wm)
}

#[test]
fn a_key_opens_the_overview_with_every_workspace_on_a_card_and_closes_it() {
    let mut wm = on_two();
    let (manage, render) = toggles(&mut wm);
    assert!(wm.is_open());
    assert_eq!(render.zooms, runs(true, 0));
    let cards = [
        (1, card(TOP)),
        (2, card(TOP + PITCH)),
        (3, card(TOP + 2.0 * PITCH)),
    ];
    assert_eq!(render.cards, cards);
    assert_eq!(render.backdrop, Some(BACKDROP));
    assert_eq!(render.cards_run, []);
    for keysym in [KEY_RETURN, KEY_ESCAPE, KEY_UP] {
        assert!(manage.keys.contains(&(inside(&wm, keysym), true)));
    }
    assert_eq!(manage.buttons.len(), 1);
    let (manage, render) = round(&mut wm);
    assert!(manage.keys.is_empty() && manage.buttons.is_empty());
    assert!(render.zooms.is_empty() && render.cards.is_empty() && render.backdrop.is_none());
    let (manage, render) = hits(&mut wm, KEY_ESCAPE);
    assert!(!wm.is_open());
    assert_eq!(render.zooms, runs(false, 0));
    assert!(manage.keys.contains(&(inside(&wm, KEY_ESCAPE), false)));
    assert_eq!(manage.buttons.len(), 1);
    assert!(wm.key_pressed(inside(&wm, KEY_ESCAPE)).is_empty() && !wm.is_open());
}

#[test]
fn the_backdrop_is_blurred_only_when_the_settings_blur() {
    let mut wm = on_two();
    let mut settings = wm.settings().clone();
    settings.look.blur = 0;
    wm.settings_changed(settings);
    let plain = Backdrop {
        blur: 0,
        ..BACKDROP
    };
    assert_eq!(toggles(&mut wm).1.backdrop, Some(plain));
}

#[test]
fn an_open_overview_takes_other_colours_in_the_next_round() {
    let mut wm = on_two();
    let (_, opened) = toggles(&mut wm);
    let mut settings = wm.settings().clone();
    settings.stage = crate::Stage {
        covered: 75,
        color: 0xffee_f2f6,
        empty: 0xff11_1a22,
        ..settings.stage
    };
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    let light = Backdrop {
        blur: 24,
        dimming: 75,
        color: 0xffee_f2f6,
    };
    assert_eq!(render.backdrop, Some(light));
    assert!(render.cards.is_empty() && render.zooms.is_empty());
    let framed =
        |looks: &[(u32, CardLook)], color| looks.iter().any(|(_, look)| look.color == color);
    assert!(framed(&opened.card_looks, 0xff5b_697d));
    assert!(framed(&render.card_looks, 0xff11_1a22));
}

#[test]
fn a_long_column_rests_at_its_ends_and_has_the_active_card_in_the_middle_between() {
    let mut wm = on_many(6);
    let (_, render) = toggles(&mut wm);
    let bottom = 1080.0 * (1.0 - 0.026) - 302.4;
    let middle = 64.8 + (1080.0 * 0.914 - 302.4) / 2.0;
    assert_eq!(render.cards.get(5), Some(&(6, card(middle))));
    wm.act(Action::Workspace(7));
    let (_, render) = round(&mut wm);
    assert_eq!(render.cards.last(), Some(&(7, card(bottom))));
    wm.act(Action::Workspace(3));
    let (_, render) = round(&mut wm);
    assert_eq!(render.cards.get(2), Some(&(3, card(middle))));
    let (ms, bounce) = LETS_GO;
    let run = CardsRun {
        speed: 0,
        ms,
        bounce,
    };
    assert_eq!(render.cards_run, [(o(1), run)]);
    wm.act(Action::Workspace(1));
    assert_eq!(round(&mut wm).1.cards.first(), Some(&(1, card(64.8))));
}

#[test]
fn cards_stay_clear_of_a_bar() {
    let mut wm = on_two();
    wm.output_free(o(1), Rect::new(0, 100, 1920, 980));
    round(&mut wm);
    let (_, render) = toggles(&mut wm);
    let first = TOP + 100.0 - 100.0 / 2.0;
    assert_eq!(render.cards.first(), Some(&(1, card(first))));
}

#[test]
fn windows_of_all_workspaces_have_a_place_and_a_size_while_it_is_open() {
    let mut wm = on_two();
    let (_, render) = toggles(&mut wm);
    assert!(render.shown.is_empty());
    let before = wm.placement(w(2));
    wm.output_dimensions(o(1), 1000, 800);
    let (manage, render) = round(&mut wm);
    assert_ne!(wm.placement(w(2)), before);
    assert_eq!(manage.sizes, [(w(1), 980, 780), (w(2), 980, 780)]);
    assert_eq!(render.cards.len(), 3);
}

#[test]
fn four_fingers_up_open_it_as_far_as_they_go_and_down_close_it() {
    let mut wm = on_two();
    wm.overview_swipe_began();
    assert_eq!(passes(&mut wm, 0.0, -10.0).1.zooms, []);
    let (_, render) = passes(&mut wm, 0.0, -100.0);
    assert_eq!(render.zooms, held(300));
    assert_eq!(render.cards.len(), 3);
    assert!(!wm.is_open());
    assert_eq!(passes(&mut wm, 0.0, -910.0).1.zooms, held(1000));
    assert_eq!(passes(&mut wm, 0.0, -190.0).1.zooms, held(600));
    let (_, render) = lifts(&mut wm, 0.0, -190.0, false);
    assert_eq!((render.zooms, wm.is_open()), (runs(true, 0), true));
    wm.overview_swipe_began();
    passes(&mut wm, 0.0, 10.0);
    assert_eq!(passes(&mut wm, 0.0, 100.0).1.zooms, held(-300));
    assert!(wm.is_open());
    let (_, render) = lifts(&mut wm, 0.0, 190.0, false);
    assert_eq!((render.zooms, wm.is_open()), (runs(false, 0), false));
}

#[test]
fn a_change_of_the_colours_leaves_a_swipe_in_the_hand() {
    let mut wm = on_two();
    wm.overview_swipe_began();
    passes(&mut wm, 0.0, -10.0);
    assert_eq!(passes(&mut wm, 0.0, -100.0).1.zooms, held(300));
    let border = wm.settings.look.border;
    wm.wears(Dress {
        focused: border.other,
        other: border.focused,
        glow: 0,
        stage: wm.settings.stage,
    });
    assert_eq!(passes(&mut wm, 0.0, -910.0).1.zooms, held(1000));
}

#[test]
fn a_short_or_cancelled_pull_goes_back_and_a_flick_is_enough() {
    for (dy, cancelled, opens) in [(-140.0, false, false), (-290.0, true, false)] {
        let mut wm = on_two();
        wm.overview_swipe_began();
        passes(&mut wm, 0.0, dy);
        let (_, render) = lifts(&mut wm, 0.0, dy, cancelled);
        assert_eq!(render.zooms, runs(opens, 0));
        assert_eq!(wm.is_open(), opens);
    }
    let mut wm = on_two();
    wm.overview_swipe_began();
    for (dy, ms) in [(-20.0, 20), (-50.0, 40)] {
        wm.swipe_passed(Duration::from_millis(ms), 0.0, dy);
        round(&mut wm);
    }
    wm.swipe_ended(false);
    assert_eq!(round(&mut wm).1.zooms, runs(true, 5000));
}

#[test]
fn a_new_hand_before_the_next_round_waits_for_the_old_one_to_be_let_go() {
    let mut wm = on_two();
    wm.overview_swipe_began();
    passes(&mut wm, 0.0, -100.0);
    wm.swipe_ended(true);
    wm.overview_swipe_began();
    wm.swipe_passed(wm.now, 0.0, -10.0);
    wm.swipe_passed(wm.now, 0.0, -40.0);
    let (_, render) = round(&mut wm);
    assert_eq!(render.zooms, runs(false, 0));
    assert!(render.again);
    assert_eq!(round(&mut wm).1.zooms, held(100));
}

#[test]
fn four_fingers_to_the_side_and_a_swipe_that_is_off_do_nothing() {
    let mut wm = on_two();
    wm.overview_swipe_began();
    passes(&mut wm, 200.0, 0.0);
    let (_, render) = lifts(&mut wm, 200.0, -300.0, false);
    assert!(render.zooms.is_empty() && !wm.is_open());
    wm.settings.overview_swipe = None;
    wm.overview_swipe_began();
    passes(&mut wm, 0.0, -200.0);
    lifts(&mut wm, 0.0, -300.0, false);
    assert!(!wm.is_open());
}

#[test]
fn without_full_motion_it_opens_at_once_and_only_when_the_hand_lets_go() {
    for motion in [Motion::Reduced, Motion::Off] {
        let mut wm = on_two();
        wm.settings.motion = motion;
        wm.overview_swipe_began();
        assert_eq!(passes(&mut wm, 0.0, -200.0).1.zooms, []);
        let (_, render) = lifts(&mut wm, 0.0, -300.0, false);
        let zoom = Zoom::LetGo {
            open: true,
            speed: 0,
            ms: 1,
            bounce: 0,
        };
        assert_eq!(render.zooms, [(o(1), zoom)], "{motion:?}");
    }
}

#[test]
fn three_fingers_move_the_column_and_change_the_workspace() {
    let mut wm = on_many(6);
    wm.act(Action::Workspace(3));
    round(&mut wm);
    toggles(&mut wm);
    let before = wm.overview.cards.clone();
    wm.swipe_began();
    passes(&mut wm, 0.0, -10.0);
    let (_, render) = passes(&mut wm, 0.0, -70.0);
    assert!(render.views.is_empty() && render.cards_run.is_empty());
    assert_eq!(render.cards.len(), 7);
    for (number, card) in &render.cards {
        assert!((before[number].y - 108 - card.y).abs() <= 1);
    }
    passes(&mut wm, 0.0, -230.0);
    let (_, render) = lifts(&mut wm, 0.0, -230.0, false);
    assert_eq!(wm.shown_workspace(o(1)), Some(4));
    assert_eq!(render.cards_run.len(), 1);
    assert!(render.views.is_empty() && wm.is_open());
}

#[test]
fn up_and_down_go_through_the_column_and_past_the_last_to_a_new_workspace() {
    let mut wm = on_two();
    toggles(&mut wm);
    hits(&mut wm, KEY_UP);
    assert_eq!(wm.focused_window(), Some(w(1)));
    hits(&mut wm, KEY_UP);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    hits(&mut wm, KEY_DOWN);
    assert_eq!(wm.focused_window(), Some(w(2)));
    let (_, render) = hits(&mut wm, KEY_DOWN);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    assert_eq!(render.cards.len(), 3);
    hits(&mut wm, KEY_DOWN);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    let (_, render) = hits(&mut wm, KEY_RETURN);
    assert_eq!(render.zooms, runs(false, 0));
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
}

#[test]
fn arrows_go_from_window_to_window_and_keep_their_side() {
    let mut wm = on_two();
    for id in [3, 4] {
        open(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 1, LOGO);
    for id in [5, 6] {
        open(&mut wm, id);
    }
    toggles(&mut wm);
    hits(&mut wm, KEY_LEFT);
    assert_eq!(wm.focused_window(), Some(w(1)));
    hits(&mut wm, KEY_DOWN);
    assert_eq!(wm.focused_window(), Some(w(2)));
    hits(&mut wm, KEY_RIGHT);
    let right = wm.focused_window().unwrap();
    assert_ne!(right, w(2));
    hits(&mut wm, KEY_UP);
    let up = wm.focused_window().unwrap();
    assert_eq!(
        wm.window_workspace(up).unwrap(),
        if up == w(3) { 2 } else { 1 }
    );
    assert_ne!(up, w(1));
}

#[test]
fn a_window_moves_up_and_down_between_workspaces_with_the_key_it_always_has() {
    let mut wm = on_two();
    toggles(&mut wm);
    wm.act(Action::Move(Dir::Up));
    let (_, render) = round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert!(render.cards.len() <= 2 && wm.is_open());
    wm.act(Action::Move(Dir::Down));
    round(&mut wm);
    if wm.window_workspace(w(2)) == Some(1) {
        wm.act(Action::Move(Dir::Down));
        round(&mut wm);
    }
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.act(Action::Move(Dir::Down));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
}

#[test]
fn a_click_goes_to_the_window_or_the_workspace_under_it() {
    let mut wm = on_two();
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 1, LOGO);
    toggles(&mut wm);
    let two = wm.overview.cards[&2];
    let left = (two.x + 40, two.y + 100);
    let (manage, render) = click(&mut wm, left, (0, 0));
    assert_eq!(manage.drag, [false]);
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(manage.focus, Some(Some(w(2))));
    assert_eq!(render.zooms, runs(false, 0));
    toggles(&mut wm);
    let one = wm.overview.cards[&1];
    click(&mut wm, (one.x + 1, one.y + 1), (0, 0));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert!(!wm.is_open());
}

#[test]
fn a_click_beside_the_cards_picks_nothing_and_one_that_moved_stays_in_the_overview() {
    let mut wm = on_two();
    toggles(&mut wm);
    let one = wm.overview.cards[&1];
    click(&mut wm, (10, 500), (0, 0));
    click(&mut wm, (10, 500), (30, 0));
    assert_eq!(wm.focused_window(), Some(w(2)));
    click(&mut wm, (one.x + 100, one.y + 100), (30, 0));
    assert!(wm.is_open());
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    wm.act(Action::Workspace(2));
    round(&mut wm);
    let one = wm.overview.cards[&1];
    click(&mut wm, (one.x + 100, one.y + 100), (3, 0));
    assert!(!wm.is_open());
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_click_reaches_a_window_of_a_row_that_lies_beside_its_card() {
    let mut wm = wm();
    wm.settings.layout = Layout::Scrolling;
    for id in 1..=4 {
        open(&mut wm, id);
    }
    toggles(&mut wm);
    let card = wm.overview.cards[&1];
    let first = wm.place()[&w(1)].rect.unwrap();
    assert!(first.right() < 0);
    let (x, _) = first.centre();
    let at = card.x + units(f64::from(x) * 0.28);
    assert!(at > 0 && at < card.x);
    click(&mut wm, (at, card.y + 100), (0, 0));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn looking_around_leaves_the_last_workspace_and_the_order_of_use_as_they_were() {
    let mut wm = on_many(4);
    wm.act(Action::Workspace(2));
    round(&mut wm);
    let used = wm.recent.clone();
    toggles(&mut wm);
    for _ in 0..2 {
        hits(&mut wm, KEY_DOWN);
    }
    assert_eq!(wm.recent, used);
    hits(&mut wm, KEY_UP);
    hits(&mut wm, KEY_RETURN);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    wm.act(Action::PreviousWorkspace);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
}

#[test]
fn the_mouse_goes_along_only_once_a_key_closed_it_on_another_window() {
    let mut wm = on_two();
    wm.settings.mouse_follows_focus = true;
    toggles(&mut wm);
    assert_eq!(hits(&mut wm, KEY_UP).1.pointer, None);
    assert!(hits(&mut wm, KEY_RETURN).1.pointer.is_some());
    toggles(&mut wm);
    assert_eq!(hits(&mut wm, KEY_ESCAPE).1.pointer, None);
}

#[test]
fn every_screen_opens_and_a_new_one_joins() {
    let mut wm = on_two();
    toggles(&mut wm);
    add_output(&mut wm, 2, Rect::new(1920, 0, 1000, 800));
    let (_, render) = round(&mut wm);
    assert!(render.zooms.iter().any(|(id, _)| *id == o(2)));
    let shown = wm.shown_workspace(o(2)).unwrap();
    assert!(render.cards.iter().any(|(number, _)| *number == shown));
    let (_, render) = toggles(&mut wm);
    assert_eq!(render.zooms.len(), 2);
}

#[test]
fn no_window_is_dragged_and_no_other_key_of_the_same_name_is_heard_while_it_is_open() {
    let mut wm = on_two();
    toggles(&mut wm);
    wm.pointer_entered(Some(w(2)));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, None);
    press(&mut wm, KEY_0 + 1, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert!(wm.is_open());
}

#[test]
fn the_number_of_the_workspace_that_was_open_goes_back_to_it() {
    let mut wm = on_two();
    wm.settings.back_and_forth = true;
    toggles(&mut wm);
    hits(&mut wm, KEY_UP);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn up_at_the_top_of_the_column_never_goes_to_a_window_beside() {
    let mut wm = wm();
    for id in 1..=3 {
        open(&mut wm, id);
    }
    wm.act(Action::Focus(Dir::Left));
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(1)));
    toggles(&mut wm);
    hits(&mut wm, KEY_UP);
    assert_eq!(wm.focused_window(), Some(w(1)));
    let before = wm.place();
    wm.act(Action::Move(Dir::Up));
    round(&mut wm);
    assert_eq!(wm.place(), before);
    hits(&mut wm, KEY_DOWN);
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
}

#[test]
fn up_and_down_at_the_ends_go_to_the_screen_there() {
    let mut wm = wm();
    add_output(&mut wm, 2, Rect::new(0, -900, 1000, 900));
    round(&mut wm);
    toggles(&mut wm);
    let first = wm.focused_output;
    hits(&mut wm, KEY_UP);
    assert_ne!(wm.focused_output, first);
}

#[test]
fn a_flick_of_the_zoom_looks_further_ahead_than_one_of_the_column() {
    let mut wm = on_two();
    wm.overview_swipe_began();
    for (dy, ms) in [(-10.0, 0), (-40.0, 100), (-70.0, 200), (-100.0, 300)] {
        wm.swipe_passed(Duration::from_millis(ms), 0.0, dy);
        round(&mut wm);
    }
    wm.swipe_ended(false);
    let (_, render) = round(&mut wm);
    assert_eq!((render.zooms, wm.is_open()), (runs(true, 1000), true));
}

#[test]
fn a_click_while_the_column_is_pulled_goes_to_the_card_that_is_seen_there() {
    let mut wm = on_many(6);
    wm.act(Action::Workspace(3));
    round(&mut wm);
    toggles(&mut wm);
    let rests = wm.overview.cards[&4];
    wm.swipe_began();
    passes(&mut wm, 0.0, -10.0);
    passes(&mut wm, 0.0, -230.0);
    let pulled = wm.overview.cards[&4];
    assert!(rests.y - pulled.y > 300);
    click(&mut wm, (pulled.x + 100, pulled.y + 20), (0, 0));
    assert_eq!(wm.shown_workspace(o(1)), Some(4));
    assert!(!wm.is_open());
}

fn spares(render: &Render) -> Vec<(u32, Option<OutputId>)> {
    let views = render.workspaces.iter().filter(|view| view.spare);
    views.map(|view| (view.number, view.output)).collect()
}

#[test]
fn an_empty_workspace_stands_at_the_end_only_while_the_overview_is_seen() {
    let mut wm = on_two();
    assert_eq!(spares(&round(&mut wm).1), []);
    assert_eq!(spares(&toggles(&mut wm).1), [(3, Some(o(1)))]);
    assert_eq!(wm.state().workspaces.len(), 2);
    assert_eq!(wm.workspace_numbers(), [1, 2]);
    let new = wm.overview.cards[&3];
    let (_, render) = click(&mut wm, (new.x + 100, new.y + 100), (0, 0));
    assert_eq!((wm.shown_workspace(o(1)), wm.is_open()), (Some(3), false));
    assert_eq!(spares(&render), []);
    let (_, render) = toggles(&mut wm);
    assert_eq!((render.cards.len(), spares(&render)), (3, vec![]));
    hits(&mut wm, KEY_UP);
    assert_eq!(wm.workspace_numbers(), [1, 2]);
    assert_eq!(spares(&round(&mut wm).1), [(3, Some(o(1)))]);
    hits(&mut wm, KEY_ESCAPE);
    assert!(!wm.overview.cards.contains_key(&3));
}

#[test]
fn every_screen_has_an_empty_workspace_of_its_own_that_opens_there() {
    let mut wm = on_two();
    add_output(&mut wm, 2, Rect::new(1920, 0, 1920, 1080));
    round(&mut wm);
    wm.act(Action::Workspace(3));
    open(&mut wm, 3);
    wm.act(Action::Workspace(1));
    let (_, render) = toggles(&mut wm);
    assert_eq!(spares(&render), [(4, Some(o(1))), (5, Some(o(2)))]);
    let new = wm.overview.cards[&5];
    click(&mut wm, (1920 + new.x + 100, new.y + 100), (0, 0));
    assert_eq!(wm.shown_workspace(o(2)), Some(5));
    assert_eq!(wm.focused_output(), Some(o(2)));
}

#[test]
fn three_fingers_reach_the_empty_workspace_at_the_end() {
    let mut wm = on_many(4);
    toggles(&mut wm);
    wm.swipe_began();
    passes(&mut wm, 0.0, -10.0);
    passes(&mut wm, 0.0, -230.0);
    lifts(&mut wm, 0.0, -230.0, false);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
}
