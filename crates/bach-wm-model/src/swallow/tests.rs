use crate::geometry::{Dir, Rect};
use crate::keys::{Action, Way};
use crate::rules::{Length, Match, Place, Rule, Wanted};
use crate::{OutputId, Settings, WindowId, Wm};

const SCREEN: Rect = Rect::new(0, 0, 1000, 800);
const TERMINAL: u32 = 10;
const SHELL: u32 = 11;

fn w(id: u64) -> WindowId {
    WindowId(id)
}

fn rule(app_id: &str, wanted: Wanted) -> Rule {
    Rule {
        matches: vec![Match {
            app_id: Some(app_id.to_string()),
            ..Match::default()
        }],
        wanted,
        ..Rule::default()
    }
}

fn swallows() -> Wanted {
    Wanted {
        swallow: Some(true),
        ..Wanted::default()
    }
}

fn dark(rules: Vec<Rule>) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings.rules = vec![rule("term", swallows())];
    settings.rules.extend(rules);
    let mut wm = Wm::new(settings);
    wm.output_added(OutputId(1));
    wm.output_dimensions(OutputId(1), SCREEN.width, SCREEN.height);
    wm.output_identity(OutputId(1), "screen".to_string());
    wm
}

fn round(wm: &mut Wm) {
    wm.manage();
    wm.render();
    assert_eq!(wm.broken(), None);
}

fn comes(wm: &mut Wm, id: u64, app_id: &str, process: u32, started_by: &[u32]) {
    wm.window_opened(w(id));
    wm.window_identified(w(id), id + 100);
    wm.window_app_id(w(id), Some(app_id.to_string()));
    wm.window_process(w(id), process, started_by.to_vec());
}

fn open(wm: &mut Wm, id: u64, app_id: &str, process: u32, started_by: &[u32]) {
    comes(wm, id, app_id, process, started_by);
    round(wm);
}

fn terminal(rules: Vec<Rule>) -> Wm {
    let mut wm = dark(rules);
    open(&mut wm, 1, "other", 5, &[]);
    open(&mut wm, 2, "term", TERMINAL, &[]);
    wm
}

fn viewer(wm: &mut Wm) {
    open(wm, 3, "viewer", 12, &[SHELL, TERMINAL]);
}

fn act(wm: &mut Wm, action: Action) {
    wm.act(action);
    round(wm);
}

fn close(wm: &mut Wm, id: u64) {
    wm.window_closed(w(id));
    round(wm);
}

#[test]
fn an_app_started_in_a_terminal_takes_its_tile_and_gives_it_back() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Resize(Dir::Left));
    let (other, tile) = (wm.placement(w(1)), wm.placement(w(2)));
    viewer(&mut wm);
    assert!(wm.is_swallowed(w(2)));
    assert_eq!(wm.placement(w(2)), None);
    assert_eq!(wm.placement(w(3)), tile);
    assert_eq!(wm.placement(w(1)), other);
    assert_eq!(wm.focused_window(), Some(w(3)));
    assert_eq!(wm.window_workspace(w(2)), None);
    close(&mut wm, 3);
    assert!(!wm.is_swallowed(w(2)));
    assert_eq!(wm.placement(w(2)), tile);
    assert_eq!(wm.placement(w(1)), other);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_window_does_not_swallow_without_a_rule() {
    let mut wm = dark(Vec::new());
    open(&mut wm, 1, "other", 5, &[]);
    open(&mut wm, 3, "viewer", 12, &[5]);
    assert!(!wm.is_swallowed(w(1)));
}

#[test]
fn an_app_that_nobody_here_started_stands_beside_the_terminal() {
    let mut wm = terminal(Vec::new());
    open(&mut wm, 3, "viewer", 12, &[7, 8]);
    assert!(!wm.is_swallowed(w(2)));
}

#[test]
fn a_rule_keeps_an_app_from_being_swallowed() {
    let not = Wanted {
        swallowed: Some(false),
        ..Wanted::default()
    };
    let mut wm = terminal(vec![rule("viewer", not)]);
    viewer(&mut wm);
    assert!(!wm.is_swallowed(w(2)));
}

