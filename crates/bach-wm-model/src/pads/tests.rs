use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::geometry::Rect;
use crate::keys::{Action, KEY_MINUS, LOGO, SHIFT};
use crate::pads::Summoned;
use crate::rules::{Edge, Length, Match, Place, Rule, Wanted};
use crate::{Manage, Order, OutputId, Render, Settings, WindowId, Wm};

const SCREEN: Rect = Rect::new(0, 0, 1000, 800);
const MIDDLE: Rect = Rect::new(250, 100, 500, 600);

fn w(id: u64) -> WindowId {
    WindowId(id)
}

fn screen(wm: &mut Wm, id: u64, rect: Rect) {
    let output = OutputId(id);
    wm.output_added(output);
    wm.output_position(output, rect.x, rect.y);
    wm.output_dimensions(output, rect.width, rect.height);
    wm.output_identity(output, format!("screen {id}"));
}

fn settings() -> Settings {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings
}

fn dark() -> Wm {
    Wm::new(settings())
}

fn wm() -> Wm {
    let mut wm = dark();
    screen(&mut wm, 1, SCREEN);
    wm
}

fn round(wm: &mut Wm) -> (Manage, Render) {
    let manage = wm.manage();
    for (id, width, height) in &manage.sizes {
        wm.window_dimensions(*id, *width, *height);
    }
    let render = wm.render();
    assert_eq!(wm.broken(), None);
    (manage, render)
}

fn open(wm: &mut Wm, id: u64) {
    wm.window_opened(w(id));
    wm.window_identified(w(id), id + 100);
    round(wm);
}

fn act(wm: &mut Wm, action: Action) -> (Manage, Render) {
    wm.act(action);
    round(wm)
}

fn send(wm: &mut Wm, pad: &str) -> (Manage, Render) {
    act(wm, Action::SendToScratchpad(pad.to_string()))
}

fn call(wm: &mut Wm, pad: &str) -> (Manage, Render) {
    act(wm, Action::Scratchpad(pad.to_string()))
}

fn away(wm: &Wm) -> Vec<u64> {
    wm.shelf.iter().map(|id| id.0).collect()
}

fn next_after(wm: &Wm, screens: &[(u64, Rect)], windows: &[u64]) -> Wm {
    let mut next = dark();
    for (id, rect) in screens {
        screen(&mut next, *id, *rect);
    }
    for id in windows {
        next.window_opened(w(*id));
        next.window_identified(w(*id), id + 100);
    }
    next.note_read(&wm.note());
    round(&mut next);
    next
}

#[test]
fn a_window_goes_out_of_sight_and_the_others_take_its_room() {
    let mut wm = wm();
    open(&mut wm, 1);
    let whole = wm.placement(w(1));
    open(&mut wm, 2);
    let (manage, render) = send(&mut wm, "");
    assert_eq!(wm.placement(w(1)), whole);
    assert_eq!(wm.placement(w(2)), None);
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(manage.focus, Some(Some(w(1))));
    assert_eq!(render.shown, [(w(2), false)]);
    assert_eq!(render.window_workspaces, [(w(2), None)]);
    assert_eq!(wm.window_workspace(w(2)), None);
}

#[test]
fn a_tiled_window_comes_back_in_the_middle_over_the_workspace_in_view() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    act(&mut wm, Action::Workspace(4));
    open(&mut wm, 2);
    let (manage, render) = call(&mut wm, "");
    assert_eq!(wm.placement(w(1)), Some(MIDDLE));
    assert_eq!(manage.sizes, [(w(1), 500, 600)]);
    assert_eq!(wm.window_workspace(w(1)), Some(4));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(render.shown, [(w(1), true)]);
    assert_eq!(render.window_workspaces, [(w(1), Some(4))]);
    assert_eq!(render.stack, Some(vec![w(2), w(1)]));
}

#[test]
fn calling_the_window_with_the_focus_puts_it_away_where_it_stood() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    call(&mut wm, "");
    act(&mut wm, Action::Move(crate::geometry::Dir::Left));
    let stood = wm.placement(w(1));
    assert_ne!(stood, Some(MIDDLE));
    call(&mut wm, "");
    assert!(wm.is_stowed(w(1)));
    call(&mut wm, "");
    assert_eq!(wm.placement(w(1)), stood);
}

#[test]
fn each_call_after_putting_one_away_brings_the_next() {
    let mut wm = wm();
    for id in 1..=3 {
        open(&mut wm, id);
        send(&mut wm, "");
    }
    assert_eq!(away(&wm), [1, 2, 3]);
    for id in [1, 2, 3, 1] {
        call(&mut wm, "");
        assert_eq!(wm.focused_window(), Some(w(id)));
        call(&mut wm, "");
    }
}

#[test]
fn a_called_window_without_the_focus_gets_it_instead_of_going_away() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    send(&mut wm, "");
    call(&mut wm, "");
    act(&mut wm, Action::FocusLayer);
    assert_eq!(wm.focused_window(), Some(w(1)));
    call(&mut wm, "");
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert!(!wm.is_stowed(w(2)));
}

#[test]
fn a_window_called_elsewhere_comes_to_the_person() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    call(&mut wm, "");
    act(&mut wm, Action::Workspace(2));
    call(&mut wm, "");
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn on_another_screen_the_window_stands_as_far_from_the_corner() {
    let mut wm = wm();
    screen(&mut wm, 2, Rect::new(1000, 0, 1000, 800));
    open(&mut wm, 1);
    send(&mut wm, "");
    call(&mut wm, "");
    call(&mut wm, "");
    let other = wm.shown_workspace(OutputId(2)).unwrap_or_default();
    act(&mut wm, Action::Workspace(other));
    call(&mut wm, "");
    assert_eq!(wm.placement(w(1)), Some(MIDDLE.moved(1000, 0)));
}

