use super::*;
use crate::geometry::{Dir, Rect};
use crate::keys::{ALT, Act, Action, DEFAULT_MODE, Drag, KEY_TAB, Key};
use crate::rules::{Match, Place, Rule, Wanted};
use crate::{MAX_WORKSPACE, Manage, Settings};

const SCREEN: Rect = Rect::new(0, 0, 1000, 800);
const RIGHT_SCREEN: Rect = Rect::new(1000, 0, 1000, 800);

fn w(n: u64) -> WindowId {
    WindowId(n)
}

fn round(wm: &mut Wm) -> Manage {
    let manage = wm.manage();
    wm.render();
    assert_eq!(wm.broken(), None);
    manage
}

fn screen(wm: &mut Wm, id: u64, rect: Rect) {
    wm.output_added(OutputId(id));
    wm.output_position(OutputId(id), rect.x, rect.y);
    wm.output_dimensions(OutputId(id), rect.width, rect.height);
    wm.output_identity(OutputId(id), format!("screen {id}"));
}

fn new_wm() -> Wm {
    let mut wm = Wm::new(Settings::i3(vec!["true".to_string()]));
    screen(&mut wm, 1, SCREEN);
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

fn three() -> Wm {
    let mut wm = new_wm();
    for id in 1..=3 {
        act(&mut wm, Action::Workspace(u32::try_from(id).unwrap()));
        open(&mut wm, id);
    }
    wm
}

fn tab(wm: &mut Wm, modifiers: u32) -> Manage {
    let (id, ..) = wm
        .settings()
        .bindings
        .keys()
        .find(|(_, _, key)| (key.keysym, key.modifiers) == (KEY_TAB, modifiers))
        .unwrap();
    wm.key_pressed(id);
    round(wm)
}

fn lets_go(wm: &mut Wm) {
    wm.modifiers_let_go();
    round(wm);
}

fn focus(wm: &Wm) -> u64 {
    wm.focused_window().unwrap().0
}

#[test]
fn a_quick_press_goes_to_the_window_used_before_and_back() {
    let mut wm = three();
    for wanted in [2, 3, 2, 3] {
        tab(&mut wm, ALT);
        lets_go(&mut wm);
        assert_eq!(focus(&wm), wanted);
        assert_eq!(wm.in_view(), Some(u32::try_from(wanted).unwrap()));
    }
}

#[test]
fn holding_alt_walks_through_all_windows_and_around() {
    let mut wm = three();
    let mut seen = Vec::new();
    for _ in 0..4 {
        tab(&mut wm, ALT);
        seen.push(focus(&wm));
    }
    assert_eq!(seen, [2, 1, 3, 2]);
    tab(&mut wm, ALT | SHIFT);
    tab(&mut wm, ALT | SHIFT);
    assert_eq!(focus(&wm), 1);
    lets_go(&mut wm);
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 3);
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 2);
}

#[test]
fn the_modifiers_are_watched_while_the_switch_runs() {
    let mut wm = three();
    assert_eq!(tab(&mut wm, ALT).watch, Some(ALT));
    assert_eq!(tab(&mut wm, ALT | SHIFT).watch, None);
    wm.modifiers_let_go();
    assert_eq!(round(&mut wm).watch, None);
    assert_eq!(tab(&mut wm, ALT).watch, Some(ALT));
    wm.clicked(w(2));
    assert_eq!(round(&mut wm).watch, Some(0));
    assert_eq!(round(&mut wm).watch, None);
}

#[test]
fn windows_passed_on_the_way_keep_everything_they_had() {
    let mut wm = three();
    screen(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    act(&mut wm, Action::Workspace(2));
    open(&mut wm, 4);
    act(&mut wm, Action::Fullscreen);
    act(&mut wm, Action::Workspace(3));
    act(&mut wm, Action::Workspace(1));
    let before = (wm.shown_workspace(OutputId(1)), wm.previous);
    assert_eq!(wm.last_used_first(), [w(1), w(3), w(4), w(2)]);
    for _ in 0..3 {
        tab(&mut wm, ALT);
    }
    assert_eq!(focus(&wm), 2);
    assert!(!wm.is_fullscreen(w(4)));
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 1);
    assert!(wm.is_fullscreen(w(4)));
    lets_go(&mut wm);
    assert_eq!((wm.shown_workspace(OutputId(1)), wm.previous), before);
    act(&mut wm, Action::PreviousWorkspace);
    assert_eq!(wm.in_view(), Some(3));
}

#[test]
fn the_way_back_leads_to_the_workspace_where_the_switch_began() {
    let mut wm = three();
    tab(&mut wm, ALT);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(wm.in_view(), Some(1));
    act(&mut wm, Action::PreviousWorkspace);
    assert_eq!(wm.in_view(), Some(3));
}

#[test]
fn an_urgent_window_that_is_only_passed_stays_urgent() {
    let mut wm = three();
    wm.activation_requested(w(2), false);
    round(&mut wm);
    tab(&mut wm, ALT);
    tab(&mut wm, ALT);
    assert!(wm.windows.get(&w(2)).unwrap().urgent);
    lets_go(&mut wm);
    act(&mut wm, Action::FocusUrgent);
    assert_eq!(focus(&wm), 2);
}