#[test]
fn a_terminal_started_in_a_terminal_stands_beside_it_unless_a_rule_says_so() {
    let mut wm = terminal(Vec::new());
    open(&mut wm, 3, "term", 12, &[SHELL, TERMINAL]);
    assert!(!wm.is_swallowed(w(2)));
    let yes = Wanted {
        swallowed: Some(true),
        ..Wanted::default()
    };
    let mut wm = terminal(vec![rule("term", yes)]);
    open(&mut wm, 3, "term", 12, &[SHELL, TERMINAL]);
    assert!(wm.is_swallowed(w(2)));
}

#[test]
fn a_dialog_and_an_app_that_floats_or_has_a_place_of_its_own_swallow_nothing() {
    let floats = Wanted {
        float: Some(true),
        ..Wanted::default()
    };
    let placed = Wanted {
        place: Some(Place::Workspace(4)),
        ..Wanted::default()
    };
    for wanted in [floats, placed] {
        let mut wm = terminal(vec![rule("viewer", wanted)]);
        viewer(&mut wm);
        assert!(!wm.is_swallowed(w(2)));
    }
    let mut wm = terminal(Vec::new());
    comes(&mut wm, 3, "viewer", 12, &[TERMINAL]);
    wm.window_parent(w(3), Some(w(1)));
    round(&mut wm);
    comes(&mut wm, 4, "viewer", 13, &[TERMINAL]);
    wm.window_hint(w(4), (200, 100), (200, 100));
    round(&mut wm);
    assert!(!wm.is_swallowed(w(2)));
}

#[test]
fn the_nearest_app_that_started_it_counts_and_not_one_further_up() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Workspace(2));
    comes(&mut wm, 3, "files", 12, &[TERMINAL]);
    wm.window_hint(w(3), (200, 100), (200, 100));
    round(&mut wm);
    open(&mut wm, 4, "viewer", 13, &[12, TERMINAL]);
    assert!(!wm.is_swallowed(w(2)));
}

#[test]
fn a_second_app_of_the_same_terminal_stands_beside_the_first() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    open(&mut wm, 4, "viewer", 13, &[SHELL, TERMINAL]);
    assert!(wm.is_swallowed(w(2)));
    assert_eq!(wm.tiled_windows(1).len(), 3);
    close(&mut wm, 4);
    assert!(wm.is_swallowed(w(2)));
    close(&mut wm, 3);
    assert_eq!(wm.tiled_windows(1), [w(1), w(2)]);
}

#[test]
fn of_several_windows_of_one_terminal_the_last_used_is_swallowed() {
    let mut wm = terminal(Vec::new());
    open(&mut wm, 4, "term", TERMINAL, &[]);
    wm.clicked(w(2));
    round(&mut wm);
    wm.clicked(w(1));
    round(&mut wm);
    viewer(&mut wm);
    assert!(wm.is_swallowed(w(2)));
    assert!(!wm.is_swallowed(w(4)));
}

#[test]
fn a_terminal_on_another_workspace_is_swallowed_there_and_nobody_is_moved() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Workspace(2));
    viewer(&mut wm);
    assert_eq!(wm.window_workspace(w(3)), Some(1));
    assert_eq!(wm.shown_workspace(OutputId(1)), Some(2));
    assert_eq!(wm.focused_window(), None);
}

#[test]
fn the_terminal_comes_back_where_the_app_was_moved_to() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    act(&mut wm, Action::SendToWorkspace(3));
    act(&mut wm, Action::Workspace(3));
    act(&mut wm, Action::Float);
    act(&mut wm, Action::Move(Dir::Left));
    let stood = wm.placement(w(3));
    close(&mut wm, 3);
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    assert!(wm.is_floating(w(2)));
    assert_eq!(wm.placement(w(2)), stood);
}

