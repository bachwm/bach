use super::*;
use crate::geometry::Dir;
use crate::keys::{ALT, Action, BindingId, Drag, KEY_TAB, SHIFT, Way};
use crate::{Render, Settings};

const SCREEN: Rect = Rect::new(0, 0, 1000, 800);
const RIGHT_SCREEN: Rect = Rect::new(1000, 0, 1000, 800);

fn w(n: u64) -> WindowId {
    WindowId(n)
}

fn round(wm: &mut Wm) -> Render {
    for (id, width, height) in wm.manage().sizes {
        wm.window_dimensions(id, width, height);
    }
    let render = wm.render();
    assert_eq!(wm.broken(), None);
    render
}

fn screen(wm: &mut Wm, id: u64, rect: Rect) {
    wm.output_added(OutputId(id));
    wm.output_position(OutputId(id), rect.x, rect.y);
    wm.output_dimensions(OutputId(id), rect.width, rect.height);
}

fn open(wm: &mut Wm, id: u64) -> Option<PointerTo> {
    wm.window_opened(w(id));
    round(wm).pointer
}

fn act(wm: &mut Wm, action: Action) -> Option<PointerTo> {
    wm.act(action);
    round(wm).pointer
}

fn onto(id: u64) -> Option<PointerTo> {
    Some(PointerTo::Window(w(id)))
}

fn tab(wm: &Wm, modifiers: u32) -> BindingId {
    let mut keys = wm.settings().bindings.keys();
    keys.find(|(_, _, key)| (key.keysym, key.modifiers) == (KEY_TAB, modifiers))
        .map(|(id, ..)| id)
        .unwrap()
}

fn two_on_two_screens() -> Wm {
    let mut wm = Wm::new(Settings::i3(vec!["true".to_string()]));
    screen(&mut wm, 1, SCREEN);
    screen(&mut wm, 2, RIGHT_SCREEN);
    assert_eq!(open(&mut wm, 1), None);
    assert_eq!(open(&mut wm, 2), None);
    wm
}

#[test]
fn a_key_that_moves_the_focus_brings_the_mouse_along_once() {
    let mut wm = two_on_two_screens();
    assert_eq!(act(&mut wm, Action::Focus(Dir::Left)), onto(1));
    assert_eq!(round(&mut wm).pointer, None);
    assert_eq!(act(&mut wm, Action::Focus(Dir::Left)), None);
    assert_eq!(act(&mut wm, Action::Focus(Dir::Right)), onto(2));
}

#[test]
fn a_key_for_an_empty_workspace_brings_the_mouse_to_its_screen() {
    let mut wm = two_on_two_screens();
    let right = PointerTo::Output(OutputId(2));
    assert_eq!(act(&mut wm, Action::Workspace(2)), Some(right));
    assert_eq!(act(&mut wm, Action::Workspace(1)), onto(2));
}

#[test]
fn a_window_that_a_key_moves_takes_the_mouse_along() {
    let mut wm = two_on_two_screens();
    assert_eq!(act(&mut wm, Action::Move(Dir::Left)), onto(2));
    assert_eq!(wm.focused_window(), Some(w(2)));
    act(&mut wm, Action::Fullscreen);
    assert_eq!(act(&mut wm, Action::Move(Dir::Up)), None);
}

#[test]
fn the_mouse_a_click_an_app_and_a_bar_leave_the_mouse_where_it_is() {
    let mut wm = two_on_two_screens();
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    assert_eq!(round(&mut wm).pointer, None);
    wm.clicked(w(2));
    assert_eq!(round(&mut wm).pointer, None);
    wm.pointer_arrived(OutputId(2));
    assert_eq!(round(&mut wm).pointer, None);
    wm.activation_requested(w(1), true);
    assert_eq!(round(&mut wm).pointer, None);
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.workspace_requested(2);
    assert_eq!(round(&mut wm).pointer, None);
    act(&mut wm, Action::Workspace(1));
    wm.window_closed(w(1));
    assert_eq!(round(&mut wm).pointer, None);
}

#[test]
fn a_mouse_that_goes_elsewhere_after_the_key_is_not_brought_back() {
    let mut wm = two_on_two_screens();
    wm.act(Action::Focus(Dir::Left));
    wm.pointer_arrived(OutputId(2));
    assert_eq!(round(&mut wm).pointer, None);
    act(&mut wm, Action::Workspace(1));
    wm.act(Action::Focus(Dir::Left));
    wm.manage();
    wm.pointer_arrived(OutputId(2));
    assert_eq!(wm.render().pointer, None);
}

#[test]
fn alt_tab_brings_the_mouse_only_when_alt_is_let_go() {
    let mut wm = two_on_two_screens();
    open(&mut wm, 3);
    let next = tab(&wm, ALT);
    wm.key_pressed(next);
    assert_eq!(round(&mut wm).pointer, None);
    wm.key_pressed(next);
    assert_eq!(round(&mut wm).pointer, None);
    wm.modifiers_let_go();
    assert_eq!(round(&mut wm).pointer, onto(1));
    let back = tab(&wm, ALT | SHIFT);
    wm.key_pressed(back);
    wm.modifiers_let_go();
    assert_eq!(round(&mut wm).pointer, onto(2));
    assert_eq!(act(&mut wm, Action::SwitchWindow(Way::Next)), onto(1));
}