#[test]
fn a_call_ends_a_fullscreen_that_would_cover_the_window() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    open(&mut wm, 2);
    act(&mut wm, Action::Fullscreen);
    let (manage, _) = call(&mut wm, "");
    assert_eq!(manage.fullscreen, [(w(2), false)]);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_fullscreen_a_maximized_and_a_pinned_window_leave_that_behind() {
    for action in [Action::Fullscreen, Action::Maximize, Action::Pin] {
        let mut wm = wm();
        open(&mut wm, 1);
        act(&mut wm, Action::Float);
        let stood = wm.placement(w(1));
        act(&mut wm, action.clone());
        let (manage, _) = send(&mut wm, "");
        let ends = |of: Action| Vec::from_iter((action == of).then_some((w(1), false)));
        assert_eq!(manage.fullscreen, ends(Action::Fullscreen));
        assert_eq!(manage.maximized, ends(Action::Maximize));
        let (manage, _) = call(&mut wm, "");
        assert_eq!((manage.fullscreen, manage.maximized), (vec![], vec![]));
        assert_eq!(wm.placement(w(1)), stood, "{action:?}");
        assert!(!wm.is_fullscreen(w(1)) && !wm.is_maximized(w(1)) && !wm.is_pinned(w(1)));
    }
}

#[test]
fn an_app_that_asks_for_fullscreen_out_of_sight_changes_nothing() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    wm.fullscreen_requested(w(1), true);
    wm.maximize_requested(w(1), true);
    round(&mut wm);
    call(&mut wm, "");
    assert_eq!(wm.placement(w(1)), Some(MIDDLE));
}

#[test]
fn a_tiled_window_belongs_to_no_scratchpad_any_more() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    call(&mut wm, "");
    act(&mut wm, Action::Float);
    assert!(!wm.is_floating(w(1)));
    call(&mut wm, "");
    assert!(!wm.is_stowed(w(1)));
    assert_eq!(wm.state().windows[0].scratchpad, None);
}

#[test]
fn scratchpads_with_names_are_apart() {
    let mut wm = wm();
    for (id, pad) in [(1, ""), (2, "music"), (3, "term")] {
        open(&mut wm, id);
        send(&mut wm, pad);
    }
    call(&mut wm, "music");
    call(&mut wm, "term");
    assert_eq!(away(&wm), [1]);
    assert_eq!(wm.focused_window(), Some(w(3)));
    call(&mut wm, "music");
    assert_eq!(wm.focused_window(), Some(w(2)));
    call(&mut wm, "music");
    assert_eq!(away(&wm), [1, 2]);
    call(&mut wm, "nothing");
    assert_eq!(away(&wm), [1, 2]);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_window_sent_to_another_scratchpad_changes_over() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "music");
    call(&mut wm, "music");
    send(&mut wm, "term");
    call(&mut wm, "music");
    assert!(wm.is_stowed(w(1)));
    call(&mut wm, "term");
    assert!(!wm.is_stowed(w(1)));
}

#[test]
fn an_app_with_a_trusted_wish_is_called_back_and_another_is_urgent() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    open(&mut wm, 2);
    wm.activation_requested(w(1), false);
    round(&mut wm);
    assert!(wm.is_stowed(w(1)));
    act(&mut wm, Action::FocusUrgent);
    assert_eq!(wm.focused_window(), Some(w(1)));
    send(&mut wm, "");
    wm.activation_requested(w(1), true);
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_window_that_closes_out_of_sight_is_forgotten() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    wm.window_closed(w(1));
    round(&mut wm);
    assert_eq!(away(&wm), [0_u64; 0]);
    call(&mut wm, "");
    assert_eq!(wm.focused_window(), None);
}

#[test]
fn a_drag_ends_when_its_window_goes_out_of_sight() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.drag_wanted(crate::keys::Drag::Move);
    round(&mut wm);
    let (manage, _) = send(&mut wm, "");
    assert_eq!(manage.drag, [false]);
    wm.drag_moved(50, 50);
    round(&mut wm);
    assert!(wm.is_stowed(w(1)));
}

#[test]
fn a_window_called_while_no_screen_is_lit_is_there_when_one_is() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    wm.output_removed(OutputId(1));
    round(&mut wm);
    call(&mut wm, "");
    screen(&mut wm, 2, SCREEN);
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.placement(w(1)), Some(MIDDLE));
}

#[test]
fn the_scratchpad_survives_a_restart() {
    let mut wm = wm();
    for (id, pad) in [(1, ""), (2, "music"), (3, "")] {
        open(&mut wm, id);
        send(&mut wm, pad);
    }
    call(&mut wm, "");
    act(&mut wm, Action::Move(crate::geometry::Dir::Left));
    call(&mut wm, "");
    call(&mut wm, "music");
    assert_eq!(away(&wm), [3, 1]);
    let mut next = next_after(&wm, &[(1, SCREEN)], &[1, 2, 3]);
    assert_eq!(away(&next), [3, 1]);
    assert_eq!(next.focused_window(), Some(w(2)));
    call(&mut next, "music");
    assert_eq!(away(&next), [3, 1, 2]);
    call(&mut next, "");
    assert_eq!(next.placement(w(3)), Some(MIDDLE));
    call(&mut next, "");
    call(&mut next, "");
    assert_eq!(
        next.placement(w(1)),
        Some(MIDDLE.moved(-crate::keys::FLOAT_STEP, 0))
    );
}

#[test]
fn a_restart_hides_the_window_again_and_tells_no_workspace_for_it() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    let mut next = dark();
    screen(&mut next, 1, SCREEN);
    next.window_opened(w(1));
    next.window_identified(w(1), 101);
    next.note_read(&wm.note());
    let (manage, render) = round(&mut next);
    assert_eq!(manage.sizes, []);
    assert_eq!(render.shown, [(w(1), false)]);
    assert_eq!(render.window_workspaces, []);
}