#[test]
fn fullscreen_goes_on_to_the_app_and_comes_back_only_when_the_terminal_had_it() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Fullscreen);
    viewer(&mut wm);
    assert!(wm.is_fullscreen(w(3)));
    assert_eq!(wm.placement(w(3)), Some(SCREEN));
    close(&mut wm, 3);
    assert!(wm.is_fullscreen(w(2)));
    act(&mut wm, Action::Fullscreen);
    viewer(&mut wm);
    act(&mut wm, Action::Fullscreen);
    close(&mut wm, 3);
    assert!(!wm.is_fullscreen(w(2)));
}

#[test]
fn an_app_that_asks_for_the_whole_screen_gets_it() {
    let mut wm = terminal(Vec::new());
    comes(&mut wm, 3, "viewer", 12, &[TERMINAL]);
    wm.fullscreen_requested(w(3), true);
    round(&mut wm);
    assert!(wm.is_swallowed(w(2)));
    assert_eq!(wm.placement(w(3)), Some(SCREEN));
}

#[test]
fn a_terminal_that_closes_out_of_sight_leaves_the_app_alone() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    let tile = wm.placement(w(3));
    close(&mut wm, 2);
    assert_eq!(wm.placement(w(3)), tile);
    close(&mut wm, 3);
    assert_eq!(wm.tiled_windows(1), [w(1)]);
}

#[test]
fn a_terminal_of_a_scratchpad_hands_its_scratchpad_on() {
    let mut wm = terminal(Vec::new());
    let pad = || "drop".to_string();
    act(&mut wm, Action::SendToScratchpad(pad()));
    act(&mut wm, Action::Scratchpad(pad()));
    viewer(&mut wm);
    act(&mut wm, Action::Scratchpad(pad()));
    assert!(wm.is_stowed(w(3)));
    close(&mut wm, 3);
    assert!(wm.is_stowed(w(2)));
    act(&mut wm, Action::Scratchpad(pad()));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn who_asks_for_the_terminal_gets_the_app_in_front_of_it() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    act(&mut wm, Action::Workspace(2));
    wm.activation_requested(w(2), false);
    round(&mut wm);
    act(&mut wm, Action::FocusUrgent);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_dialog_of_the_terminal_opens_where_the_app_stands() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    act(&mut wm, Action::Workspace(2));
    comes(&mut wm, 4, "term", TERMINAL, &[]);
    wm.window_parent(w(4), Some(w(2)));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(4)), Some(1));
}

#[test]
fn a_key_brings_the_terminal_out_beside_the_app() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    act(&mut wm, Action::Maximize);
    act(&mut wm, Action::Unswallow);
    assert!(!wm.is_swallowed(w(2)));
    assert_eq!(wm.tiled_windows(1), [w(1), w(3), w(2)]);
    assert_eq!(wm.focused_window(), Some(w(3)));
    assert!(!wm.is_maximized(w(3)));
    close(&mut wm, 3);
    assert_eq!(wm.focused_window(), Some(w(2)));
    act(&mut wm, Action::Unswallow);
}

#[test]
fn a_floating_app_lets_its_terminal_out_under_it() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Float);
    viewer(&mut wm);
    act(&mut wm, Action::Unswallow);
    assert!(wm.is_floating(w(2)));
    assert!(wm.placement(w(2)).is_some());
    assert_eq!(wm.stack(), [w(1), w(2), w(3)]);
}

#[test]
fn a_restart_keeps_the_terminal_behind_its_app() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Fullscreen);
    viewer(&mut wm);
    act(&mut wm, Action::Fullscreen);
    let mut next = dark(Vec::new());
    comes(&mut next, 1, "other", 5, &[]);
    comes(&mut next, 2, "term", TERMINAL, &[]);
    comes(&mut next, 3, "viewer", 12, &[SHELL, TERMINAL]);
    next.note_read(&wm.note());
    round(&mut next);
    assert_eq!(next.note(), wm.note());
    assert!(next.is_swallowed(w(2)));
    close(&mut next, 3);
    assert_eq!(next.tiled_windows(1), [w(1), w(2)]);
}