#[test]
fn the_mouse_stays_when_the_settings_say_so_and_while_it_drags() {
    let mut wm = two_on_two_screens();
    act(&mut wm, Action::Float);
    wm.drag_requested(w(2), Drag::Move, 0);
    assert!(wm.drag.is_some());
    assert_eq!(act(&mut wm, Action::Focus(Dir::Left)), None);
    wm.drag_released();
    assert_eq!(round(&mut wm).pointer, None);
    let mut settings = wm.settings().clone();
    settings.mouse_follows_focus = false;
    wm.settings_changed(settings);
    let before = wm.focused_window();
    for dir in [Dir::Left, Dir::Right] {
        assert_eq!(act(&mut wm, Action::Focus(dir)), None);
    }
    assert!(before.is_some());
}

#[test]
fn a_focus_that_an_app_takes_after_the_key_leaves_the_mouse_where_it_is() {
    let mut wm = two_on_two_screens();
    open(&mut wm, 3);
    let next = tab(&wm, ALT);
    wm.key_pressed(next);
    assert_eq!(round(&mut wm).pointer, None);
    wm.activation_requested(w(1), true);
    assert_eq!(round(&mut wm).pointer, None);
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.act(Action::Focus(Dir::Right));
    wm.activation_requested(w(1), true);
    assert_eq!(round(&mut wm).pointer, None);
}

#[test]
fn a_window_that_a_key_moves_between_the_rounds_takes_the_mouse_along_once() {
    let mut wm = two_on_two_screens();
    managed(&mut wm);
    wm.act(Action::Move(Dir::Left));
    let first = wm.render().pointer;
    let next = round(&mut wm).pointer;
    assert_eq!((first, next), (None, onto(2)));
    assert_eq!(round(&mut wm).pointer, None);
}

fn managed(wm: &mut Wm) {
    for (id, width, height) in wm.manage().sizes {
        wm.window_dimensions(id, width, height);
    }
}

#[test]
fn a_second_key_before_the_first_is_shown_brings_the_mouse_only_where_the_focus_ends() {
    let mut wm = two_on_two_screens();
    wm.act(Action::Focus(Dir::Left));
    managed(&mut wm);
    wm.act(Action::Focus(Dir::Right));
    assert_eq!(wm.render().pointer, None);
    assert_eq!(round(&mut wm).pointer, onto(2));
    assert_eq!(round(&mut wm).pointer, None);
}

#[test]
fn a_window_that_moves_before_it_is_shown_in_focus_is_led_to_once() {
    let mut wm = two_on_two_screens();
    wm.act(Action::Focus(Dir::Left));
    managed(&mut wm);
    wm.act(Action::Move(Dir::Right));
    let first = wm.render().pointer;
    let next = round(&mut wm).pointer;
    assert_eq!((first, next), (None, onto(1)));
    assert_eq!(round(&mut wm).pointer, None);
}

#[test]
fn a_swap_before_the_focus_is_shown_waits_with_the_mouse_until_the_new_sizes_are_told() {
    let mut wm = Wm::new(Settings::i3(vec!["true".to_string()]));
    screen(&mut wm, 1, SCREEN);
    assert_eq!(open(&mut wm, 1), None);
    assert_eq!(open(&mut wm, 2), None);
    act(&mut wm, Action::Layout(crate::Layout::Master));
    for _ in 0..8 {
        act(&mut wm, Action::Resize(Dir::Left));
    }
    act(&mut wm, Action::Focus(Dir::Left));
    let width = |wm: &Wm, id| wm.placement(w(id)).unwrap().width;
    let (narrow, wide) = (width(&wm, 1), width(&wm, 2));
    assert!(wide > narrow + 100, "{narrow} and {wide}");
    wm.act(Action::Focus(Dir::Right));
    managed(&mut wm);
    wm.act(Action::SwapMaster);
    assert_eq!(wm.render().pointer, None);
    managed(&mut wm);
    assert_eq!(wm.render().pointer, onto(2));
    assert!(width(&wm, 2) < wide - 100);
    assert_eq!(round(&mut wm).pointer, None);
}

#[test]
fn a_key_that_moves_nothing_before_the_focus_is_shown_still_brings_the_mouse_there() {
    let mut wm = two_on_two_screens();
    wm.act(Action::Focus(Dir::Left));
    managed(&mut wm);
    wm.act(Action::Move(Dir::Left));
    assert_eq!(wm.render().pointer, None);
    assert_eq!(round(&mut wm).pointer, onto(1));
}

#[test]
fn a_window_that_leaves_fullscreen_before_it_is_shown_waits_with_the_mouse_until_it_is_small() {
    for change in [Action::Fullscreen, Action::Maximize] {
        let mut wm = Wm::new(Settings::i3(vec!["true".to_string()]));
        screen(&mut wm, 1, SCREEN);
        open(&mut wm, 1);
        act(&mut wm, Action::Float);
        for _ in 0..8 {
            act(&mut wm, Action::Resize(Dir::Left));
        }
        let small = wm.placement(w(1)).unwrap();
        act(&mut wm, change.clone());
        assert!(wm.placement(w(1)).unwrap().width > small.width);
        act(&mut wm, Action::Workspace(2));
        wm.act(Action::Workspace(1));
        managed(&mut wm);
        wm.act(change);
        assert_eq!(wm.render().pointer, None);
        assert_eq!(round(&mut wm).pointer, onto(1));
        assert_eq!(wm.placement(w(1)), Some(small));
        assert_eq!(round(&mut wm).pointer, None);
    }
}