#[test]
fn what_happens_meanwhile_ends_the_switch_where_it_stands() {
    let happens: [fn(&mut Wm); 6] = [
        |wm| {
            wm.act(Action::Maximize);
        },
        |wm| wm.window_closed(w(1)),
        |wm| wm.output_free(OutputId(1), Rect::new(0, 30, 1000, 770)),
        |wm| wm.clicked(w(2)),
        |wm| wm.fullscreen_requested(w(2), true),
        |wm| {
            let settings = wm.settings().clone();
            wm.settings_changed(settings);
        },
    ];
    for happens in happens {
        let mut wm = three();
        tab(&mut wm, ALT);
        happens(&mut wm);
        round(&mut wm);
        assert_eq!(focus(&wm), 2);
        assert!(!wm.is_switching());
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 3);
    }
}

#[test]
fn the_mouse_takes_no_focus_while_the_switch_runs() {
    let mut wm = new_wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    open(&mut wm, 3);
    tab(&mut wm, ALT);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    round(&mut wm);
    assert_eq!(focus(&wm), 2);
    lets_go(&mut wm);
    wm.pointer_moved();
    assert_eq!(focus(&wm), 1);
}

#[test]
fn without_a_modifier_each_call_is_a_switch_of_its_own() {
    let mut wm = three();
    for wanted in [2, 3, 2] {
        wm.act(Action::SwitchWindow(Way::Next));
        assert_eq!(round(&mut wm).watch, None);
        assert_eq!(focus(&wm), wanted);
    }
    act(&mut wm, Action::SwitchWindow(Way::Previous));
    assert_eq!(focus(&wm), 1);
}

#[test]
fn windows_out_of_sight_in_a_scratchpad_are_passed_over() {
    let mut wm = three();
    act(&mut wm, Action::SendToScratchpad(String::new()));
    act(&mut wm, Action::Workspace(2));
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 1);
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 2);
    assert!(wm.is_stowed(w(3)));
}

#[test]
fn from_an_empty_workspace_the_first_press_goes_to_the_last_used_window() {
    let mut wm = three();
    act(&mut wm, Action::Workspace(7));
    assert_eq!(wm.focused_window(), None);
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 3);
    let mut none = new_wm();
    round(&mut none);
    tab(&mut none, ALT);
    assert_eq!(none.focused_window(), None);
}

#[test]
fn the_order_is_kept_over_a_restart() {
    let mut wm = three();
    act(&mut wm, Action::Workspace(1));
    let mut next = new_wm();
    for id in 1..=3 {
        next.window_opened(w(id + 10));
        next.window_identified(w(id + 10), id + 100);
    }
    next.note_read(&wm.note());
    round(&mut next);
    let seen: Vec<u64> = (0..3)
        .map(|_| {
            tab(&mut next, ALT);
            focus(&next)
        })
        .collect();
    assert_eq!(seen, [13, 12, 11]);
}

#[test]
fn alt_as_the_modifier_keeps_its_tab_for_the_way_back() {
    let bindings = crate::keys::Bindings::i3(ALT, Vec::new());
    let tabs: Vec<Act> = bindings
        .keys()
        .filter(|(_, _, key)| key.keysym == KEY_TAB)
        .map(|(_, _, key)| key.action.clone())
        .collect();
    assert_eq!(tabs, [Act::Named(Action::PreviousWorkspace)]);
}

#[test]
fn stepping_through_workspaces_goes_by_number_and_around_over_all_screens() {
    let mut wm = three();
    screen(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    let numbers = wm.workspace_numbers();
    assert_eq!(numbers.len(), 4);
    for number in numbers.iter().chain(&numbers) {
        act(&mut wm, Action::StepWorkspace(Way::Next));
        let at = numbers.iter().position(|other| other == number).unwrap();
        let after = (at + 3) % 4;
        assert_eq!(wm.in_view(), numbers.get(after).copied());
    }
    let here = wm.in_view();
    act(&mut wm, Action::StepWorkspace(Way::Next));
    act(&mut wm, Action::StepWorkspace(Way::Previous));
    assert_eq!(wm.in_view(), here);
}

#[test]
fn a_window_that_opens_in_the_same_round_ends_the_switch() {
    let mut wm = three();
    wm.window_opened(w(4));
    wm.act(Action::Workspace(1));
    tab(&mut wm, ALT);
    assert!(!wm.is_switching());
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert!(wm.window_workspace(w(4)).is_some());
}

#[test]
fn windows_used_one_after_the_other_within_a_round_are_all_remembered() {
    let mut wm = new_wm();
    for id in 1..=3 {
        open(&mut wm, id);
    }
    wm.clicked(w(1));
    wm.pointer_entered(Some(w(2)));
    wm.pointer_moved();
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), 1);
    wm.clicked(w(2));
    act(&mut wm, Action::Focus(Dir::Left));
    assert_ne!(focus(&wm), 2);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), 2);
}