#[test]
fn a_second_app_takes_another_window_of_the_terminal_only_when_the_person_went_there() {
    for (at_once, goes) in [(true, false), (false, false), (false, true)] {
        let mut wm = terminal(Vec::new());
        open(&mut wm, 5, "term", TERMINAL, &[]);
        wm.clicked(w(2));
        round(&mut wm);
        comes(&mut wm, 3, "viewer", 12, &[SHELL, TERMINAL]);
        if !at_once {
            round(&mut wm);
        }
        if goes {
            wm.clicked(w(5));
            round(&mut wm);
        }
        open(&mut wm, 4, "viewer", 13, &[SHELL, TERMINAL]);
        assert!(wm.is_swallowed(w(2)));
        assert_eq!(wm.is_swallowed(w(5)), goes);
    }
}

#[test]
fn attention_the_terminal_asks_for_while_the_program_starts_goes_to_the_app() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    act(&mut wm, Action::Workspace(2));
    let mut next = dark(Vec::new());
    comes(&mut next, 1, "other", 5, &[]);
    comes(&mut next, 2, "term", TERMINAL, &[]);
    comes(&mut next, 3, "viewer", 12, &[SHELL, TERMINAL]);
    next.note_read(&wm.note());
    next.activation_requested(w(2), false);
    round(&mut next);
    assert!(next.is_swallowed(w(2)));
    let state = next.state();
    assert!(
        state
            .windows
            .iter()
            .any(|one| one.number == Some(103) && one.urgent)
    );
    assert!(
        state
            .workspaces
            .iter()
            .any(|one| one.number == 1 && one.urgent)
    );
    act(&mut next, Action::FocusUrgent);
    assert_eq!(next.focused_window(), Some(w(3)));
}

#[test]
fn a_restart_after_the_app_has_gone_shows_the_terminal() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    let mut next = dark(Vec::new());
    comes(&mut next, 1, "other", 5, &[]);
    comes(&mut next, 2, "term", TERMINAL, &[]);
    next.note_read(&wm.note());
    round(&mut next);
    assert_eq!(next.placement(w(2)), wm.placement(w(3)));
    assert_eq!(next.placement(w(1)), wm.placement(w(1)));
    assert_eq!(next.focused_window(), Some(w(2)));
}

#[test]
fn a_restart_after_the_app_has_gone_puts_the_terminal_where_the_app_was_moved_to() {
    for floating in [false, true] {
        let mut wm = terminal(Vec::new());
        viewer(&mut wm);
        act(&mut wm, Action::SendToWorkspace(3));
        act(&mut wm, Action::Workspace(3));
        if floating {
            act(&mut wm, Action::Float);
            act(&mut wm, Action::Move(Dir::Left));
        }
        act(&mut wm, Action::Workspace(1));
        let mut next = dark(Vec::new());
        comes(&mut next, 1, "other", 5, &[]);
        comes(&mut next, 2, "term", TERMINAL, &[]);
        next.note_read(&wm.note());
        round(&mut next);
        assert_eq!(next.window_workspace(w(2)), Some(3));
        assert_eq!(next.is_floating(w(2)), floating);
        assert_eq!(next.focused_window(), Some(w(1)));
        close(&mut wm, 3);
        assert_eq!(next.note(), wm.note());
    }
}

#[test]
fn a_restart_takes_no_share_of_a_split_for_the_app_that_has_gone() {
    let mut wm = terminal(Vec::new());
    let ratio: u64 = wm
        .note()
        .lines()
        .find_map(|line| {
            line.strip_prefix("tree 1 s ")?
                .split(' ')
                .next()?
                .parse()
                .ok()
        })
        .unwrap();
    comes(&mut wm, 3, "viewer", 12, &[SHELL, TERMINAL]);
    wm.window_identified(w(3), ratio);
    round(&mut wm);
    assert!(wm.is_swallowed(w(2)));
    let mut next = dark(Vec::new());
    comes(&mut next, 1, "other", 5, &[]);
    comes(&mut next, 2, "term", TERMINAL, &[]);
    next.note_read(&wm.note());
    round(&mut next);
    assert_eq!(next.placement(w(2)), wm.placement(w(3)));
}