#[test]
fn the_keys_are_those_of_i3() {
    let bindings = settings().bindings;
    let keys: BTreeMap<(u32, u32), Action> = bindings
        .keys()
        .filter(|(_, mode, _)| *mode == crate::keys::DEFAULT_MODE)
        .filter_map(|(_, _, key)| {
            Some(((key.keysym, key.modifiers), crate::keys::tests::named(key)?))
        })
        .collect();
    assert_eq!(
        keys.get(&(KEY_MINUS, LOGO | SHIFT)),
        Some(&Action::SendToScratchpad(String::new()))
    );
    assert_eq!(
        keys.get(&(KEY_MINUS, LOGO)),
        Some(&Action::Scratchpad(String::new()))
    );
}

#[test]
fn the_state_tells_who_is_in_a_scratchpad() {
    let mut wm = wm();
    for (id, pad) in [(1, "music"), (2, ""), (3, "term")] {
        open(&mut wm, id);
        send(&mut wm, pad);
    }
    open(&mut wm, 4);
    call(&mut wm, "term");
    let told: Vec<(Option<u64>, Option<u32>, Option<String>)> = wm
        .state()
        .windows
        .into_iter()
        .map(|window| (window.number, window.workspace, window.scratchpad))
        .collect();
    let pad = |name: &str| Some(name.to_string());
    assert_eq!(
        told,
        [
            (Some(103), Some(1), pad("term")),
            (Some(104), Some(1), None),
            (Some(102), None, pad("")),
            (Some(101), None, pad("music")),
        ]
    );
    assert_eq!(wm.state().workspaces[0].windows, 2);
    assert_eq!(wm.ruled().len(), 4);
}

#[test]
fn a_look_from_a_rule_changes_while_the_window_is_away() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "");
    let mut with_rule = settings();
    with_rule.rules = vec![Rule {
        matches: vec![Match::default()],
        looks: crate::rules::Looks {
            corners: Some(0),
            ..crate::rules::Looks::default()
        },
        ..Rule::default()
    }];
    wm.settings_changed(with_rule);
    let (_, render) = call(&mut wm, "");
    assert_eq!(render.corners, [(w(1), 0)]);
}

#[test]
fn a_tile_that_goes_out_of_sight_is_no_longer_told_that_it_is_tiled() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    let (manage, _) = send(&mut wm, "");
    assert_eq!(manage.tiled, [(w(1), 0), (w(2), 0)]);
    assert!(manage.sizes.iter().all(|(id, _, _)| *id == w(1)));
}

#[test]
fn a_window_in_a_scratchpad_no_key_can_name_comes_back_in_the_one_without_a_name() {
    let mut wm = wm();
    open(&mut wm, 1);
    send(&mut wm, "music");
    let long = "n".repeat(33);
    for name in ["two words", "m\u{fc}sik", long.as_str()] {
        let note = wm.note();
        assert!(note.contains("pad 101 music"), "{note}");
        let mut next = dark();
        screen(&mut next, 1, SCREEN);
        next.window_opened(w(1));
        next.window_identified(w(1), 101);
        next.note_read(&note.replace("pad 101 music", &format!("pad 101 {name}")));
        round(&mut next);
        assert_eq!(away(&next), [1], "{name}");
        call(&mut next, "");
        assert_eq!(next.focused_window(), Some(w(1)), "{name}");
    }
}

fn kitty() -> Vec<String> {
    vec!["kitty".to_string(), "--class".to_string()]
}

fn ruled(wanted: Wanted) -> Wm {
    let mut settings = settings();
    settings.rules = vec![Rule {
        matches: vec![Match {
            app_id: Some("pad".to_string()),
            ..Match::default()
        }],
        wanted: Wanted {
            place: Some(Place::Scratchpad("term".to_string())),
            ..wanted
        },
        ..Rule::default()
    }];
    settings.scratchpads = BTreeMap::from([("term".to_string(), kitty())]);
    let mut wm = Wm::new(settings);
    screen(&mut wm, 1, SCREEN);
    wm
}

fn arrives(wm: &mut Wm, id: u64) -> (Manage, Render) {
    wm.window_opened(w(id));
    wm.window_app_id(w(id), Some("pad".to_string()));
    wm.window_identified(w(id), id + 100);
    round(wm)
}

fn starts(wm: &mut Wm, at: u64) -> bool {
    wm.time_is(Duration::from_secs(at));
    let orders = wm.act(Action::Scratchpad("term".to_string()));
    round(wm);
    if orders.is_empty() {
        return false;
    }
    assert_eq!(orders, [Order::SpawnForPad("term".to_string(), kitty())]);
    true
}

#[test]
fn a_window_that_a_rule_puts_into_a_scratchpad_opens_out_of_sight() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 1);
    let whole = wm.placement(w(1));
    let (manage, render) = arrives(&mut wm, 2);
    assert_eq!(away(&wm), [2]);
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.placement(w(1)), whole);
    assert_eq!((manage.focus, manage.sizes), (None, vec![]));
    assert_eq!(render.shown, [(w(2), false)]);
    call(&mut wm, "term");
    assert_eq!(wm.placement(w(2)), Some(MIDDLE));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_rule_says_how_big_a_scratchpad_window_is_and_where_it_stands() {
    let mut wm = ruled(Wanted {
        size: Some((Length::Units(300), Length::Percent(50))),
        position: Some((Edge::End(0), Edge::Start(20))),
        float: Some(false),
        fullscreen: Some(true),
        maximize: Some(true),
        pin: Some(true),
        focus: Some(false),
        ..Wanted::default()
    });
    arrives(&mut wm, 1);
    call(&mut wm, "term");
    assert_eq!(wm.placement(w(1)), Some(Rect::new(700, 20, 300, 400)));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn only_a_size_leaves_a_scratchpad_window_in_the_middle() {
    let mut wm = ruled(Wanted {
        size: Some((Length::Units(300), Length::Units(400))),
        ..Wanted::default()
    });
    arrives(&mut wm, 1);
    call(&mut wm, "term");
    assert_eq!(wm.placement(w(1)), Some(Rect::new(350, 200, 300, 400)));
}

#[test]
fn an_empty_scratchpad_starts_its_program_and_shows_what_comes() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 1);
    assert!(starts(&mut wm, 5));
    act(&mut wm, Action::Workspace(3));
    arrives(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(wm.placement(w(2)), Some(MIDDLE));
    assert!(!starts(&mut wm, 6));
    assert_eq!(away(&wm), [2]);
    assert!(!starts(&mut wm, 7));
    assert_eq!(away(&wm), []);
}