#[test]
fn a_window_that_asks_for_attention_during_the_switch_stays_urgent_when_it_is_passed() {
    for already_there in [false, true] {
        let mut wm = three();
        act(&mut wm, Action::Workspace(4));
        open(&mut wm, 4);
        tab(&mut wm, ALT);
        if already_there {
            tab(&mut wm, ALT);
        }
        wm.activation_requested(w(2), false);
        round(&mut wm);
        if !already_there {
            tab(&mut wm, ALT);
        }
        assert_eq!(focus(&wm), 2);
        tab(&mut wm, ALT);
        lets_go(&mut wm);
        assert_eq!(focus(&wm), 1);
        act(&mut wm, Action::FocusUrgent);
        assert_eq!(focus(&wm), 2);
    }
}

#[test]
fn a_repeated_key_steps_only_while_its_switch_runs() {
    let mut wm = three();
    wm.settings.bindings.bind(
        DEFAULT_MODE,
        Key {
            keysym: KEY_TAB,
            modifiers: ALT,
            action: Action::SwitchWindow(Way::Next).into(),
            repeat: true,
        },
    );
    tab(&mut wm, ALT);
    let (id, ..) = wm
        .settings()
        .bindings
        .keys()
        .find(|(_, _, key)| (key.keysym, key.modifiers) == (KEY_TAB, ALT))
        .unwrap();
    wm.key_repeated(id);
    round(&mut wm);
    assert_eq!(focus(&wm), 1);
    lets_go(&mut wm);
    wm.key_repeated(id);
    round(&mut wm);
    assert_eq!(focus(&wm), 1);
}

#[test]
fn windows_on_a_held_screen_are_passed_over_while_another_is_lit() {
    let mut wm = three();
    screen(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    let right = wm
        .workspace_numbers()
        .into_iter()
        .find(|number| *number > 3)
        .unwrap();
    act(&mut wm, Action::Workspace(right));
    open(&mut wm, 4);
    act(&mut wm, Action::Workspace(3));
    wm.output_held(OutputId(2), true);
    round(&mut wm);
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 2);
    tab(&mut wm, ALT);
    tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 3);
    lets_go(&mut wm);
    act(&mut wm, Action::StepWorkspace(Way::Next));
    assert_eq!(wm.in_view(), Some(1));
    act(&mut wm, Action::Workspace(3));
    wm.output_held(OutputId(2), false);
    round(&mut wm);
    for wanted in [1, 4, 2] {
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), wanted);
    }
}

#[test]
fn a_window_on_a_held_screen_is_not_called_by_its_number_while_another_is_lit() {
    let mut wm = three();
    screen(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    let right = *wm.workspace_numbers().last().unwrap();
    act(&mut wm, Action::Workspace(right));
    open(&mut wm, 4);
    for id in 1..=4 {
        wm.window_identified(w(id), 100 + id);
    }
    act(&mut wm, Action::Workspace(3));
    wm.output_held(OutputId(2), true);
    round(&mut wm);
    act(&mut wm, Action::FocusWindow(104));
    assert_eq!(focus(&wm), 3);
    act(&mut wm, Action::FocusWindow(101));
    assert_eq!(focus(&wm), 1);
    wm.output_held(OutputId(1), true);
    round(&mut wm);
    act(&mut wm, Action::FocusWindow(104));
    assert_eq!(focus(&wm), 4);
    act(&mut wm, Action::FocusWindow(101));
    wm.output_held(OutputId(1), false);
    wm.output_held(OutputId(2), false);
    round(&mut wm);
    act(&mut wm, Action::FocusWindow(104));
    assert_eq!(focus(&wm), 4);
}

#[test]
fn a_window_clicked_just_before_something_else_moves_the_focus_is_remembered() {
    let then: [fn(&mut Wm); 3] = [
        |wm| wm.workspace_requested(2),
        |wm| {
            wm.pointer_entered(Some(w(4)));
            wm.drag_wanted(Drag::Move);
        },
        |wm| {
            wm.window_opened(w(5));
            wm.window_identified(w(5), 105);
        },
    ];
    for then in then {
        let mut wm = three();
        open(&mut wm, 4);
        open(&mut wm, 6);
        act(&mut wm, Action::Workspace(2));
        act(&mut wm, Action::Workspace(3));
        wm.clicked(w(3));
        round(&mut wm);
        wm.clicked(w(6));
        then(&mut wm);
        round(&mut wm);
        assert_ne!(focus(&wm), 6);
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 6);
    }
}

#[test]
fn a_line_of_last_use_with_a_mistake_is_ignored_whole_and_the_last_mention_counts() {
    let read = |line: &str| {
        crate::note::Snapshot::read(&format!("bach-wm note 1\n{line}\n"))
            .unwrap()
            .used
    };
    assert_eq!(read("used 42 bad 17"), Vec::<u64>::new());
    assert_eq!(read("used 42 17 42"), [42, 17]);
}

