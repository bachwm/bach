use super::*;
use crate::keys::Action;
use crate::rules::{Match, Rule, Wanted};
use crate::{Order, Settings};

const LEFT: Rect = Rect::new(0, 0, 1920, 1080);
const RIGHT: Rect = Rect::new(1920, 0, 1280, 720);

fn wm(rules: Vec<Rule>) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings.rules = rules;
    let mut wm = Wm::new(settings);
    for (id, rect, name) in [(1, LEFT, "Dell 1"), (2, RIGHT, "panel")] {
        let id = OutputId(id);
        wm.output_added(id);
        wm.output_position(id, rect.x, rect.y);
        wm.output_dimensions(id, rect.width, rect.height);
        wm.output_identity(id, name.to_string());
    }
    wm.output_given_name(OutputId(1), "desk".to_string());
    round(&mut wm);
    wm
}

fn round(wm: &mut Wm) {
    wm.manage();
    wm.render();
}

fn open(wm: &mut Wm, id: u64, app_id: &str) {
    let window = WindowId(id);
    wm.window_opened(window);
    wm.window_identified(window, id + 100);
    wm.window_app_id(window, Some(app_id.to_string()));
    wm.window_title(window, Some(format!("title {id}")));
}

fn act(wm: &mut Wm, action: Action) -> Vec<Order> {
    let orders = wm.act(action);
    round(wm);
    orders
}