#[test]
fn a_program_that_is_still_starting_is_not_started_again() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    assert!(!starts(&mut wm, 6));
    assert!(!starts(&mut wm, 14));
    assert!(starts(&mut wm, 15));
}

#[test]
fn a_window_that_closed_again_is_started_anew_at_once() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    arrives(&mut wm, 1);
    wm.window_closed(w(1));
    round(&mut wm);
    assert!(starts(&mut wm, 6));
    arrives(&mut wm, 2);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_that_follows_a_splash_screen_is_shown_too() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    arrives(&mut wm, 1);
    wm.window_closed(w(1));
    round(&mut wm);
    wm.time_is(Duration::from_secs(64));
    arrives(&mut wm, 2);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_that_comes_a_minute_after_the_call_opens_out_of_sight() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    wm.time_is(Duration::from_secs(65));
    arrives(&mut wm, 1);
    assert_eq!(away(&wm), [1]);
}

#[test]
fn putting_the_scratchpad_away_ends_the_call() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    arrives(&mut wm, 1);
    assert!(!starts(&mut wm, 6));
    arrives(&mut wm, 2);
    assert_eq!(away(&wm), [1, 2]);
}

#[test]
fn a_second_window_of_the_scratchpad_in_use_is_in_sight() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    call(&mut wm, "term");
    arrives(&mut wm, 2);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_the_person_asked_for_by_a_click_is_in_sight() {
    let mut wm = ruled(Wanted::default());
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pad".to_string()));
    wm.activation_requested(w(1), true);
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_dialog_opens_with_its_window_and_not_in_the_scratchpad() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 1);
    wm.window_opened(w(2));
    wm.window_app_id(w(2), Some("pad".to_string()));
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.window_workspace(w(2)), wm.window_workspace(w(1)));
}

#[test]
fn a_later_rule_can_take_a_window_out_of_the_scratchpad() {
    let mut wm = ruled(Wanted::default());
    let mut settings = wm.settings().clone();
    settings.rules.push(Rule {
        wanted: Wanted {
            place: Some(Place::Workspace(4)),
            ..Wanted::default()
        },
        ..Rule::default()
    });
    wm.settings_changed(settings);
    arrives(&mut wm, 1);
    assert_eq!(wm.window_workspace(w(1)), Some(4));
    assert!(!wm.is_floating(w(1)));
}

#[test]
fn a_scratchpad_window_is_shown_at_once_when_no_screen_is_there() {
    let mut wm = ruled(Wanted::default());
    wm.output_removed(OutputId(1));
    round(&mut wm);
    assert!(starts(&mut wm, 5));
    arrives(&mut wm, 1);
    screen(&mut wm, 2, SCREEN);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(MIDDLE));
}

#[test]
fn a_note_with_a_size_no_window_can_have_brings_the_window_back_in_the_middle() {
    let mut wm = wm();
    open(&mut wm, 1);
    act(&mut wm, Action::Float);
    send(&mut wm, "");
    let note = wm.note();
    let line = note
        .lines()
        .find(|line| line.starts_with("stowed "))
        .unwrap();
    for size in ["0 480", "480 0", "-5 480", "480 -5"] {
        let mut next = dark();
        screen(&mut next, 1, SCREEN);
        next.window_opened(w(1));
        next.window_identified(w(1), 101);
        next.note_read(&note.replace(line, &format!("stowed 101 10 10 {size}")));
        round(&mut next);
        assert_eq!(away(&next), [1], "{size}");
        call(&mut next, "");
        assert_eq!(next.placement(w(1)), Some(MIDDLE), "{size}");
    }
}

fn dialog(wm: &mut Wm, id: u64, parent: u64) {
    wm.window_opened(w(id));
    wm.window_app_id(w(id), Some("pad".to_string()));
    wm.window_identified(w(id), id + 100);
    wm.window_parent(w(id), Some(w(parent)));
}

#[test]
fn a_dialog_of_a_window_out_of_sight_waits_with_it() {
    for (main, small) in [(2, 3), (3, 2)] {
        for together in [true, false] {
            let mut wm = ruled(Wanted::default());
            open(&mut wm, 1);
            wm.window_opened(w(main));
            wm.window_app_id(w(main), Some("pad".to_string()));
            wm.window_identified(w(main), main + 100);
            if !together {
                round(&mut wm);
            }
            dialog(&mut wm, small, main);
            round(&mut wm);
            assert_eq!(wm.focused_window(), Some(w(1)));
            assert_eq!(wm.window_workspace(w(small)), None);
            assert!(wm.is_stowed(w(small)));
            call(&mut wm, "term");
            assert_eq!(away(&wm), []);
            assert_eq!(wm.focused_window(), Some(w(small)));
            assert_eq!(wm.window_workspace(w(main)), Some(1));
            assert_eq!(wm.window_workspace(w(small)), Some(1));
        }
    }
}

#[test]
fn a_dialog_that_waits_out_of_sight_brings_its_window_when_the_person_asks_for_it() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    dialog(&mut wm, 2, 1);
    round(&mut wm);
    dialog(&mut wm, 3, 2);
    round(&mut wm);
    assert_eq!(away(&wm).len(), 3);
    wm.activation_requested(w(3), true);
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_dialog_still_waits_with_its_window_after_a_restart() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    dialog(&mut wm, 2, 1);
    round(&mut wm);
    let mut next = ruled(Wanted::default());
    next.note_read(&wm.note());
    dialog(&mut next, 2, 1);
    next.window_opened(w(1));
    next.window_app_id(w(1), Some("pad".to_string()));
    next.window_identified(w(1), 101);
    round(&mut next);
    assert_eq!(away(&next).len(), 2);
    call(&mut next, "term");
    assert_eq!(away(&next), []);
    assert_eq!(next.focused_window(), Some(w(2)));
}