#[test]
fn an_app_that_covered_its_screen_is_told_so_again_once_it_was_passed() {
    for cover in [Action::Fullscreen, Action::Maximize] {
        let mut wm = new_wm();
        open(&mut wm, 3);
        act(&mut wm, Action::Workspace(2));
        open(&mut wm, 2);
        open(&mut wm, 1);
        wm.act(cover.clone());
        let told = |manage: &Manage| {
            let of = |list: &[(WindowId, bool)]| list.iter().copied().find(|(id, _)| *id == w(1));
            let size = manage.sizes.iter().copied().find(|(id, ..)| *id == w(1));
            (of(&manage.fullscreen), of(&manage.maximized), size)
        };
        let covering = told(&round(&mut wm));
        assert!(covering.2.is_some());
        let edges = wm.windows.get(&w(1)).unwrap().sent.edges;
        let passed = told(&tab(&mut wm, ALT));
        assert_eq!(focus(&wm), 2);
        assert_ne!(passed, covering);
        assert_eq!(told(&tab(&mut wm, ALT)), covering);
        assert_eq!(focus(&wm), 3);
        assert_eq!(wm.windows.get(&w(1)).unwrap().sent.edges, edges);
        lets_go(&mut wm);
        let back = told(&{
            wm.act(Action::Workspace(2));
            round(&mut wm)
        });
        assert_eq!(back, (None, None, None));
    }
}

#[test]
fn a_dialog_that_was_only_passed_stands_where_it_would_have_stood() {
    let stood = |previews: bool| {
        let mut wm = new_wm();
        open(&mut wm, 3);
        act(&mut wm, Action::Workspace(2));
        open(&mut wm, 1);
        open(&mut wm, 2);
        act(&mut wm, Action::Workspace(1));
        wm.maximize_requested(w(1), true);
        wm.window_opened(w(4));
        wm.window_identified(w(4), 104);
        wm.window_parent(w(4), Some(w(1)));
        wm.window_dimensions(w(4), 200, 100);
        round(&mut wm);
        if previews {
            tab(&mut wm, ALT);
            assert_eq!(focus(&wm), 2);
            round(&mut wm);
            tab(&mut wm, ALT | SHIFT);
            assert_eq!(focus(&wm), 3);
            lets_go(&mut wm);
        }
        wm.act(Action::Workspace(2));
        round(&mut wm);
        round(&mut wm);
        (wm.placement(w(4)), wm.is_maximized(w(1)))
    };
    let plain = stood(false);
    assert!(plain.0.is_some());
    assert_eq!(stood(true), plain);
}

#[test]
fn a_window_dragged_while_alt_is_held_stays_where_it_was_put() {
    for released in [true, false] {
        let mut wm = new_wm();
        for id in 1..=3 {
            open(&mut wm, id);
        }
        act(&mut wm, Action::Float);
        wm.pointer_entered(Some(w(3)));
        wm.drag_wanted(Drag::Move);
        round(&mut wm);
        let at = wm.placement(w(3)).unwrap();
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 2);
        assert_eq!(wm.placement(w(3)), Some(at));
        wm.drag_moved(40, 30);
        round(&mut wm);
        if released {
            wm.drag_released();
            round(&mut wm);
        }
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 3);
        assert_eq!(wm.placement(w(3)), Some(at.moved(40, 30)));
    }
}

#[test]
fn a_dialog_that_was_only_passed_gets_the_size_it_had_chosen_again() {
    let mut wm = new_wm();
    open(&mut wm, 3);
    act(&mut wm, Action::Workspace(2));
    open(&mut wm, 1);
    wm.window_opened(w(4));
    wm.window_identified(w(4), 104);
    wm.window_parent(w(4), Some(w(1)));
    wm.act(Action::Workspace(1));
    round(&mut wm);
    wm.window_dimensions(w(4), 300, 200);
    wm.fullscreen_requested(w(4), true);
    round(&mut wm);
    assert_eq!(wm.windows[&w(4)].sent.size, None);
    let told = |manage: &Manage| {
        let size = manage.sizes.iter().copied().find(|(id, ..)| *id == w(4));
        let full = manage
            .fullscreen
            .iter()
            .copied()
            .find(|(id, _)| *id == w(4));
        (size, full)
    };
    let passed = tab(&mut wm, ALT | SHIFT);
    assert_eq!(told(&passed), (Some((w(4), 1000, 800)), Some((w(4), true))));
    wm.window_dimensions(w(4), 1000, 800);
    let back = tab(&mut wm, ALT);
    assert_eq!(focus(&wm), 3);
    assert_eq!(told(&back), (Some((w(4), 300, 200)), Some((w(4), false))));
    assert_eq!(wm.windows[&w(4)].size, (300, 200));
    wm.window_dimensions(w(4), 1000, 800);
    let again = tab(&mut wm, ALT | SHIFT);
    assert_eq!(told(&again), (Some((w(4), 1000, 800)), Some((w(4), true))));
    let back = tab(&mut wm, ALT);
    assert_eq!(told(&back), (Some((w(4), 300, 200)), Some((w(4), false))));
}