#[test]
fn a_terminal_that_left_fullscreen_while_out_of_sight_or_during_a_restart_stays_so() {
    for fake in [true, false] {
        for restarts in [true, false] {
            let mut wm = terminal(Vec::new());
            let cover = if fake {
                Action::FakeFullscreen
            } else {
                Action::Fullscreen
            };
            act(&mut wm, cover);
            viewer(&mut wm);
            let mut next = if restarts {
                let mut next = dark(Vec::new());
                comes(&mut next, 1, "other", 5, &[]);
                comes(&mut next, 2, "term", TERMINAL, &[]);
                comes(&mut next, 3, "viewer", 12, &[SHELL, TERMINAL]);
                next.fullscreen_requested(w(2), false);
                next.note_read(&wm.note());
                next
            } else {
                wm.fullscreen_requested(w(2), false);
                wm
            };
            round(&mut next);
            assert!(next.is_swallowed(w(2)));
            close(&mut next, 3);
            assert!(!next.is_fullscreen(w(2)));
            assert!(!next.is_fake_fullscreen(w(2)));
        }
    }
}

#[test]
fn a_dialog_of_the_terminal_waits_with_the_app_in_the_scratchpad() {
    let pad = || "drop".to_string();
    for app_closes in [true, false] {
        let mut wm = terminal(Vec::new());
        act(&mut wm, Action::SendToScratchpad(pad()));
        act(&mut wm, Action::Scratchpad(pad()));
        viewer(&mut wm);
        act(&mut wm, Action::Scratchpad(pad()));
        assert!(wm.is_stowed(w(3)));
        comes(&mut wm, 4, "term", TERMINAL, &[]);
        wm.window_parent(w(4), Some(w(2)));
        round(&mut wm);
        assert!(wm.is_stowed(w(4)));
        assert_eq!(wm.focused_window(), Some(w(1)));
        if app_closes {
            close(&mut wm, 3);
            assert!(wm.is_stowed(w(2)));
            assert!(wm.is_stowed(w(4)));
        }
        act(&mut wm, Action::Scratchpad(pad()));
        assert_eq!(wm.window_workspace(w(4)), Some(1));
        assert!(!wm.is_stowed(w(3)));
    }
}

#[test]
fn a_place_that_changed_hands_is_not_judged_again_by_what_either_window_says_later() {
    for dialog in [true, false] {
        for number in [1, 3] {
            let mut wm = terminal(Vec::new());
            viewer(&mut wm);
            act(&mut wm, Action::SendToWorkspace(number));
            for id in [3, 2] {
                let stood = wm.placement(w(id));
                if dialog {
                    wm.window_parent(w(id), Some(w(1)));
                } else {
                    wm.window_hint(w(id), (200, 100), (200, 100));
                }
                round(&mut wm);
                assert_eq!(wm.window_workspace(w(id)), Some(number));
                assert!(!wm.is_floating(w(id)));
                assert_eq!(wm.placement(w(id)), stood);
                if id == 3 {
                    assert!(wm.is_swallowed(w(2)));
                    close(&mut wm, 3);
                }
            }
        }
    }
}

#[test]
fn a_floating_terminal_comes_back_as_big_as_the_app_was_on_a_screen_that_grew() {
    let share = Wanted {
        float: Some(true),
        size: Some((Length::Percent(50), Length::Units(300))),
        ..swallows()
    };
    let mut wm = dark(vec![rule("term", share)]);
    open(&mut wm, 2, "term", TERMINAL, &[]);
    viewer(&mut wm);
    assert!(wm.is_swallowed(w(2)));
    wm.output_dimensions(OutputId(1), 1400, 800);
    round(&mut wm);
    let stood = wm.placement(w(3)).unwrap();
    assert_eq!(stood.width, 500);
    close(&mut wm, 3);
    assert_eq!(wm.placement(w(2)), Some(stood));
}