#[test]
fn a_window_whose_parent_is_named_later_leaves_the_scratchpad_for_it() {
    for in_sight in [true, false] {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 1);
        act(&mut wm, Action::Workspace(2));
        wm.window_opened(w(2));
        wm.window_app_id(w(2), Some("pad".to_string()));
        if in_sight {
            wm.activation_requested(w(2), true);
        }
        round(&mut wm);
        assert_eq!(wm.is_stowed(w(2)), !in_sight);
        wm.window_parent(w(2), Some(w(1)));
        round(&mut wm);
        assert_eq!(wm.window_workspace(w(2)), Some(1));
        act(&mut wm, Action::Workspace(1));
        assert_eq!(wm.focused_window(), Some(w(2)));
        call(&mut wm, "term");
        assert_eq!(away(&wm), []);
    }
}

#[test]
fn a_window_put_away_by_hand_stays_when_its_parent_is_named_later() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 1);
    arrives(&mut wm, 2);
    call(&mut wm, "term");
    call(&mut wm, "term");
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert_eq!(away(&wm), [2]);
}

#[test]
fn sending_a_window_to_the_scratchpad_ends_the_call_too() {
    for pad in ["term", "other"] {
        let mut wm = ruled(Wanted::default());
        assert!(starts(&mut wm, 5));
        arrives(&mut wm, 1);
        send(&mut wm, pad);
        arrives(&mut wm, 2);
        assert_eq!(away(&wm), [1, 2]);
    }
}

#[test]
fn a_program_that_was_corrected_starts_at_the_next_press() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    let mut settings = wm.settings().clone();
    settings.gaps_inner += 1;
    wm.settings_changed(settings.clone());
    assert!(!starts(&mut wm, 6));
    let right = vec!["foot".to_string()];
    settings
        .scratchpads
        .insert("term".to_string(), right.clone());
    wm.settings_changed(settings);
    wm.time_is(Duration::from_secs(7));
    assert_eq!(
        wm.act(Action::Scratchpad("term".to_string())),
        [Order::SpawnForPad("term".to_string(), right)]
    );
}

#[test]
fn a_program_that_was_refused_starts_at_the_next_press() {
    let mut wm = ruled(Wanted::default());
    assert!(starts(&mut wm, 5));
    wm.not_started("term");
    arrives(&mut wm, 1);
    assert_eq!(away(&wm), [1]);
    wm.window_closed(w(1));
    assert!(starts(&mut wm, 6));
}

#[test]
fn a_window_that_came_in_this_round_answers_the_call() {
    let mut wm = ruled(Wanted::default());
    wm.time_is(Duration::from_secs(5));
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pad".to_string()));
    assert_eq!(wm.act(Action::Scratchpad("term".to_string())), []);
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_call_is_forgotten_when_its_time_is_over_or_no_rule_names_its_scratchpad() {
    let mut wm = ruled(Wanted::default());
    for turn in 0..5 {
        let name = format!("pad{turn}");
        let mut settings = wm.settings().clone();
        settings.scratchpads.clear();
        settings.rules[0].wanted.place = Some(Place::Scratchpad(name.clone()));
        wm.settings_changed(settings);
        wm.window_opened(w(turn));
        wm.window_app_id(w(turn), Some("pad".to_string()));
        assert_eq!(wm.act(Action::Scratchpad(name.clone())), []);
        wm.window_closed(w(turn));
        round(&mut wm);
        assert_eq!(wm.calls.keys().collect::<Vec<_>>(), [&name]);
    }
}

#[test]
fn the_dialog_that_was_asked_for_gets_the_focus_before_its_siblings() {
    for urgent in [true, false] {
        let mut wm = ruled(Wanted::default());
        arrives(&mut wm, 1);
        dialog(&mut wm, 2, 1);
        dialog(&mut wm, 3, 1);
        round(&mut wm);
        wm.activation_requested(w(2), !urgent);
        if urgent {
            wm.act(Action::FocusUrgent);
        }
        wm.act(Action::Run(kitty()));
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.focused_window(), Some(w(2)));
        assert!(!wm.windows.get(&w(2)).unwrap().urgent);
    }
}

#[test]
fn a_new_dialog_the_person_asked_for_comes_up_over_those_that_waited() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    dialog(&mut wm, 3, 1);
    round(&mut wm);
    dialog(&mut wm, 2, 1);
    wm.activation_requested(w(2), true);
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn dialogs_that_waited_follow_their_window_to_its_late_parent() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 1);
    arrives(&mut wm, 2);
    dialog(&mut wm, 3, 2);
    round(&mut wm);
    assert_eq!(away(&wm).len(), 2);
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.window_workspace(w(3)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_window_in_sight_brings_a_parent_out_of_sight_that_is_named_later() {
    for focus in [None, Some(false)] {
        let mut wm = ruled(Wanted {
            focus,
            ..Wanted::default()
        });
        arrives(&mut wm, 1);
        wm.window_opened(w(2));
        wm.window_app_id(w(2), Some("pad".to_string()));
        wm.activation_requested(w(2), true);
        round(&mut wm);
        assert_eq!(away(&wm), [1]);
        wm.window_parent(w(2), Some(w(1)));
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.focused_window(), Some(w(2)));
        call(&mut wm, "term");
        assert_eq!(wm.focused_window(), Some(w(1)));
        assert_eq!(away(&wm), []);
    }
}

#[test]
fn a_window_on_a_workspace_out_of_sight_goes_to_its_late_parent_in_the_scratchpad() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    wm.window_opened(w(2));
    wm.window_app_id(w(2), Some("pad".to_string()));
    wm.activation_requested(w(2), true);
    round(&mut wm);
    act(&mut wm, Action::Workspace(5));
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert_eq!(away(&wm), [1, 2]);
    call(&mut wm, "term");
    assert_eq!(away(&wm), []);
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn the_startup_seen_by_a_call_counts_for_the_window_it_found() {
    let mut wm = ruled(Wanted::default());
    let mut settings = wm.settings().clone();
    settings.rules[0].matches[0].at_startup = Some(true);
    wm.settings_changed(settings);
    wm.starting_up(true);
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pad".to_string()));
    assert_eq!(wm.act(Action::Scratchpad("term".to_string())), []);
    wm.starting_up(false);
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(wm.is_floating(w(1)));
}