#[test]
fn a_size_an_app_takes_by_itself_while_it_is_passed_is_kept() {
    for (before, during) in [(None, (300, 200)), (Some((300, 200)), (400, 250))] {
        let mut wm = new_wm();
        open(&mut wm, 3);
        act(&mut wm, Action::Workspace(2));
        open(&mut wm, 1);
        wm.window_opened(w(4));
        wm.window_identified(w(4), 104);
        wm.window_parent(w(4), Some(w(1)));
        wm.act(Action::Workspace(1));
        round(&mut wm);
        if let Some((width, height)) = before {
            wm.window_dimensions(w(4), width, height);
            round(&mut wm);
        }
        tab(&mut wm, ALT | SHIFT);
        assert_eq!(focus(&wm), 4);
        round(&mut wm);
        wm.window_dimensions(w(4), during.0, during.1);
        round(&mut wm);
        round(&mut wm);
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 3);
        lets_go(&mut wm);
        act(&mut wm, Action::Workspace(2));
        round(&mut wm);
        let rect = wm.placement(w(4)).unwrap();
        assert_eq!((rect.width, rect.height), during);
        assert_eq!(wm.windows[&w(4)].sent.size, Some(during));
    }
}

#[test]
fn a_dialog_that_grows_while_a_switch_runs_is_never_asked_to_shrink_again() {
    for grows_again in [false, true] {
        let mut wm = three();
        wm.window_opened(w(4));
        wm.window_identified(w(4), 104);
        wm.window_parent(w(4), Some(w(1)));
        wm.window_dimensions(w(4), 300, 200);
        round(&mut wm);
        assert_eq!(wm.windows[&w(4)].sent.size, None);
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 2);
        wm.window_dimensions(w(4), 400, 250);
        tab(&mut wm, ALT);
        assert_eq!(wm.in_view(), Some(1));
        let mut size = (400, 250);
        round(&mut wm);
        assert_eq!(wm.windows[&w(4)].sent.size, Some(size));
        let asked = |manage: &Manage| manage.sizes.iter().any(|(id, ..)| *id == w(4));
        assert!(!asked(&tab(&mut wm, ALT | SHIFT)));
        assert_eq!(focus(&wm), 2);
        if grows_again {
            size = (500, 300);
            wm.window_dimensions(w(4), size.0, size.1);
            tab(&mut wm, ALT);
            round(&mut wm);
            assert!(!asked(&tab(&mut wm, ALT | SHIFT)));
        }
        lets_go(&mut wm);
        act(&mut wm, Action::Workspace(1));
        round(&mut wm);
        let rect = wm.placement(w(4)).unwrap();
        assert_eq!((rect.width, rect.height), size);
    }
}

#[test]
fn a_late_answer_to_a_size_of_a_preview_changes_no_place() {
    for let_go_first in [false, true] {
        let mut wm = three();
        wm.window_opened(w(4));
        wm.window_identified(w(4), 104);
        wm.window_parent(w(4), Some(w(1)));
        wm.window_dimensions(w(4), 300, 200);
        wm.fullscreen_requested(w(4), true);
        round(&mut wm);
        tab(&mut wm, ALT | SHIFT);
        assert_eq!(focus(&wm), 4);
        assert_eq!(wm.windows[&w(4)].sent.size, Some((1000, 800)));
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), 3);
        if let_go_first {
            lets_go(&mut wm);
        }
        wm.window_dimensions(w(4), 1000, 800);
        round(&mut wm);
        if !let_go_first {
            lets_go(&mut wm);
        }
        wm.fullscreen_requested(w(4), false);
        act(&mut wm, Action::Workspace(1));
        round(&mut wm);
        let rect = wm.placement(w(4)).unwrap();
        assert_eq!((rect.width, rect.height), (300, 200));
        wm.fullscreen_requested(w(4), true);
        round(&mut wm);
        wm.window_dimensions(w(4), 1000, 800);
        assert_eq!(wm.windows[&w(4)].size, (1000, 800));
    }
}

#[test]
fn a_dialog_passed_twice_stands_at_its_own_size_over_its_parent() {
    let mut wm = three();
    wm.window_opened(w(4));
    wm.window_identified(w(4), 104);
    wm.window_parent(w(4), Some(w(1)));
    wm.window_dimensions(w(4), 300, 200);
    wm.fullscreen_requested(w(4), true);
    round(&mut wm);
    tab(&mut wm, ALT | SHIFT);
    assert_eq!(focus(&wm), 4);
    tab(&mut wm, ALT);
    wm.window_dimensions(w(4), 1000, 800);
    round(&mut wm);
    for wanted in [2, 1] {
        tab(&mut wm, ALT);
        assert_eq!(focus(&wm), wanted);
    }
    round(&mut wm);
    lets_go(&mut wm);
    round(&mut wm);
    let rect = wm.placement(w(4)).unwrap();
    assert_eq!((rect.width, rect.height), (300, 200));
    assert_eq!(wm.windows[&w(4)].sent.size, Some((300, 200)));
}