#[test]
fn a_click_after_the_app_asked_to_come_up_wins() {
    for clicked_last in [true, false] {
        let mut wm = terminal(Vec::new());
        comes(&mut wm, 3, "viewer", 12, &[SHELL, TERMINAL]);
        if !clicked_last {
            wm.clicked(w(1));
        }
        wm.activation_requested(w(3), true);
        if clicked_last {
            wm.clicked(w(1));
        }
        round(&mut wm);
        assert!(wm.is_swallowed(w(2)));
        let focused = if clicked_last { 1 } else { 3 };
        assert_eq!(wm.focused_window(), Some(w(focused)));
    }
}

#[test]
fn a_family_that_comes_back_last_has_the_focus_on_the_dialog_of_its_terminal() {
    let pad = |name: &str| Action::SendToScratchpad(name.to_string());
    for first in [1, 3] {
        let mut wm = terminal(Vec::new());
        viewer(&mut wm);
        act(&mut wm, pad("drop"));
        comes(&mut wm, 4, "term", TERMINAL, &[]);
        wm.window_parent(w(4), Some(w(2)));
        round(&mut wm);
        assert!(wm.is_stowed(w(4)));
        assert_eq!(wm.focused_window(), Some(w(1)));
        act(&mut wm, pad("other"));
        comes(&mut wm, 5, "other", 5, &[]);
        wm.window_parent(w(5), Some(w(1)));
        round(&mut wm);
        assert!(wm.is_stowed(w(5)));
        wm.activation_requested(w(first), true);
        wm.activation_requested(w(4 - first), true);
        round(&mut wm);
        let on_top = if first == 1 { 4 } else { 5 };
        assert_eq!(wm.focused_window(), Some(w(on_top)));
    }
}

#[test]
fn a_quiet_app_that_opens_fullscreen_leaves_the_person_on_the_other_screen() {
    let quiet = Wanted {
        focus: Some(false),
        ..Wanted::default()
    };
    let mut wm = terminal(vec![rule("viewer", quiet)]);
    wm.output_added(OutputId(2));
    wm.output_position(OutputId(2), 1000, 0);
    wm.output_dimensions(OutputId(2), 1000, 800);
    wm.output_identity(OutputId(2), "second".to_string());
    round(&mut wm);
    act(&mut wm, Action::Focus(Dir::Right));
    open(&mut wm, 4, "other", 6, &[]);
    assert_eq!(wm.focused_output(), Some(OutputId(2)));
    comes(&mut wm, 3, "viewer", 12, &[SHELL, TERMINAL]);
    wm.fullscreen_requested(w(3), true);
    round(&mut wm);
    assert!(wm.is_swallowed(w(2)));
    assert!(wm.is_fullscreen(w(3)));
    assert_eq!(wm.focused_output(), Some(OutputId(2)));
    assert_eq!(wm.focused_window(), Some(w(4)));
}

#[test]
fn attention_the_terminal_asked_for_stays_until_someone_looks() {
    let asks = |wm: &Wm, id| wm.windows.get(&w(id)).unwrap().urgent;
    for looks in [true, false] {
        for before in [true, false] {
            let mut wm = terminal(Vec::new());
            act(&mut wm, Action::Workspace(2));
            if before {
                wm.activation_requested(w(2), false);
            }
            viewer(&mut wm);
            if !before {
                wm.activation_requested(w(2), false);
                round(&mut wm);
            }
            assert!(asks(&wm, 3));
            if looks {
                act(&mut wm, Action::FocusUrgent);
                assert_eq!(wm.focused_window(), Some(w(3)));
                act(&mut wm, Action::Workspace(2));
            }
            close(&mut wm, 3);
            assert_eq!(asks(&wm, 2), !looks);
        }
    }
}

#[test]
fn a_terminal_swallows_by_the_name_and_the_rules_it_opened_with() {
    let title = Rule {
        matches: vec![Match {
            title: Some("shell".to_string()),
            ..Match::default()
        }],
        wanted: swallows(),
        ..Rule::default()
    };
    let mut wm = dark(vec![title]);
    comes(&mut wm, 2, "console", TERMINAL, &[]);
    wm.window_title(w(2), Some("shell".to_string()));
    round(&mut wm);
    wm.window_title(w(2), Some("mpv film".to_string()));
    let mut without = wm.settings().clone();
    without.rules.clear();
    wm.settings_changed(without);
    let mut next = dark(Vec::new());
    comes(&mut next, 2, "console", TERMINAL, &[]);
    next.note_read(&wm.note());
    round(&mut next);
    for mut wm in [wm, next] {
        viewer(&mut wm);
        assert!(wm.is_swallowed(w(2)));
    }
}