#[test]
fn a_dialog_that_waits_is_placed_by_the_rules_of_the_moment_it_comes_up() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    dialog(&mut wm, 2, 1);
    round(&mut wm);
    let mut settings = wm.settings().clone();
    settings.rules[0].wanted.size = Some((Length::Units(300), Length::Units(200)));
    wm.settings_changed(settings);
    call(&mut wm, "term");
    let rect = wm.placement(w(2)).unwrap();
    assert_eq!((rect.width, rect.height), (300, 200));
}

#[test]
fn a_parent_named_late_ends_no_fullscreen() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 1);
    wm.window_opened(w(2));
    wm.window_app_id(w(2), Some("pad".to_string()));
    wm.activation_requested(w(2), true);
    round(&mut wm);
    wm.fullscreen_requested(w(1), true);
    act(&mut wm, Action::FocusLayer);
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert!(wm.is_fullscreen(w(1)));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_window_that_closed_before_its_round_does_not_hold_up_the_program() {
    let mut wm = ruled(Wanted::default());
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pad".to_string()));
    assert!(!starts_unplaced(&mut wm, 5));
    wm.window_closed(w(1));
    assert!(starts(&mut wm, 6));
}

fn starts_unplaced(wm: &mut Wm, at: u64) -> bool {
    wm.time_is(Duration::from_secs(at));
    !wm.act(Action::Scratchpad("term".to_string())).is_empty()
}

#[test]
fn a_parent_named_during_a_restart_takes_its_untouched_child_out_of_the_scratchpad() {
    for by_hand in [false, true] {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 1);
        arrives(&mut wm, 2);
        dialog(&mut wm, 3, 2);
        round(&mut wm);
        if by_hand {
            call(&mut wm, "term");
            wm.act(Action::FocusUrgent);
            wm.clicked(w(2));
            send(&mut wm, "term");
        }
        let mut next = ruled(Wanted::default());
        next.note_read(&wm.note());
        next.window_opened(w(1));
        next.window_identified(w(1), wm.windows.get(&w(1)).unwrap().number.unwrap());
        next.window_opened(w(2));
        next.window_identified(w(2), 102);
        next.window_parent(w(2), Some(w(1)));
        dialog(&mut next, 3, 2);
        round(&mut next);
        assert_eq!(next.broken(), None);
        assert_eq!(next.is_stowed(w(2)), by_hand);
        assert!(!next.is_stowed(w(3)));
    }
}

#[test]
fn a_dialog_asked_for_that_changes_its_parent_at_once_comes_up_with_the_new_one() {
    let mut wm = ruled(Wanted::default());
    arrives(&mut wm, 1);
    arrives(&mut wm, 2);
    dialog(&mut wm, 3, 1);
    round(&mut wm);
    wm.activation_requested(w(3), true);
    wm.window_parent(w(3), Some(w(2)));
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_later_wish_of_the_person_counts_more_than_the_dialog_asked_for() {
    let later: [fn(&mut Wm); 2] = [
        |wm| wm.activation_requested(w(4), true),
        |wm| wm.clicked(w(4)),
    ];
    for later in later {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 4);
        arrives(&mut wm, 1);
        dialog(&mut wm, 2, 1);
        round(&mut wm);
        wm.activation_requested(w(2), true);
        assert_eq!(wm.summoned, [Summoned::Window(w(2))]);
        later(&mut wm);
        assert_ne!(wm.last_summoned(), Some(w(2)));
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.focused_window(), Some(w(4)));
    }
}

#[test]
fn a_later_wish_also_counts_more_than_the_dialogs_that_come_with_their_window() {
    let later: [fn(&mut Wm); 4] = [
        |wm| wm.activation_requested(w(4), true),
        |wm| wm.clicked(w(4)),
        |wm| wm.workspace_requested(5),
        |wm| {
            wm.act(Action::Workspace(5));
        },
    ];
    for (n, later) in later.into_iter().enumerate() {
        for asked in [vec![1], vec![2], vec![1, 2]] {
            let mut wm = ruled(Wanted::default());
            open(&mut wm, 4);
            arrives(&mut wm, 1);
            dialog(&mut wm, 2, 1);
            round(&mut wm);
            for id in &asked {
                wm.activation_requested(w(*id), true);
            }
            later(&mut wm);
            round(&mut wm);
            assert_eq!(away(&wm), []);
            assert_eq!(wm.window_workspace(w(2)), Some(1));
            let expected = (n < 2).then_some(w(4));
            assert_eq!(wm.focused_window(), expected, "{n} {asked:?}");
        }
    }
}

#[test]
fn the_window_called_last_has_the_focus_when_two_families_come_in_one_round() {
    for (first, last) in [(1, 6), (6, 1)] {
        let mut wm = ruled(Wanted::default());
        for parent in [1, 6] {
            arrives(&mut wm, parent);
            dialog(&mut wm, parent + 1, parent);
            round(&mut wm);
        }
        wm.activation_requested(w(first), true);
        wm.activation_requested(w(last), true);
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.focused_window(), Some(w(last + 1)));
    }
}

#[test]
fn the_dialog_asked_for_last_has_the_focus_while_all_wait_for_their_place() {
    for order in [[2, 3], [3, 2]] {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 4);
        arrives(&mut wm, 1);
        dialog(&mut wm, 2, 1);
        dialog(&mut wm, 3, 1);
        round(&mut wm);
        wm.activation_requested(w(1), true);
        for id in order {
            wm.activation_requested(w(id), true);
        }
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.focused_window(), Some(w(order[1])));
    }
}