fn on_two_screens() -> Wm {
    let mut wm = new_wm();
    screen(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    open(&mut wm, 1);
    open(&mut wm, 2);
    act(&mut wm, Action::Focus(Dir::Right));
    assert_eq!(wm.focused_output(), Some(OutputId(2)));
    open(&mut wm, 3);
    open(&mut wm, 4);
    act(&mut wm, Action::Focus(Dir::Left));
    act(&mut wm, Action::Focus(Dir::Left));
    assert_eq!(focus(&wm), 2);
    wm
}

#[test]
fn a_window_that_had_the_keys_only_while_the_mouse_passed_its_screen_was_not_used() {
    let mut wm = on_two_screens();
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    assert_eq!(focus(&wm), 3);
    goes_on_to_the_fourth_and_back(wm);
}

fn goes_on_to_the_fourth_and_back(mut wm: Wm) {
    let fresh = focus(&wm) - 3;
    wm.pointer_entered(Some(w(fresh + 4)));
    wm.pointer_moved();
    round(&mut wm);
    assert_eq!(focus(&wm), fresh + 4);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), fresh + 2);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_whatever_a_window_out_of_sight_does() {
    let mut wm = on_two_screens();
    act(&mut wm, Action::Workspace(7));
    open(&mut wm, 7);
    act(&mut wm, Action::Workspace(1));
    wm.clicked(w(2));
    round(&mut wm);
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    assert_eq!(focus(&wm), 3);
    wm.maximize_requested(w(7), true);
    round(&mut wm);
    assert!(wm.is_maximized(w(7)));
    goes_on_to_the_fourth_and_back(wm);
}

fn quiet_log(wm: &mut Wm, wanted: Wanted) {
    let mut settings = wm.settings().clone();
    settings.rules.push(Rule {
        matches: vec![Match {
            app_id: Some("log".to_string()),
            ..Match::default()
        }],
        wanted: Wanted {
            focus: Some(false),
            ..wanted
        },
        ..Rule::default()
    });
    wm.settings_changed(settings);
}

fn log_opens(wm: &mut Wm, id: u64) {
    wm.window_opened(w(id));
    wm.window_app_id(w(id), Some("log".to_string()));
    wm.window_process(w(id), 21, vec![20]);
    wm.window_identified(w(id), id + 100);
    round(wm);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_when_an_app_opens_big_and_quietly_in_sight() {
    for (fullscreen, swallowed) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut wm = on_two_screens();
        let place = (!swallowed).then_some(Place::Workspace(1));
        let wanted = Wanted {
            place,
            fullscreen: Some(fullscreen),
            maximize: Some(!fullscreen),
            ..Wanted::default()
        };
        quiet_log(&mut wm, wanted);
        if swallowed {
            wm.window_process(w(1), 20, Vec::new());
            wm.windows.get_mut(&w(1)).unwrap().swallows = true;
        }
        wm.pointer_arrived(OutputId(2));
        round(&mut wm);
        assert_eq!(focus(&wm), 3);
        log_opens(&mut wm, 9);
        assert_eq!(wm.is_fullscreen(w(9)), fullscreen);
        assert_eq!(wm.is_maximized(w(9)), !fullscreen);
        assert_eq!(wm.is_swallowed(w(1)), swallowed);
        assert_eq!(focus(&wm), 3);
        goes_on_to_the_fourth_and_back(wm);
    }
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_when_one_opens_behind_it() {
    let mut wm = on_two_screens();
    quiet_log(&mut wm, Wanted::default());
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    log_opens(&mut wm, 9);
    assert_eq!(wm.window_workspace(w(9)), wm.window_workspace(w(3)));
    assert_eq!(focus(&wm), 3);
    goes_on_to_the_fourth_and_back(wm);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_when_a_dialog_opens_out_of_sight() {
    let mut wm = on_two_screens();
    act(&mut wm, Action::Workspace(7));
    open(&mut wm, 7);
    act(&mut wm, Action::Workspace(1));
    wm.clicked(w(2));
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    wm.window_opened(w(8));
    wm.window_identified(w(8), 108);
    wm.window_parent(w(8), Some(w(7)));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(8)), Some(7));
    assert_eq!(focus(&wm), 3);
    goes_on_to_the_fourth_and_back(wm);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_when_a_pinned_one_comes_from_a_lost_screen() {
    let mut wm = on_two_screens();
    screen(&mut wm, 3, Rect::new(2000, 0, 1000, 800));
    round(&mut wm);
    act(&mut wm, Action::Focus(Dir::Right));
    act(&mut wm, Action::Focus(Dir::Right));
    act(&mut wm, Action::Focus(Dir::Right));
    assert_eq!(wm.focused_output(), Some(OutputId(3)));
    open(&mut wm, 8);
    act(&mut wm, Action::Float);
    act(&mut wm, Action::Pin);
    wm.clicked(w(3));
    wm.clicked(w(4));
    round(&mut wm);
    wm.pointer_arrived(OutputId(1));
    round(&mut wm);
    assert_eq!(focus(&wm), 2);
    wm.output_removed(OutputId(3));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(8)), wm.window_workspace(w(2)));
    assert_eq!(focus(&wm), 2);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    round(&mut wm);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), 4);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_when_its_monitor_goes() {
    for one_closes in [false, true] {
        let mut wm = on_two_screens();
        if one_closes {
            act(&mut wm, Action::Focus(Dir::Right));
            open(&mut wm, 5);
            wm.clicked(w(3));
            wm.clicked(w(5));
            wm.clicked(w(2));
        }
        wm.pointer_arrived(OutputId(2));
        round(&mut wm);
        wm.output_removed(OutputId(2));
        if one_closes {
            assert_eq!(wm.passed, Some(wm.passes()));
            wm.window_closed(w(5));
        }
        round(&mut wm);
        assert_eq!(wm.focused_output(), Some(OutputId(1)));
        assert_eq!(focus(&wm), 3);
        goes_on_to_the_fourth_and_back(wm);
    }
}