#[test]
fn the_state_tells_windows_workspaces_and_monitors_as_they_stand() {
    let mut wm = wm(Vec::new());
    open(&mut wm, 1, "kitty");
    round(&mut wm);
    open(&mut wm, 2, "tool");
    wm.window_parent(WindowId(2), Some(WindowId(1)));
    wm.window_dimensions(WindowId(2), 200, 100);
    round(&mut wm);
    act(&mut wm, Action::Workspace(5));
    open(&mut wm, 3, "Slack");
    round(&mut wm);
    act(&mut wm, Action::Workspace(1));
    wm.activation_requested(WindowId(3), false);
    wm.output_free(OutputId(1), Rect::new(0, 24, 1920, 1056));
    round(&mut wm);
    let state = wm.state();
    assert_eq!(state.mode, "default");
    let told: Vec<_> = state
        .windows
        .iter()
        .map(|window| {
            (
                window.number,
                window.workspace,
                window.shown,
                window.floating,
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            (Some(101), Some(1), true, false),
            (Some(102), Some(1), true, true),
            (Some(103), Some(5), false, false),
        ]
    );
    assert_eq!(state.windows[0].rect, Some(Rect::new(10, 34, 1900, 1036)));
    assert_eq!(state.windows[0].title, "title 1");
    assert_eq!(state.windows[0].monitor.as_deref(), Some("desk"));
    assert_eq!(state.windows[1].parent, Some(101));
    assert!(state.windows[1].focused);
    assert!(!state.windows[0].focused);
    assert_eq!(state.windows[2].rect, None);
    assert_eq!(state.windows[2].spot, Some(Rect::new(10, 34, 1900, 1036)));
    assert!(state.windows[2].urgent);
    let told: Vec<_> = state
        .workspaces
        .iter()
        .map(|space| (space.number, space.shown, space.focused, space.windows))
        .collect();
    assert_eq!(
        told,
        [
            (1, true, true, 2),
            (2, true, false, 0),
            (5, false, false, 1),
        ]
    );
    assert!(state.workspaces[2].urgent);
    assert_eq!(state.workspaces[1].monitor.as_deref(), Some("panel"));
    let on: Vec<Option<usize>> = state
        .workspaces
        .iter()
        .map(|one| one.monitor_index)
        .collect();
    assert_eq!(on, [Some(0), Some(1), Some(0)]);
    let desk = MonitorState {
        name: Some("desk".to_string()),
        own_name: Some("Dell 1".to_string()),
        rect: LEFT,
        free: Rect::new(0, 24, 1920, 1056),
        workspace: Some(1),
        focused: true,
        held: false,
    };
    assert_eq!(state.monitors[0], desk);
    assert_eq!(state.monitors[1].name.as_deref(), Some("panel"));
    act(&mut wm, Action::Mode("resize".to_string()));
    wm.output_held(OutputId(2), true);
    round(&mut wm);
    let state = wm.state();
    assert_eq!(state.mode, "resize");
    assert!(state.monitors[1].held);
}

#[test]
fn a_window_is_told_with_the_border_around_it() {
    let mut wm = Wm::new(Settings::i3(vec!["kitty".to_string()]));
    let screen = OutputId(1);
    wm.output_added(screen);
    wm.output_dimensions(screen, 1920, 1080);
    open(&mut wm, 1, "kitty");
    round(&mut wm);
    let rect = |wm: &Wm, at: usize| wm.state().windows[at].rect;
    let inside_the_gaps = Some(Rect::new(10, 10, 1900, 1060));
    assert_eq!(
        wm.placement(WindowId(1)),
        Some(Rect::new(12, 12, 1896, 1056))
    );
    assert_eq!(rect(&wm, 0), inside_the_gaps);
    act(&mut wm, Action::Maximize);
    assert_eq!(rect(&wm, 0), inside_the_gaps);
    act(&mut wm, Action::Fullscreen);
    assert_eq!(rect(&wm, 0), Some(LEFT));
    act(&mut wm, Action::Fullscreen);
    open(&mut wm, 2, "tool");
    wm.window_parent(WindowId(2), Some(WindowId(1)));
    wm.window_dimensions(WindowId(2), 200, 100);
    round(&mut wm);
    let inside = wm.placement(WindowId(2)).unwrap();
    assert_eq!((inside.width, inside.height), (200, 100));
    assert_eq!(rect(&wm, 1), Some(inside.inset(-2)));
    assert_eq!(rect(&wm, 1).unwrap().width, 204);
}

#[test]
fn windows_are_told_with_their_place_in_the_stack() {
    let mut wm = wm(Vec::new());
    open(&mut wm, 1, "editor");
    round(&mut wm);
    for id in [2, 3] {
        open(&mut wm, id, "tool");
        round(&mut wm);
        act(&mut wm, Action::Float);
    }
    let from_below = |wm: &Wm| {
        let mut windows = wm.state().windows;
        windows.retain(|window| window.stack.is_some());
        windows.sort_by_key(|window| window.stack);
        let numbers = windows.iter().filter_map(|window| window.number);
        numbers.collect::<Vec<u64>>()
    };
    assert_eq!(from_below(&wm), [101, 102, 103]);
    act(&mut wm, Action::FocusWindow(101));
    act(&mut wm, Action::Maximize);
    act(&mut wm, Action::FocusWindow(102));
    assert_eq!(from_below(&wm), [101, 103, 102]);
    act(&mut wm, Action::FocusWindow(101));
    act(&mut wm, Action::Fullscreen);
    assert_eq!(from_below(&wm).last(), Some(&101));
    act(&mut wm, Action::Workspace(5));
    assert!(from_below(&wm).is_empty());
}

#[test]
fn every_window_of_a_workspace_is_told_the_spot_that_is_its_own() {
    let mut wm = wm(Vec::new());
    act(&mut wm, Action::Layout(Layout::Scrolling));
    for id in 1..=4 {
        open(&mut wm, id, "kitty");
        round(&mut wm);
    }
    let spots = |wm: &Wm| {
        let windows = wm.state().windows;
        let spots = windows.iter().map(|window| window.spot.unwrap());
        spots.collect::<Vec<Rect>>()
    };
    let seen = spots(&wm);
    let rects: Vec<_> = wm.state().windows.iter().map(|one| one.rect).collect();
    assert_eq!(rects, seen.iter().copied().map(Some).collect::<Vec<_>>());
    assert!(seen[0].right() < 0 && seen[3].right() == 1910);
    for covers in [Action::Maximize, Action::Fullscreen] {
        act(&mut wm, covers.clone());
        assert_eq!(spots(&wm), seen);
        assert_ne!(wm.state().windows[3].rect, Some(seen[3]));
        act(&mut wm, covers);
    }
    act(&mut wm, Action::Workspace(5));
    assert_eq!(spots(&wm), seen);
    assert!(wm.state().windows.iter().all(|one| one.rect.is_none()));
    wm.output_removed(OutputId(1));
    wm.output_removed(OutputId(2));
    round(&mut wm);
    assert!(wm.state().windows.iter().all(|one| one.spot.is_none()));
}

#[test]
fn a_window_that_has_no_place_yet_is_not_told() {
    let mut wm = wm(Vec::new());
    open(&mut wm, 1, "kitty");
    assert_eq!(wm.state().windows, []);
    assert_eq!(wm.ruled(), []);
    round(&mut wm);
    assert_eq!(wm.state().windows.len(), 1);
    assert_eq!(wm.ruled().len(), 1);
}

#[test]
fn a_window_without_a_screen_is_told_as_not_shown() {
    let mut wm = wm(Vec::new());
    open(&mut wm, 1, "kitty");
    round(&mut wm);
    wm.output_removed(OutputId(1));
    wm.output_removed(OutputId(2));
    round(&mut wm);
    let state = wm.state();
    assert_eq!(state.monitors, []);
    assert!(!state.windows[0].shown);
    assert_eq!(state.windows[0].rect, None);
    assert_eq!(state.windows[0].monitor, None);
}

#[test]
fn each_window_is_told_with_the_rules_that_fit_it_as_it_is_now() {
    let rule = |line: usize, app_id: Option<&str>, title: Option<&str>| Rule {
        line,
        matches: vec![Match {
            app_id: app_id.map(ToString::to_string),
            title: title.map(ToString::to_string),
            ..Match::default()
        }],
        wanted: Wanted {
            focus: Some(false),
            ..Wanted::default()
        },
        ..Rule::default()
    };
    let mut wm = wm(vec![
        rule(2, Some("mpv"), None),
        rule(9, None, Some("* 1")),
        rule(12, None, Some("new")),
    ]);
    open(&mut wm, 2, "kitty");
    open(&mut wm, 1, "mpv");
    round(&mut wm);
    let lines = |wm: &Wm| -> Vec<(Option<u64>, Vec<usize>)> {
        let ruled = wm.ruled().into_iter();
        let rules = &wm.settings().rules;
        ruled
            .map(|window| (window.number, window.lines(rules)))
            .collect()
    };
    assert_eq!(lines(&wm), [(Some(101), vec![2, 9]), (Some(102), vec![])]);
    wm.window_title(WindowId(2), Some("new".to_string()));
    round(&mut wm);
    assert_eq!(lines(&wm)[1], (Some(102), vec![12]));
}