#[test]
fn a_dialog_that_opens_fullscreen_keeps_it_when_two_families_come_in_one_round() {
    let named = |app_id: &str, wanted: Wanted| Rule {
        matches: vec![Match {
            app_id: Some(app_id.to_string()),
            ..Match::default()
        }],
        wanted,
        ..Rule::default()
    };
    for (whole, large) in [(7, None), (7, Some(8)), (8, Some(7))] {
        let mut wm = ruled(Wanted::default());
        wm.settings.rules.push(named(
            "whole",
            Wanted {
                focus: Some(false),
                fullscreen: Some(true),
                ..Wanted::default()
            },
        ));
        wm.settings.rules.push(named(
            "large",
            Wanted {
                maximize: Some(true),
                ..Wanted::default()
            },
        ));
        arrives(&mut wm, 1);
        dialog(&mut wm, 2, 1);
        arrives(&mut wm, 6);
        dialog(&mut wm, whole, 6);
        wm.window_app_id(w(whole), Some("whole".to_string()));
        if let Some(large) = large {
            dialog(&mut wm, large, 6);
            wm.window_app_id(w(large), Some("large".to_string()));
        }
        round(&mut wm);
        wm.activation_requested(w(1), true);
        wm.activation_requested(w(6), true);
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert!(wm.is_fullscreen(w(whole)));
        assert_eq!(wm.focused_window(), Some(w(whole)));
    }
}

#[test]
fn the_new_window_asked_for_last_has_the_focus_whatever_comes_with_it() {
    for hidden in [true, false] {
        for order in [[2, 4], [4, 2]] {
            for clicked in [false, true] {
                let mut wm = ruled(Wanted::default());
                open(&mut wm, 9);
                if hidden {
                    arrives(&mut wm, 1);
                    arrives(&mut wm, 3);
                    dialog(&mut wm, 2, 1);
                    dialog(&mut wm, 4, 3);
                } else {
                    wm.window_opened(w(2));
                    wm.window_opened(w(4));
                }
                for id in order {
                    wm.activation_requested(w(id), true);
                }
                if clicked {
                    wm.clicked(w(9));
                }
                round(&mut wm);
                assert_eq!(away(&wm), []);
                let last = if clicked { 9 } else { order[1] };
                assert_eq!(wm.focused_window(), Some(w(last)));
            }
        }
    }
}

#[test]
fn a_hidden_window_and_a_new_one_asked_for_in_one_round_leave_the_focus_to_the_last() {
    for order in [[1, 2], [2, 1]] {
        let mut wm = ruled(Wanted::default());
        arrives(&mut wm, 1);
        wm.window_opened(w(2));
        for id in order {
            wm.activation_requested(w(id), true);
        }
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.focused_window(), Some(w(order[1])));
    }
}

#[test]
fn a_dialog_that_may_not_take_the_focus_waits_whenever_its_rule_begins_to_fit() {
    for named_first in [true, false] {
        for (earlier, focus) in [(vec![], 9), (vec![5], 5), (vec![5, 9], 9), (vec![9, 5], 5)] {
            let mut wm = ruled(Wanted {
                focus: Some(false),
                ..Wanted::default()
            });
            open(&mut wm, 9);
            arrives(&mut wm, 1);
            for asked in &earlier {
                if *asked == 9 {
                    wm.clicked(w(9));
                } else {
                    wm.window_opened(w(5));
                    wm.activation_requested(w(5), true);
                }
            }
            wm.window_opened(w(2));
            wm.window_parent(w(2), Some(w(1)));
            if named_first {
                wm.window_app_id(w(2), Some("pad".to_string()));
            }
            wm.activation_requested(w(2), true);
            wm.window_app_id(w(2), Some("pad".to_string()));
            round(&mut wm);
            assert_eq!(away(&wm), [1, 2]);
            assert_eq!(wm.focused_window(), Some(w(focus)), "{earlier:?}");
        }
    }
}

#[test]
fn whether_a_window_asked_for_takes_the_focus_is_decided_when_it_gets_its_place() {
    let named = |wm: &mut Wm, name: &str| wm.window_title(w(2), Some(name.to_string()));
    for (before, after, focus) in [
        ("Loading", "Ready", 2),
        ("Ready", "Ready", 2),
        ("Ready", "Loading", 1),
        ("Loading", "Loading", 1),
    ] {
        let mut wm = ruled(Wanted::default());
        wm.settings.rules.push(Rule {
            matches: vec![Match {
                title: Some("Loading".to_string()),
                ..Match::default()
            }],
            wanted: Wanted {
                focus: Some(false),
                ..Wanted::default()
            },
            ..Rule::default()
        });
        wm.window_opened(w(1));
        wm.window_opened(w(2));
        named(&mut wm, before);
        wm.activation_requested(w(1), true);
        wm.activation_requested(w(2), true);
        named(&mut wm, after);
        round(&mut wm);
        assert_eq!(wm.focused_window(), Some(w(focus)), "{before} {after}");
    }
}