#[test]
fn the_mouse_on_a_monitor_told_in_the_same_breath_takes_the_focus_there() {
    let mut wm = new_wm();
    round(&mut wm);
    open(&mut wm, 1);
    screen(&mut wm, 2, RIGHT_SCREEN);
    wm.pointer_arrived(OutputId(2));
    let orders = wm.act(Action::Run(vec!["foot".to_string()]));
    assert_eq!(orders.len(), 1);
    assert!(wm.default_waits());
    assert_eq!(round(&mut wm).default_output, Some(OutputId(2)));
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), wm.shown_workspace(OutputId(2)));
    assert_ne!(wm.window_workspace(w(2)), wm.window_workspace(w(1)));
}

#[test]
fn a_monitor_that_gets_no_workspace_takes_no_focus_from_the_mouse() {
    let mut wm = new_wm();
    let mut settings = wm.settings().clone();
    settings.ties = (1..=MAX_WORKSPACE)
        .map(|number| (number, "screen 1".to_string()))
        .collect();
    wm.settings_changed(settings);
    round(&mut wm);
    open(&mut wm, 1);
    screen(&mut wm, 2, RIGHT_SCREEN);
    wm.pointer_arrived(OutputId(2));
    assert_eq!(wm.focused_output(), Some(OutputId(1)));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(OutputId(2)), None);
    assert_eq!(focus(&wm), 1);
}

#[test]
fn a_window_that_comes_back_with_its_monitor_under_a_passing_mouse_was_not_used() {
    let mut wm = on_two_screens();
    wm.output_removed(OutputId(2));
    round(&mut wm);
    wm.output_added(OutputId(3));
    wm.output_position(OutputId(3), RIGHT_SCREEN.x, RIGHT_SCREEN.y);
    wm.output_dimensions(OutputId(3), RIGHT_SCREEN.width, RIGHT_SCREEN.height);
    wm.output_identity(OutputId(3), "screen 2".to_string());
    wm.pointer_arrived(OutputId(3));
    round(&mut wm);
    assert_eq!(wm.focused_output(), Some(OutputId(3)));
    assert_eq!(focus(&wm), 3);
    goes_on_to_the_fourth_and_back(wm);
}

#[test]
fn a_window_used_that_goes_home_with_its_monitor_was_used_also_when_the_mouse_comes_there() {
    let mut wm = on_two_screens();
    wm.clicked(w(3));
    round(&mut wm);
    wm.output_removed(OutputId(2));
    round(&mut wm);
    assert_eq!(focus(&wm), 3);
    wm.output_added(OutputId(3));
    wm.output_position(OutputId(3), RIGHT_SCREEN.x, RIGHT_SCREEN.y);
    wm.output_dimensions(OutputId(3), RIGHT_SCREEN.width, RIGHT_SCREEN.height);
    wm.output_identity(OutputId(3), "screen 2".to_string());
    wm.pointer_arrived(OutputId(3));
    assert_eq!(wm.passed, None);
    round(&mut wm);
    assert_eq!(focus(&wm), 3);
}