#[test]
fn an_app_moved_by_hand_in_the_place_of_a_terminal_is_remembered() {
    let remembers = Wanted {
        remember: Some(true),
        ..Wanted::default()
    };
    let floats = Wanted {
        float: Some(true),
        ..Wanted::default()
    };
    let mut wm = terminal(vec![rule("viewer", remembers.clone())]);
    act(&mut wm, Action::Float);
    let stood = wm.placement(w(2));
    viewer(&mut wm);
    assert_eq!(wm.placement(w(3)), stood);
    act(&mut wm, Action::Move(Dir::Left));
    let left = wm.placement(w(3));
    assert_ne!(left, stood);
    let kept = crate::places_joined("", "", &wm.places_changed()).unwrap();
    let mut next = dark(vec![rule("viewer", remembers), rule("viewer", floats)]);
    assert!(next.places_read(&kept));
    open(&mut next, 3, "viewer", 12, &[]);
    assert_eq!(next.placement(w(3)), left);
}

#[test]
fn the_state_tells_which_window_the_terminal_is_behind() {
    let mut wm = terminal(Vec::new());
    viewer(&mut wm);
    let state = wm.state();
    let terminal = state
        .windows
        .iter()
        .find(|window| window.number == Some(102));
    let told = terminal.map(|window| (window.behind, window.workspace, window.shown));
    assert_eq!(told, Some((Some(103), Some(1), false)));
    assert_eq!(state.workspaces.first().map(|one| one.windows), Some(2));
}

#[test]
fn the_app_and_its_terminal_have_one_place_in_the_order_of_last_use() {
    let mut wm = terminal(Vec::new());
    open(&mut wm, 4, "other", 6, &[]);
    viewer(&mut wm);
    wm.clicked(w(4));
    round(&mut wm);
    act(&mut wm, Action::SwitchWindow(Way::Next));
    assert_eq!(wm.focused_window(), Some(w(3)));
    wm.clicked(w(4));
    round(&mut wm);
    close(&mut wm, 3);
    act(&mut wm, Action::SwitchWindow(Way::Next));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_terminal_that_a_key_brought_out_comes_right_after_its_app_in_the_order_of_last_use() {
    for launches in [true, false] {
        let mut wm = terminal(Vec::new());
        open(&mut wm, 5, "term", TERMINAL, &[]);
        wm.clicked(w(2));
        round(&mut wm);
        viewer(&mut wm);
        act(&mut wm, Action::Unswallow);
        assert_eq!(wm.focused_window(), Some(w(3)));
        if launches {
            open(&mut wm, 4, "viewer", 13, &[SHELL, TERMINAL]);
            assert!(wm.is_swallowed(w(2)));
            assert!(!wm.is_swallowed(w(5)));
        } else {
            act(&mut wm, Action::SwitchWindow(Way::Next));
            assert_eq!(wm.focused_window(), Some(w(2)));
        }
    }
}

#[test]
fn a_dialog_of_the_terminal_stands_in_the_middle_of_the_app_and_over_it() {
    let mut wm = terminal(Vec::new());
    act(&mut wm, Action::Float);
    act(&mut wm, Action::Move(Dir::Left));
    viewer(&mut wm);
    comes(&mut wm, 4, "term", TERMINAL, &[]);
    wm.window_parent(w(4), Some(w(2)));
    wm.window_dimensions(w(4), 100, 80);
    round(&mut wm);
    round(&mut wm);
    let app = wm.placement(w(3)).unwrap();
    let dialog = wm.placement(w(4)).unwrap();
    assert_eq!(dialog, dialog.centred_in(app));
    wm.clicked(w(3));
    round(&mut wm);
    let at = |id| wm.stack().iter().position(|other| *other == w(id));
    assert!(at(4) > at(3));
}