#[test]
fn a_hidden_dialog_asked_for_twice_has_the_focus_though_its_rule_says_no() {
    let mut wm = ruled(Wanted {
        focus: Some(false),
        ..Wanted::default()
    });
    open(&mut wm, 9);
    arrives(&mut wm, 1);
    dialog(&mut wm, 2, 1);
    round(&mut wm);
    wm.activation_requested(w(2), true);
    wm.activation_requested(w(2), true);
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_of_a_scratchpad_asked_for_last_has_the_focus_whatever_its_rule_says() {
    let mut wm = ruled(Wanted {
        focus: Some(false),
        ..Wanted::default()
    });
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pad".to_string()));
    wm.window_opened(w(2));
    wm.activation_requested(w(2), true);
    wm.activation_requested(w(1), true);
    round(&mut wm);
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn the_last_of_any_three_wishes_in_one_round_has_the_focus() {
    let wishes = [1, 2, 3, 4, 5, 6, 7, 9];
    for first in wishes {
        for second in wishes {
            for third in wishes {
                let mut wm = ruled(Wanted::default());
                wm.settings.rules.push(Rule {
                    matches: vec![Match {
                        app_id: Some("quiet".to_string()),
                        ..Match::default()
                    }],
                    wanted: Wanted {
                        focus: Some(false),
                        ..Wanted::default()
                    },
                    ..Rule::default()
                });
                open(&mut wm, 9);
                arrives(&mut wm, 1);
                dialog(&mut wm, 2, 1);
                arrives(&mut wm, 3);
                arrives(&mut wm, 8);
                round(&mut wm);
                for new in BTreeSet::from([first, second, third]) {
                    match new {
                        4 => dialog(&mut wm, 4, 8),
                        5..=7 => wm.window_opened(w(new)),
                        _ => {}
                    }
                    if new == 6 {
                        wm.window_app_id(w(6), Some("pad".to_string()));
                    } else if new == 7 {
                        wm.window_parent(w(7), Some(w(9)));
                    }
                }
                for asked in [first, second, third] {
                    if asked == 9 {
                        wm.clicked(w(9));
                    } else {
                        wm.activation_requested(w(asked), true);
                    }
                }
                if (first + second + third) % 2 == 0 {
                    wm.window_opened(w(10));
                    wm.window_parent(w(10), Some(w(9 - first % 2)));
                    wm.activation_requested(w(10), true);
                    wm.window_app_id(w(10), Some("quiet".to_string()));
                }
                round(&mut wm);
                let in_sight_before = [first, second].iter().any(|asked| *asked <= 2);
                let last = if third == 1 && !in_sight_before {
                    2
                } else {
                    third
                };
                assert_eq!(
                    wm.focused_window(),
                    Some(w(last)),
                    "{first:?} {second:?} {third:?}"
                );
                for asked in [first, second, third] {
                    assert!(!wm.is_stowed(w(asked)), "{asked} is out of sight");
                }
            }
        }
    }
}

#[test]
fn a_window_a_launcher_opened_comes_in_sight_though_a_later_click_has_the_focus() {
    for of_hidden in [false, true] {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 4);
        arrives(&mut wm, 1);
        dialog(&mut wm, 2, 1);
        arrives(&mut wm, 5);
        wm.activation_requested(w(1), true);
        if of_hidden {
            dialog(&mut wm, 3, 5);
        } else {
            wm.window_opened(w(3));
            wm.window_app_id(w(3), Some("pad".to_string()));
        }
        wm.activation_requested(w(3), true);
        wm.clicked(w(4));
        round(&mut wm);
        assert_eq!(wm.window_workspace(w(3)), Some(1));
        assert!(!wm.is_stowed(w(3)));
        assert_eq!(wm.focused_window(), Some(w(4)));
    }
}

#[test]
fn the_window_a_later_call_waits_for_has_the_focus_over_dialogs_that_come() {
    let mut wm = ruled(Wanted::default());
    wm.settings.rules.push(Rule {
        matches: vec![Match {
            app_id: Some("music".to_string()),
            ..Match::default()
        }],
        wanted: Wanted {
            place: Some(Place::Scratchpad("music".to_string())),
            ..Wanted::default()
        },
        ..Rule::default()
    });
    arrives(&mut wm, 1);
    dialog(&mut wm, 5, 1);
    round(&mut wm);
    wm.activation_requested(w(5), true);
    wm.window_opened(w(3));
    wm.window_app_id(w(3), Some("music".to_string()));
    act(&mut wm, Action::Scratchpad("music".to_string()));
    assert_eq!(away(&wm), []);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_dialog_of_a_window_that_gets_a_parent_in_the_same_round_waits_with_both() {
    let mut wm = ruled(Wanted::default());
    open(&mut wm, 4);
    wm.window_opened(w(2));
    wm.window_app_id(w(2), Some("pad".to_string()));
    wm.activation_requested(w(2), true);
    round(&mut wm);
    act(&mut wm, Action::Workspace(5));
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pad".to_string()));
    wm.window_parent(w(2), Some(w(1)));
    dialog(&mut wm, 3, 2);
    round(&mut wm);
    let mut hidden = away(&wm);
    hidden.sort_unstable();
    assert_eq!(hidden, [1, 2, 3]);
    assert_eq!(wm.focused_window(), None);
    act(&mut wm, Action::Scratchpad("term".to_string()));
    assert_eq!(away(&wm), []);
    for id in 1..=3 {
        assert_eq!(wm.window_workspace(w(id)), Some(5), "{id}");
    }
}

#[test]
fn a_window_in_sight_keeps_its_place_for_a_parent_that_opens_in_the_same_round() {
    for focused in [true, false] {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 4);
        wm.window_opened(w(2));
        wm.window_app_id(w(2), Some("pad".to_string()));
        wm.activation_requested(w(2), true);
        round(&mut wm);
        if !focused {
            wm.clicked(w(4));
        }
        wm.window_opened(w(1));
        wm.window_app_id(w(1), Some("pad".to_string()));
        wm.window_parent(w(2), Some(w(1)));
        round(&mut wm);
        assert_eq!(away(&wm), []);
        assert_eq!(wm.window_workspace(w(1)), Some(1));
        assert_eq!(wm.window_workspace(w(2)), Some(1));
        assert_eq!(wm.focused_window(), Some(w(2)));
    }
}

#[test]
fn two_windows_that_name_each_other_as_parent_leave_the_scratchpad_too() {
    for (called, new) in [(2, 1), (1, 2)] {
        let mut wm = ruled(Wanted::default());
        open(&mut wm, 4);
        wm.window_opened(w(called));
        wm.window_app_id(w(called), Some("pad".to_string()));
        wm.activation_requested(w(called), true);
        round(&mut wm);
        assert!(wm.windows[&w(called)].pad.is_some());
        wm.window_opened(w(new));
        wm.window_parent(w(called), Some(w(new)));
        wm.window_parent(w(new), Some(w(called)));
        round(&mut wm);
        assert_eq!(wm.windows[&w(called)].pad, None);
        let next = next_after(&wm, &[(1, SCREEN)], &[4, called, new]);
        assert_eq!(next.is_stowed(w(called)), wm.is_stowed(w(called)));
    }
}