#[test]
fn a_fullscreen_window_passed_by_the_mouse_was_not_used_when_one_opens_under_it() {
    let mut wm = on_two_screens();
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    wm.fullscreen_requested(w(3), true);
    round(&mut wm);
    open(&mut wm, 5);
    assert_eq!(focus(&wm), 3);
    wm.fullscreen_requested(w(3), false);
    round(&mut wm);
    goes_on_to_the_fourth_and_back(wm);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_when_its_own_app_makes_it_big() {
    for fullscreen in [true, false] {
        let mut wm = on_two_screens();
        wm.pointer_arrived(OutputId(2));
        round(&mut wm);
        for on in [true, false] {
            if fullscreen {
                wm.fullscreen_requested(w(3), on);
            } else {
                wm.maximize_requested(w(3), on);
            }
            round(&mut wm);
            assert_eq!(wm.is_fullscreen(w(3)) || wm.is_maximized(w(3)), on);
        }
        assert_eq!(focus(&wm), 3);
        goes_on_to_the_fourth_and_back(wm);
    }
}

#[test]
fn a_window_that_gets_the_keyboard_under_a_passing_mouse_from_another_was_used() {
    for way in [
        "opens",
        "swallows",
        "joins its parent",
        "opens big and quietly",
    ] {
        let mut wm = on_two_screens();
        if way == "opens big and quietly" {
            let wanted = Wanted {
                maximize: Some(true),
                ..Wanted::default()
            };
            quiet_log(&mut wm, wanted);
        }
        wm.window_process(w(3), 20, Vec::new());
        wm.windows.get_mut(&w(3)).unwrap().swallows = way == "swallows";
        wm.pointer_arrived(OutputId(2));
        round(&mut wm);
        let used = if way == "joins its parent" {
            wm.window_parent(w(1), Some(w(3)));
            round(&mut wm);
            1
        } else {
            log_opens(&mut wm, 9);
            9
        };
        assert_eq!(wm.is_swallowed(w(3)), way == "swallows");
        assert_eq!(focus(&wm), used, "{way}");
        wm.maximize_requested(w(used), false);
        round(&mut wm);
        wm.pointer_entered(Some(w(4)));
        wm.pointer_moved();
        round(&mut wm);
        tab(&mut wm, ALT);
        lets_go(&mut wm);
        assert_eq!(focus(&wm), used, "{way}");
    }
}

#[test]
fn a_window_whose_app_takes_the_focus_under_a_passing_mouse_was_used() {
    let mut wm = on_two_screens();
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    for on in [true, false] {
        wm.fullscreen_requested(w(4), on);
        round(&mut wm);
        assert_eq!(focus(&wm), 4);
    }
    wm.pointer_entered(Some(w(3)));
    wm.pointer_moved();
    round(&mut wm);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), 4);
}

#[test]
fn a_window_whose_app_takes_the_focus_was_used_also_when_the_passed_one_closes_at_once() {
    let mut wm = on_two_screens();
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    wm.fullscreen_requested(w(4), true);
    wm.window_closed(w(3));
    round(&mut wm);
    assert_eq!(focus(&wm), 4);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    round(&mut wm);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), 4);
}

#[test]
fn the_window_after_one_that_closed_under_a_passing_mouse_was_not_used_either() {
    let mut wm = on_two_screens();
    act(&mut wm, Action::Focus(Dir::Right));
    open(&mut wm, 5);
    wm.clicked(w(3));
    wm.clicked(w(5));
    wm.clicked(w(2));
    round(&mut wm);
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    assert_eq!(focus(&wm), 5);
    wm.window_closed(w(5));
    round(&mut wm);
    assert_eq!(focus(&wm), 3);
    goes_on_to_the_fourth_and_back(wm);
}

#[test]
fn a_window_passed_by_the_mouse_was_not_used_after_a_restart_either() {
    for its_monitor_is_there in [true, false] {
        let mut wm = on_two_screens();
        wm.pointer_arrived(OutputId(2));
        round(&mut wm);
        let mut next = new_wm();
        if its_monitor_is_there {
            screen(&mut next, 2, RIGHT_SCREEN);
        }
        for id in 1..=4 {
            next.window_opened(w(id + 10));
            next.window_identified(w(id + 10), id + 100);
        }
        next.note_read(&wm.note());
        round(&mut next);
        assert_eq!(focus(&next), 13);
        goes_on_to_the_fourth_and_back(next);
    }
}

#[test]
fn a_window_the_mouse_gave_the_keys_by_its_screen_was_used_once_a_key_or_the_mouse_says_so() {
    for way in ["key", "click", "drag", "token", "bar", "pointing"] {
        let mut wm = on_two_screens();
        wm.pointer_arrived(OutputId(2));
        round(&mut wm);
        wm.pointer_entered(Some(w(3)));
        match way {
            "key" => act(&mut wm, Action::Focus(Dir::Right)),
            "click" => wm.clicked(w(3)),
            "drag" => {
                wm.drag_wanted(Drag::Move);
                wm.drag_released();
            }
            "token" => wm.activation_requested(w(3), true),
            "bar" => wm.workspace_requested(wm.window_workspace(w(3)).unwrap()),
            _ => wm.pointer_moved(),
        }
        wm.pointer_entered(Some(w(4)));
        wm.pointer_moved();
        round(&mut wm);
        assert_eq!(focus(&wm), 4);
        tab(&mut wm, ALT);
        lets_go(&mut wm);
        assert_eq!(focus(&wm), 3, "by {way}");
    }
}

#[test]
fn the_mouse_on_another_screen_takes_no_focus_while_the_switch_runs() {
    let mut wm = on_two_screens();
    tab(&mut wm, ALT);
    let on = wm.focused_output();
    for id in [1, 2] {
        wm.pointer_arrived(OutputId(id));
        assert_eq!(wm.focused_output(), on);
    }
    assert!(wm.is_switching());
}

#[test]
fn a_window_clicked_right_before_the_mouse_went_to_another_screen_was_used() {
    let mut wm = on_two_screens();
    wm.clicked(w(1));
    wm.pointer_arrived(OutputId(2));
    round(&mut wm);
    assert_eq!(focus(&wm), 3);
    tab(&mut wm, ALT);
    lets_go(&mut wm);
    assert_eq!(focus(&wm), 1);
}
