use proptest::prelude::*;

use super::*;
use crate::keys::{
    BUTTON_LEFT, CTRL, FLOAT_STEP, KEY_0, KEY_ESCAPE, KEY_RETURN, KEY_SEMICOLON, KEY_SPACE,
    KEY_TAB, Key, LOGO, OVERVIEW_MODE, SHIFT,
};
use crate::keys::{Drag, Way};
use crate::rules::{Behind, Edge, Length, Looks, Match, Wanted};
use bach_config::wm::{BlurSetting, BorderSetting, HaloSetting, OpacitySetting};

const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);
const RIGHT_SCREEN: Rect = Rect::new(1920, 0, 1280, 1024);

pub(crate) fn w(n: u64) -> WindowId {
    WindowId(n)
}

pub(crate) fn o(n: u64) -> OutputId {
    OutputId(n)
}

pub(crate) fn wm() -> Wm {
    with_border(0)
}

fn with_border(width: u32) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = width;
    let mut wm = Wm::new(settings);
    add_output(&mut wm, 1, SCREEN);
    wm
}

pub(crate) fn add_output(wm: &mut Wm, id: u64, rect: Rect) {
    wm.output_added(o(id));
    wm.output_position(o(id), rect.x, rect.y);
    wm.output_dimensions(o(id), rect.width, rect.height);
}

pub(crate) fn open(wm: &mut Wm, id: u64) -> (Manage, Render) {
    wm.window_opened(w(id));
    round(wm)
}

pub(crate) fn round(wm: &mut Wm) -> (Manage, Render) {
    let manage = wm.manage();
    for (id, width, height) in &manage.sizes {
        wm.window_dimensions(*id, *width, *height);
    }
    let render = wm.render();
    assert_eq!(wm.broken(), None);
    (manage, render)
}

pub(crate) fn binding(wm: &Wm, keysym: u32, modifiers: u32) -> BindingId {
    wm.settings()
        .bindings
        .keys()
        .find(|(_, mode, key)| {
            *mode == wm.mode() && key.keysym == keysym && key.modifiers == modifiers
        })
        .map(|(id, _, _)| id)
        .unwrap_or(BindingId(usize::MAX))
}

pub(crate) fn press(wm: &mut Wm, keysym: u32, modifiers: u32) -> Vec<Order> {
    let id = binding(wm, keysym, modifiers);
    let orders = wm.key_pressed(id);
    round(wm);
    orders
}

fn letter(c: char) -> u32 {
    u32::from(c)
}

#[test]
fn the_first_window_fills_the_screen_inside_the_outer_gap() {
    let mut wm = wm();
    let (manage, render) = open(&mut wm, 1);
    assert_eq!(manage.sizes, vec![(w(1), 1900, 1060)]);
    assert_eq!(manage.focus, Some(Some(w(1))));
    assert_eq!(render.positions, vec![(w(1), 10, 10)]);
    assert_eq!(render.shown, vec![(w(1), true)]);
    assert_eq!(render.stack, Some(vec![w(1)]));
}

#[test]
fn tiles_and_a_maximized_window_keep_clear_of_the_bars_and_a_fullscreen_one_covers_them() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.output_free(o(1), Rect::new(0, 30, 1920, 1000));
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.sizes, vec![(w(1), 1900, 980)]);
    assert_eq!(render.positions, vec![(w(1), 10, 40)]);
    open(&mut wm, 2);
    assert_eq!(wm.placement(w(1)), Some(Rect::new(10, 40, 948, 980)));
    wm.maximize_requested(w(1), true);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(Rect::new(10, 40, 1900, 980)));
    wm.fullscreen_requested(w(1), true);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(SCREEN));
    wm.fullscreen_requested(w(1), false);
    wm.maximize_requested(w(1), false);
    wm.output_free(o(1), SCREEN);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(Rect::new(10, 10, 948, 1060)));
}

#[test]
fn a_bar_on_one_screen_leaves_the_other_as_it_is_and_the_free_area_moves_with_its_screen() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    let first = wm.placement(w(1));
    wm.output_free(o(2), Rect::new(50, 0, 1230, 1024));
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), first);
    assert_eq!(wm.placement(w(2)), Some(Rect::new(1980, 10, 1210, 1004)));
    wm.output_position(o(2), 1920, 300);
    round(&mut wm);
    assert_eq!(wm.placement(w(2)), Some(Rect::new(1980, 310, 1210, 1004)));
}

#[test]
fn a_float_comes_out_from_under_a_new_bar_and_goes_back_when_the_bar_goes() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(&mut wm);
    let before = wm.placement(w(1)).unwrap_or_default();
    wm.drag_moved(0, 5 - before.y);
    wm.drag_released();
    round(&mut wm);
    let there = wm.placement(w(1)).unwrap_or_default();
    assert_eq!(there.y, 5);
    wm.output_free(o(1), Rect::new(0, 30, 1920, 1050));
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(Rect { y: 30, ..there }));
    wm.output_free(o(1), SCREEN);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(there));
}

#[test]
fn a_new_float_is_centred_in_what_the_bars_leave() {
    let mut wm = wm();
    wm.output_free(o(1), Rect::new(0, 100, 1920, 980));
    wm.window_opened(w(1));
    wm.window_hint(w(1), (300, 200), (300, 200));
    wm.window_dimensions(w(1), 300, 200);
    round(&mut wm);
    assert!(wm.is_floating(w(1)));
    assert_eq!(wm.placement(w(1)), Some(Rect::new(810, 490, 300, 200)));
}

#[test]
fn a_free_area_that_is_not_on_the_screen_counts_as_the_whole_screen() {
    let mut wm = wm();
    open(&mut wm, 1);
    for free in [
        Rect::new(0, 0, 0, 0),
        Rect::new(5000, 0, 100, 100),
        Rect::new(0, 0, -5, 700),
        Rect::new(i32::MIN, i32::MIN, 5, 5),
        Rect::new(-100, -100, i32::MAX, i32::MAX),
    ] {
        wm.output_free(o(1), free);
        round(&mut wm);
        assert_eq!(
            wm.placement(w(1)),
            Some(Rect::new(10, 10, 1900, 1060)),
            "{free:?}"
        );
    }
}

#[test]
fn growing_a_tile_beside_a_side_bar_counts_the_width_that_is_left() {
    let master = || {
        let mut settings = Settings::i3(vec!["kitty".to_string()]);
        settings.look.border.width = 0;
        settings.layout = Layout::Master;
        Wm::new(settings)
    };
    let mut barred = master();
    add_output(&mut barred, 1, SCREEN);
    barred.output_free(o(1), Rect::new(640, 0, 1280, 1080));
    let mut small = master();
    add_output(&mut small, 1, Rect::new(640, 0, 1280, 1080));
    for wm in [&mut barred, &mut small] {
        open(wm, 1);
        open(wm, 2);
        wm.act(Action::Resize(Dir::Right));
        round(wm);
    }
    assert_eq!(barred.placement(w(1)), small.placement(w(1)));
    assert_eq!(barred.placement(w(2)), small.placement(w(2)));
}

#[test]
fn the_focused_screen_is_said_to_be_the_default_and_only_when_it_changes() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.default_output, Some(o(1)));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.default_output, None);
    wm.act(Action::Workspace(2));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.default_output, Some(o(2)));
    wm.output_removed(o(2));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.default_output, Some(o(1)));
}

#[test]
fn a_border_is_asked_once_and_tiles_shrink_to_leave_it_room() {
    let mut wm = with_border(2);
    let (manage, render) = open(&mut wm, 1);
    assert_eq!(manage.sizes, vec![(w(1), 1896, 1056)]);
    assert_eq!(render.positions, vec![(w(1), 12, 12)]);
    assert_eq!(render.borders, vec![(w(1), Border::I3)]);
    let (_, render) = round(&mut wm);
    assert!(render.borders.is_empty());
    let (manage, render) = open(&mut wm, 2);
    assert_eq!(manage.sizes, vec![(w(1), 944, 1056), (w(2), 943, 1056)]);
    assert_eq!(render.positions, vec![(w(2), 965, 12)]);
    assert_eq!(render.borders, vec![(w(2), Border::I3)]);
}

#[test]
fn corners_are_asked_once_for_tiles_and_floats_and_again_when_the_setting_changes() {
    let mut wm = with_border(0);
    let (_, render) = open(&mut wm, 1);
    assert_eq!(render.corners, vec![(w(1), 8)]);
    let (_, render) = open(&mut wm, 2);
    assert_eq!(render.corners, vec![(w(2), 8)]);
    let id = binding(&wm, 0x20, LOGO | SHIFT);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert!(render.corners.is_empty());
    let mut settings = wm.settings().clone();
    settings.look.corners = 0;
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    assert_eq!(render.corners, vec![(w(1), 0), (w(2), 0)]);
}

#[test]
fn other_colours_reach_every_window_in_the_next_round_and_move_none() {
    let mut wm = with_border(2);
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.wears(Dress {
        focused: Shade::plain(0xff11_1111),
        other: Shade::plain(0xff22_2222),
        glow: 0x9933_3333,
        stage: Stage::DARK,
    });
    let border = wm.settings().look.border;
    assert_eq!(border.other.from, 0xff22_2222);
    let (manage, render) = round(&mut wm);
    assert!(manage.sizes.is_empty() && render.positions.is_empty());
    assert_eq!(render.borders, vec![(w(1), border), (w(2), border)]);
}

#[test]
fn a_border_too_wide_for_a_dense_stack_narrows_so_frames_never_overlap() {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = BORDER_MOST;
    settings.layout = Layout::Master;
    let mut wm = Wm::new(settings);
    add_output(&mut wm, 1, Rect::new(0, 0, 800, 600));
    let mut widths = BTreeMap::new();
    for id in 1..=11 {
        let (_, render) = open(&mut wm, id);
        widths.extend(
            render
                .borders
                .iter()
                .map(|(id, border)| (*id, border.width)),
        );
    }
    let frames: Vec<Rect> = (1..=11)
        .map(|id| {
            let rect = wm.placement(w(id)).unwrap_or_default();
            let width = i32::try_from(widths[&w(id)]).unwrap_or_default();
            Rect::new(
                rect.x - width,
                rect.y - width,
                rect.width + 2 * width,
                rect.height + 2 * width,
            )
        })
        .collect();
    assert_eq!(widths[&w(1)], BORDER_MOST);
    assert!(widths[&w(2)] < BORDER_MOST);
    for (at, frame) in frames.iter().enumerate() {
        assert!(frame.width > 2 * i32::try_from(widths[&w(at as u64 + 1)]).unwrap_or(0));
        assert!(frame.x >= 0 && frame.y >= 0 && frame.x + frame.width <= 800);
        assert!(frame.y + frame.height <= 600, "{frame:?}");
        for other in &frames[at + 1..] {
            let apart = frame.x + frame.width <= other.x
                || other.x + other.width <= frame.x
                || frame.y + frame.height <= other.y
                || other.y + other.height <= frame.y;
            assert!(apart, "{frame:?} overlaps {other:?}");
        }
    }
}

#[test]
fn a_fullscreen_window_has_no_border_and_gets_it_back_after() {
    let mut wm = with_border(3);
    open(&mut wm, 1);
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (manage, render) = round(&mut wm);
    assert!(manage.sizes.contains(&(w(1), 1920, 1080)));
    let none = Border {
        width: 0,
        ..Border::I3
    };
    assert_eq!(render.borders, vec![(w(1), none)]);
    assert_eq!(render.corners, vec![(w(1), 0)]);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    let three = Border {
        width: 3,
        ..Border::I3
    };
    assert_eq!(render.borders, vec![(w(1), three)]);
    assert_eq!(render.corners, vec![(w(1), CORNERS)]);
}

#[test]
fn the_second_window_halves_the_first_and_takes_focus() {
    let mut wm = wm();
    open(&mut wm, 1);
    let (manage, render) = open(&mut wm, 2);
    assert_eq!(manage.sizes, vec![(w(1), 948, 1060), (w(2), 947, 1060)]);
    assert_eq!(manage.tiled, vec![(w(1), 8), (w(2), 4)]);
    assert_eq!(manage.focus, Some(Some(w(2))));
    assert_eq!(render.positions, vec![(w(2), 963, 10)]);
}

#[test]
fn nothing_is_asked_again_when_nothing_changed() {
    let mut wm = wm();
    open(&mut wm, 1);
    let (manage, render) = round(&mut wm);
    assert_eq!(
        manage,
        Manage {
            ..Manage::default()
        }
    );
    assert!(render.positions.is_empty());
    assert!(render.shown.is_empty());
    assert_eq!(render.stack, None);
}

#[test]
fn the_first_round_enables_the_default_keys_and_both_buttons() {
    let mut wm = wm();
    let (manage, _) = round(&mut wm);
    let defaults = wm.settings().bindings.of_mode(DEFAULT_MODE).count();
    assert_eq!(manage.keys.len(), defaults);
    assert!(manage.keys.iter().all(|(_, on)| *on));
    assert_eq!(manage.buttons, vec![(0, true), (1, true)]);
    let (manage, _) = round(&mut wm);
    assert!(manage.keys.is_empty() && manage.buttons.is_empty());
}

#[test]
fn mod_enter_spawns_the_terminal() {
    let mut wm = wm();
    round(&mut wm);
    let orders = press(&mut wm, KEY_RETURN, LOGO);
    assert_eq!(orders, vec![Order::Spawn(vec!["kitty".to_string()])]);
}

#[test]
fn mod_shift_x_ends_the_app_of_the_focused_window() {
    let mut wm = wm();
    assert_eq!(press(&mut wm, letter('x'), LOGO | SHIFT), vec![]);
    open(&mut wm, 1);
    open(&mut wm, 2);
    assert_eq!(
        press(&mut wm, letter('x'), LOGO | SHIFT),
        vec![Order::Kill(w(2))]
    );
    assert_eq!(
        press(&mut wm, letter('x'), LOGO | SHIFT),
        vec![Order::Kill(w(2))]
    );
}

#[test]
fn mod_shift_q_closes_the_focused_window() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    assert_eq!(
        press(&mut wm, letter('q'), LOGO | SHIFT),
        vec![Order::Close(w(2))]
    );
    wm.window_closed(w(2));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, Some(Some(w(1))));
    assert_eq!(manage.sizes, vec![(w(1), 1900, 1060)]);
}

#[test]
fn focus_moves_left_and_right_between_tiles() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn moving_a_tile_swaps_it_with_its_neighbour() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.tiled_windows(1), vec![w(2), w(1)]);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn workspaces_switch_hide_and_vanish_when_empty() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    assert_eq!(wm.focused_window(), None);
    let (_, render) = round(&mut wm);
    assert!(render.shown.is_empty());
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    press(&mut wm, KEY_0 + 3, LOGO);
    assert_eq!(wm.workspace_numbers(), vec![1, 2, 3]);
    wm.window_closed(w(2));
    round(&mut wm);
    assert_eq!(wm.workspace_numbers(), vec![1, 3]);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(wm.workspace_numbers(), vec![1]);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn hidden_windows_are_hidden_and_shown_again() {
    let mut wm = wm();
    open(&mut wm, 1);
    let id = binding(&wm, KEY_0 + 2, LOGO);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.shown, vec![(w(1), false)]);
    assert_eq!(render.stack, Some(vec![]));
    let id = binding(&wm, KEY_0 + 1, LOGO);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.shown, vec![(w(1), true)]);
}

#[test]
fn a_window_sent_to_another_workspace_leaves_focus_behind() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, KEY_0 + 5, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn mod_0_is_workspace_10() {
    let mut wm = wm();
    round(&mut wm);
    press(&mut wm, KEY_0, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(10));
}

#[test]
fn a_dialog_floats_centred_over_its_parent() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.window_opened(w(3));
    wm.window_parent(w(3), Some(w(1)));
    let manage = wm.manage();
    assert!(manage.sizes.iter().all(|(id, _, _)| *id != w(3)));
    wm.window_dimensions(w(3), 300, 200);
    let render = wm.render();
    assert!(wm.is_floating(w(3)));
    let parent = wm.placement(w(1)).unwrap_or_default();
    let (cx, cy) = parent.centre();
    assert!(render.positions.contains(&(w(3), cx - 150, cy - 100)));
    assert_eq!(render.stack, Some(vec![w(1), w(2), w(3)]));
    assert_eq!(wm.tiled_windows(1), vec![w(1), w(2)]);
}

#[test]
fn floating_and_back_keeps_the_window_where_it_was() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    let tile = wm.placement(w(2));
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert!(wm.is_floating(w(2)));
    assert_eq!(wm.placement(w(2)), tile);
    assert_eq!(wm.tiled_windows(1), vec![w(1)]);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert!(!wm.is_floating(w(2)));
    assert_eq!(wm.tiled_windows(1), vec![w(1), w(2)]);
}

#[test]
fn mod_space_switches_focus_between_floating_and_tiled() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, KEY_SPACE, LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    press(&mut wm, KEY_SPACE, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn fullscreen_covers_the_screen_and_lies_on_top() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, letter('j'), LOGO);
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.fullscreen, vec![(w(1), true)]);
    assert!(manage.sizes.contains(&(w(1), 1920, 1080)));
    assert_eq!(manage.tiled, vec![(w(1), 0)]);
    assert!(render.positions.contains(&(w(1), 0, 0)));
    assert_eq!(render.stack, Some(vec![w(2), w(1)]));
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.fullscreen, vec![(w(1), false)]);
}

#[test]
fn an_app_may_ask_for_fullscreen() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.fullscreen_requested(w(1), true);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.fullscreen, vec![(w(1), true)]);
    wm.fullscreen_requested(w(1), false);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.fullscreen, vec![(w(1), false)]);
}

#[test]
fn a_new_window_does_not_take_focus_from_a_fullscreen_one() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.fullscreen_requested(w(1), true);
    round(&mut wm);
    open(&mut wm, 2);
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.pointer_entered(Some(w(2)));
    wm.pointer_moved();
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.clicked(w(2));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_window_that_comes_under_a_still_pointer_takes_no_focus_until_the_pointer_moves() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.pointer_entered(Some(w(1)));
    assert_eq!(wm.manage().focus, None);
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.pointer_moved();
    assert_eq!(wm.manage().focus, Some(Some(w(1))));
    wm.pointer_entered(None);
    wm.pointer_moved();
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn focus_follows_the_mouse() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, Some(Some(w(1))));
}

#[test]
fn an_empty_screen_the_mouse_goes_to_has_the_focus_and_the_next_window() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    assert!(!wm.default_waits());
    wm.pointer_arrived(o(2));
    assert!(wm.default_waits());
    let (manage, _) = round(&mut wm);
    assert!(!wm.default_waits());
    assert_eq!(manage.focus, Some(None));
    assert_eq!(manage.default_output, Some(o(2)));
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), wm.shown_workspace(o(2)));
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.pointer_arrived(o(1));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, Some(Some(w(1))));
    assert_eq!(manage.default_output, Some(o(1)));
}

#[test]
fn a_bare_part_of_the_screen_with_the_focus_changes_nothing() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.pointer_arrived(o(1));
    let (manage, _) = round(&mut wm);
    assert_eq!((manage.focus, manage.default_output), (None, None));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn the_mouse_on_a_bare_screen_takes_no_focus_during_a_drag_on_a_held_screen_or_when_told_not_to() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    wm.output_held(o(2), true);
    round(&mut wm);
    wm.pointer_arrived(o(2));
    wm.pointer_arrived(o(3));
    assert_eq!(wm.focused_output(), Some(o(1)));
    wm.output_held(o(2), false);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    wm.drag_requested(w(1), Drag::Move, 0);
    wm.pointer_arrived(o(2));
    assert_eq!(wm.focused_output(), Some(o(1)));
    wm.drag_released();
    round(&mut wm);
    wm.settings.focus_follows_mouse = false;
    wm.pointer_arrived(o(2));
    assert_eq!(wm.focused_output(), Some(o(1)));
    wm.settings.focus_follows_mouse = true;
    wm.pointer_arrived(o(2));
    assert_eq!(wm.focused_output(), Some(o(2)));
}

#[test]
fn without_focus_following_the_mouse_launchers_still_open_where_the_mouse_is() {
    let mut wm = wm();
    wm.settings.focus_follows_mouse = false;
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    wm.pointer_arrived(o(2));
    assert!(wm.default_waits());
    let (manage, _) = round(&mut wm);
    assert_eq!((manage.focus, manage.default_output), (None, Some(o(2))));
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    assert_eq!(round(&mut wm).0.default_output, Some(o(1)));
    wm.pointer_arrived(o(2));
    assert_eq!(round(&mut wm).0.default_output, Some(o(2)));
    wm.output_held(o(2), true);
    assert_eq!(round(&mut wm).0.default_output, Some(o(1)));
}

#[test]
fn without_focus_following_the_mouse_a_key_takes_launchers_to_the_focus() {
    let mut wm = wm();
    wm.settings.focus_follows_mouse = false;
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    wm.act(Action::Workspace(2));
    open(&mut wm, 2);
    wm.pointer_arrived(o(1));
    assert_eq!(round(&mut wm).0.default_output, Some(o(1)));
    wm.act(Action::Workspace(1));
    wm.act(Action::Workspace(2));
    assert_eq!(wm.focused_output(), Some(o(2)));
    assert_eq!(round(&mut wm).0.default_output, Some(o(2)));
}

#[test]
fn without_focus_following_the_mouse_a_new_window_opens_where_the_mouse_is() {
    let mut wm = wm();
    wm.settings.focus_follows_mouse = false;
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    wm.pointer_arrived(o(2));
    round(&mut wm);
    wm.window_opened(w(2));
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), wm.shown_workspace(o(1)));
    assert_eq!(wm.focused_output(), Some(o(1)));
    open(&mut wm, 3);
    assert_eq!(wm.window_workspace(w(3)), wm.shown_workspace(o(2)));
    assert_eq!(wm.focused_window(), Some(w(3)));
    wm.clicked(w(1));
    wm.fullscreen_requested(w(3), true);
    wm.pointer_arrived(o(2));
    wm.clicked(w(1));
    round(&mut wm);
    let focused = wm.focused_window();
    assert_eq!(wm.focused_output(), Some(o(1)));
    open(&mut wm, 4);
    assert_eq!(wm.window_workspace(w(4)), wm.shown_workspace(o(2)));
    assert_eq!(wm.focused_window(), focused);
}

#[test]
fn a_window_that_opens_quietly_where_the_mouse_is_leaves_the_focus() {
    let mut wm = wm();
    wm.settings.focus_follows_mouse = false;
    let wanted = Wanted {
        focus: Some(false),
        ..Wanted::default()
    };
    wm.settings.rules = vec![Rule {
        wanted,
        ..Rule::default()
    }];
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    wm.pointer_arrived(o(2));
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), wm.shown_workspace(o(2)));
    assert_eq!(wm.focused_output(), Some(o(1)));
}

#[test]
fn without_focus_following_the_mouse_launchers_go_where_a_key_or_a_drag_takes_the_mouse() {
    let mut wm = wm();
    wm.settings.focus_follows_mouse = false;
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.pointer_arrived(o(2));
    assert_eq!(round(&mut wm).0.default_output, Some(o(2)));
    wm.act(Action::Move(Dir::Left));
    let (manage, render) = round(&mut wm);
    assert_eq!(render.pointer, Some(PointerTo::Window(w(2))));
    assert_eq!(manage.default_output, Some(o(1)));
    wm.pointer_entered(Some(w(2)));
    wm.pointer_moved();
    wm.drag_wanted(Drag::Move);
    round(&mut wm);
    wm.drag_at(RIGHT_SCREEN.x + 100, 300);
    wm.drag_moved(RIGHT_SCREEN.x, 0);
    wm.drag_released();
    assert_eq!(wm.focused_output(), Some(o(2)));
    assert_eq!(round(&mut wm).0.default_output, Some(o(2)));
}

#[test]
fn without_focus_following_the_mouse_a_click_focuses() {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.focus_follows_mouse = false;
    let mut wm = Wm::new(settings);
    add_output(&mut wm, 1, SCREEN);
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.clicked(w(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn resize_mode_changes_the_split_and_leaves_with_escape() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    let orders = press(&mut wm, letter('r'), LOGO);
    assert_eq!(orders, vec![Order::Mode("resize".to_string())]);
    let before = wm
        .placement(w(2))
        .map(|rect| rect.width)
        .unwrap_or_default();
    let id = binding(&wm, KEY_SEMICOLON, 0);
    wm.key_pressed(id);
    wm.key_repeated(id);
    round(&mut wm);
    let after = wm
        .placement(w(2))
        .map(|rect| rect.width)
        .unwrap_or_default();
    assert!(after >= before + 70, "{before} {after}");
    let orders = press(&mut wm, keys::KEY_ESCAPE, 0);
    assert_eq!(orders, vec![Order::Mode("default".to_string())]);
}

#[test]
fn a_mode_change_swaps_the_enabled_keys() {
    let mut wm = wm();
    round(&mut wm);
    let id = binding(&wm, letter('r'), LOGO);
    wm.key_pressed(id);
    let (manage, _) = round(&mut wm);
    let resize: BTreeSet<BindingId> = wm.settings().bindings.of_mode("resize").collect();
    let on: BTreeSet<BindingId> = manage
        .keys
        .iter()
        .filter(|(_, on)| *on)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(on, resize);
    assert!(manage.keys.iter().any(|(_, on)| !*on));
    assert_eq!(wm.key_pressed(id), Vec::new());
}

#[test]
fn a_drag_floats_moves_and_ends() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    let left = wm
        .settings()
        .bindings
        .buttons()
        .iter()
        .position(|button| button.button == BUTTON_LEFT)
        .unwrap_or(usize::MAX);
    wm.button_pressed(left);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.drag, [true]);
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_moved(100, 50);
    let (_, render) = round(&mut wm);
    assert!(wm.is_floating(w(1)));
    assert!(
        render
            .positions
            .contains(&(w(1), start.x + 100, start.y + 50))
    );
    wm.drag_released();
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.drag, [false]);
}

#[test]
fn a_resize_drag_never_goes_below_the_smallest_float() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(1);
    round(&mut wm);
    wm.drag_moved(-10_000, -10_000);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.sizes, vec![(w(1), SMALLEST_FLOAT, SMALLEST_FLOAT)]);
}

#[test]
fn a_new_screen_gets_the_next_workspace_and_focus_crosses_to_it() {
    let mut wm = wm();
    open(&mut wm, 1);
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(2));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_output(), Some(o(2)));
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    assert_eq!(wm.placement(w(2)), Some(RIGHT_SCREEN.inset(10)));
}

fn three_screens_with_a_window_on_the_outer_ones(middle: Rect) -> Wm {
    let mut wm = wm();
    add_output(&mut wm, 2, middle);
    add_output(&mut wm, 3, SCREEN.moved(middle.right(), 0));
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm
}

#[test]
fn focus_stops_on_an_empty_screen_on_its_way_to_the_next_window() {
    let mut wm = three_screens_with_a_window_on_the_outer_ones(RIGHT_SCREEN);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(
        (wm.focused_window(), wm.focused_output()),
        (None, Some(o(2)))
    );
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(
        (wm.focused_window(), wm.focused_output()),
        (None, Some(o(2)))
    );
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn focus_stops_on_a_tall_empty_screen_from_a_window_near_the_top() {
    let mut wm = three_screens_with_a_window_on_the_outer_ones(Rect::new(1920, 0, 1440, 2560));
    open(&mut wm, 4);
    open(&mut wm, 5);
    press(&mut wm, letter('l'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(4)));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(
        (wm.focused_window(), wm.focused_output()),
        (None, Some(o(2)))
    );
}

#[test]
fn focus_stops_on_a_screen_whose_only_window_floats() {
    let mut wm = three_screens_with_a_window_on_the_outer_ones(RIGHT_SCREEN);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn focus_passes_an_empty_screen_that_is_held_or_not_in_the_way() {
    let mut wm = three_screens_with_a_window_on_the_outer_ones(RIGHT_SCREEN);
    wm.output_held(o(2), true);
    round(&mut wm);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));

    let below = RIGHT_SCREEN.moved(0, 1080);
    let mut wm = three_screens_with_a_window_on_the_outer_ones(below);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn focus_goes_to_a_window_far_out_on_a_wide_neighbour_beside_an_empty_one() {
    let mut wm = wm();
    wm.output_dimensions(o(1), 1920, 2160);
    add_output(&mut wm, 2, Rect::new(1920, 0, 3840, 1080));
    add_output(&mut wm, 3, Rect::new(1920, 1080, 1920, 1080));
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 2, LOGO);
    wm.window_opened(w(2));
    wm.window_hint(w(2), (500, 400), (500, 400));
    wm.manage();
    wm.window_dimensions(w(2), 500, 400);
    wm.render();
    wm.drag_requested(w(2), Drag::Move, 0);
    round(&mut wm);
    wm.drag_moved(600, 0);
    round(&mut wm);
    wm.drag_released();
    round(&mut wm);
    assert!(wm.is_floating(w(1)) && wm.is_floating(w(2)));
    assert_eq!(wm.placement(w(2)).map(|rect| rect.x), Some(4190));
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn going_to_a_workspace_on_another_screen_focuses_that_screen() {
    let mut wm = wm();
    open(&mut wm, 1);
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.focused_output(), Some(o(2)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn moving_a_tile_past_the_screen_edge_sends_it_to_the_next_screen() {
    let mut wm = wm();
    open(&mut wm, 1);
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.focused_output(), Some(o(2)));
}

fn two_screens_with_a_window_on_each() -> Wm {
    let mut wm = wm();
    add_output(&mut wm, 2, SCREEN.moved(1920, 0));
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    wm
}

fn stands(wm: &Wm, id: u64) -> Rect {
    wm.placement(w(id)).unwrap()
}

#[test]
fn a_tile_moved_to_the_next_screen_stands_on_the_side_it_came_from_and_fills_its_own_again() {
    let mut wm = two_screens_with_a_window_on_each();
    press(&mut wm, letter('j'), LOGO);
    let alone = stands(&wm, 1);
    let there = stands(&wm, 2);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    assert_eq!(wm.tiled_windows(2), vec![w(1), w(2)]);
    assert_eq!(stands(&wm, 1).x, there.x);
    assert_eq!(stands(&wm, 2).right(), there.right());
    assert!(stands(&wm, 1).right() < stands(&wm, 2).x);
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    assert_eq!(stands(&wm, 1), alone);
    assert_eq!(stands(&wm, 2), there);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_tile_moved_to_the_screen_on_the_left_stands_on_its_right_side() {
    let mut wm = two_screens_with_a_window_on_each();
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.tiled_windows(1), vec![w(1), w(2)]);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    assert_eq!(stands(&wm, 1), SCREEN.inset(10));
    assert_eq!(stands(&wm, 2), SCREEN.moved(1920, 0).inset(10));
}

#[test]
fn a_tile_moved_to_the_next_screen_goes_beside_the_window_at_its_edge_whatever_was_used_last() {
    let mut wm = two_screens_with_a_window_on_each();
    open(&mut wm, 3);
    press(&mut wm, letter('j'), LOGO);
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    let right = stands(&wm, 3);
    assert_eq!(right.right(), 3830);
    assert_eq!(right.height, 1060);
    assert_eq!(stands(&wm, 1).x, 1930);
    assert_eq!(stands(&wm, 2).x, 1930);
}

#[test]
fn a_tile_moved_onto_a_maximized_one_shares_its_tile() {
    let mut wm = two_screens_with_a_window_on_each();
    open(&mut wm, 3);
    let beside = stands(&wm, 2);
    let slot = stands(&wm, 3);
    press(&mut wm, letter('m'), LOGO);
    assert_eq!(stands(&wm, 3), SCREEN.moved(1920, 0).inset(10));
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    assert_eq!(stands(&wm, 2), beside);
    let (moved, under) = (stands(&wm, 1), stands(&wm, 3));
    assert_eq!((moved.y, moved.height), (slot.y, slot.height));
    assert_eq!((under.y, under.height), (slot.y, slot.height));
    assert_eq!((moved.x, under.right()), (slot.x, slot.right()));
    assert!(moved.right() < under.x);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_tile_goes_back_over_the_edge_although_one_in_another_row_lies_further_that_way() {
    let mut wm = wm();
    wm.output_dimensions(o(1), 1280, 720);
    add_output(&mut wm, 2, Rect::new(1280, 0, 1080, 1920));
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    for id in 2..=4 {
        open(&mut wm, id);
    }
    press(&mut wm, letter('r'), LOGO);
    for _ in 0..3 {
        press(&mut wm, KEY_SEMICOLON, 0);
    }
    press(&mut wm, KEY_ESCAPE, 0);
    press(&mut wm, KEY_0 + 1, LOGO);
    let before: Vec<Rect> = (1..=4).map(|id| stands(&wm, id)).collect();
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    let moved = stands(&wm, 1);
    assert_eq!((moved.x, moved.y), (before[1].x, before[1].y));
    assert!(stands(&wm, 3).centre().0 < moved.centre().0);
    assert!(stands(&wm, 3).y >= moved.bottom());
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    let after: Vec<Rect> = (1..=4).map(|id| stands(&wm, id)).collect();
    assert_eq!(after, before);
}

fn two_screens_on_the_left_and_a_high_one_on_the_right() -> Wm {
    let mut wm = wm();
    add_output(&mut wm, 2, SCREEN.moved(0, 1080));
    add_output(&mut wm, 3, Rect::new(1920, 0, 3200, 1800));
    round(&mut wm);
    for id in 1..=3 {
        press(&mut wm, KEY_0 + id, LOGO);
        open(&mut wm, u64::from(id));
    }
    press(&mut wm, KEY_0 + 2, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    wm
}

#[test]
fn a_tile_goes_back_to_the_screen_it_came_from_although_another_one_lies_nearer() {
    let mut wm = two_screens_on_the_left_and_a_high_one_on_the_right();
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    assert_eq!(stands(&wm, 2), SCREEN.moved(0, 1080).inset(10));
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(wm.focused_output(), Some(o(2)));
}

#[test]
fn a_tile_goes_back_to_the_screen_it_came_from_after_a_resize_in_both_layouts() {
    for layout in ['e', 's'] {
        let mut wm = two_screens_on_the_left_and_a_high_one_on_the_right();
        press(&mut wm, letter('j'), LOGO | SHIFT);
        press(&mut wm, KEY_0 + 3, LOGO);
        press(&mut wm, letter(layout), LOGO);
        press(&mut wm, KEY_0 + 2, LOGO);
        press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
        press(&mut wm, letter('r'), LOGO);
        press(&mut wm, KEY_SEMICOLON, 0);
        press(&mut wm, KEY_ESCAPE, 0);
        press(&mut wm, letter('j'), LOGO | SHIFT);
        assert_eq!(wm.window_workspace(w(2)), Some(2));
    }
}

#[test]
fn a_tile_goes_back_to_the_screen_it_came_from_after_another_window_moved() {
    let mut wm = two_screens_on_the_left_and_a_high_one_on_the_right();
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, letter('k'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    press(&mut wm, letter('l'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    press(&mut wm, KEY_0 + 3, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
}

#[test]
fn a_pinned_window_keeps_the_screen_it_came_from_through_an_alt_tab_that_comes_back() {
    let mut wm = two_screens_on_the_left_and_a_high_one_on_the_right();
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
    press(&mut wm, KEY_0 + 4, LOGO | SHIFT);
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, letter('s'), LOGO | SHIFT);
    assert!(wm.is_pinned(w(2)));
    press(&mut wm, KEY_TAB, keys::ALT);
    assert_eq!(wm.focused_window(), Some(w(3)));
    press(&mut wm, KEY_TAB, keys::ALT | SHIFT);
    wm.modifiers_let_go();
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
}

#[test]
fn a_tile_sent_away_by_number_forgets_the_screen_it_came_from() {
    let mut wm = two_screens_on_the_left_and_a_high_one_on_the_right();
    press(&mut wm, KEY_0 + 1, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, KEY_0 + 3, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 3, LOGO);
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
}

#[test]
fn a_tile_does_not_go_back_to_a_screen_whose_monitor_went_away() {
    let mut wm = two_screens_on_the_left_and_a_high_one_on_the_right();
    wm.output_held(o(2), true);
    round(&mut wm);
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
}

#[test]
fn a_tile_changes_places_with_one_in_another_column_when_no_screen_lies_that_way() {
    let mut wm = wm();
    add_output(&mut wm, 2, Rect::new(1920, 0, 1280, 720));
    round(&mut wm);
    for id in 1..=3 {
        open(&mut wm, id);
    }
    let (high, upper) = (stands(&wm, 1), stands(&wm, 2));
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    press(&mut wm, letter('l'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    assert_eq!(stands(&wm, 1), upper);
    assert_eq!(stands(&wm, 2), high);
}

#[test]
fn in_the_master_layout_a_tile_enters_on_the_side_it_came_from_too() {
    let mut wm = two_screens_with_a_window_on_each();
    press(&mut wm, letter('s'), LOGO);
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    assert_eq!(wm.tiled_windows(2), vec![w(1), w(2), w(3)]);
    let mut wm = two_screens_with_a_window_on_each();
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, letter('s'), LOGO);
    press(&mut wm, KEY_0 + 2, LOGO);
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.tiled_windows(1), vec![w(1), w(2)]);
}

#[test]
fn a_tile_moved_to_the_screen_below_stands_at_its_top_when_the_tile_there_is_high() {
    let mut wm = wm();
    let below = Rect::new(400, 1080, 1080, 1920);
    add_output(&mut wm, 2, below);
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, letter('k'), LOGO | SHIFT);
    assert_eq!(wm.tiled_windows(2), vec![w(1), w(2)]);
    assert_eq!(stands(&wm, 1).y, 1090);
    press(&mut wm, letter('l'), LOGO | SHIFT);
    assert_eq!(stands(&wm, 1), SCREEN.inset(10));
    assert_eq!(stands(&wm, 2), below.inset(10));
}

#[test]
fn a_screen_that_goes_hands_its_workspaces_to_another() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 1);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

const LEFT_SCREEN: Rect = Rect::new(-1600, 0, 1600, 900);

fn dock(wm: &mut Wm, id: u64) {
    add_output(wm, id, RIGHT_SCREEN);
    wm.output_identity(o(id), "Dell".to_string());
}

fn on_a_dock() -> Wm {
    let mut wm = wm();
    wm.output_identity(o(1), "panel".to_string());
    dock(&mut wm, 2);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    press(&mut wm, letter('l'), LOGO);
    for (number, id) in [(5, 5), (6, 6)] {
        press(&mut wm, KEY_0 + number, LOGO);
        open(&mut wm, id);
    }
    wm
}

#[test]
fn the_mouse_on_a_monitor_whose_workspace_goes_home_in_that_moment_keeps_the_focus_there() {
    let mut wm = on_a_dock();
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(6));
    add_output(&mut wm, 4, LEFT_SCREEN);
    wm.output_identity(o(4), "beamer".to_string());
    round(&mut wm);
    wm.pointer_arrived(o(4));
    round(&mut wm);
    assert_eq!(wm.focused_output(), Some(o(4)));
    dock(&mut wm, 3);
    wm.pointer_arrived(o(1));
    assert!(wm.default_waits());
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.default_output, Some(o(1)));
    assert_eq!(wm.focused_output(), Some(o(1)));
    assert_eq!(wm.shown_workspace(o(3)), Some(6));
    assert_eq!(wm.window_workspace(w(6)), Some(6));
    open(&mut wm, 7);
    assert_eq!(wm.window_workspace(w(7)), wm.shown_workspace(o(1)));
}

#[test]
fn the_mouse_on_a_monitor_that_gets_the_last_free_workspace_in_that_moment_gives_it_the_focus() {
    let ties: Vec<(u32, &str)> = (2..=MAX_WORKSPACE)
        .map(|number| (number, "panel"))
        .collect();
    let mut wm = tying(&ties, false);
    wm.output_identity(o(1), "panel".to_string());
    press(&mut wm, KEY_0 + 1, LOGO);
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), None);
    wm.pointer_arrived(o(2));
    assert_eq!(wm.focused_output(), Some(o(1)));
    wm.window_closed(w(1));
    wm.pointer_arrived(o(2));
    assert!(wm.default_waits());
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.default_output, Some(o(2)));
    assert_eq!(wm.shown_workspace(o(2)), Some(1));
}

fn tying(ties: &[(u32, &str)], back_and_forth: bool) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings.ties = ties
        .iter()
        .map(|(number, name)| (*number, (*name).to_string()))
        .collect();
    settings.back_and_forth = back_and_forth;
    let mut wm = Wm::new(settings);
    add_output(&mut wm, 1, SCREEN);
    wm
}

fn desk(wm: &mut Wm, id: u64) {
    dock(wm, id);
    wm.output_given_name(o(id), "big".to_string());
}

fn monitor(wm: &mut Wm, id: u64, given: &str) {
    let x = i32::try_from(id).unwrap_or(0) * 2000;
    add_output(wm, id, Rect::new(x, 0, 1600, 900));
    wm.output_identity(o(id), format!("screen {id}"));
    wm.output_given_name(o(id), given.to_string());
}

fn screens(wm: &Wm) -> BTreeMap<u32, Option<OutputId>> {
    wm.workspaces
        .iter()
        .map(|(number, workspace)| (*number, workspace.output))
        .collect()
}

#[test]
fn workspaces_go_home_when_their_screen_returns() {
    let mut wm = on_a_dock();
    let docked = BTreeMap::from([
        (1, Some(o(1))),
        (2, Some(o(2))),
        (5, Some(o(2))),
        (6, Some(o(2))),
    ]);
    assert_eq!(screens(&wm), docked);
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.output_removed(o(2));
    round(&mut wm);
    assert!(screens(&wm).values().all(|output| *output == Some(o(1))));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    dock(&mut wm, 9);
    round(&mut wm);
    let back: BTreeMap<u32, Option<OutputId>> = docked
        .iter()
        .map(|(number, output)| {
            let output = output.map(|output| if output == o(2) { o(9) } else { output });
            (*number, output)
        })
        .collect();
    assert_eq!(screens(&wm), back);
    assert_eq!(wm.shown_workspace(o(9)), Some(6));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn the_workspace_with_the_focus_stays_in_view_when_its_screen_goes_and_returns() {
    let mut wm = on_a_dock();
    press(&mut wm, KEY_0 + 5, LOGO);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
    assert_eq!(wm.focused_window(), Some(w(5)));
    dock(&mut wm, 3);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(3)), Some(5));
    assert_eq!(wm.focused_output(), Some(o(3)));
    assert_eq!(wm.focused_window(), Some(w(5)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

fn with_a_projector() -> Wm {
    let mut wm = on_a_dock();
    add_output(&mut wm, 3, LEFT_SCREEN);
    wm.output_identity(o(3), "projector".to_string());
    round(&mut wm);
    wm
}

#[test]
fn the_workspaces_of_a_monitor_that_left_wait_on_the_main_screen() {
    let mut wm = with_a_projector();
    let docked = screens(&wm);
    wm.main_output(Some(o(3)));
    round(&mut wm);
    assert_eq!(screens(&wm), docked);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(
        [2, 5, 6].map(|number| screens(&wm)[&number]),
        [Some(o(3)); 3]
    );
    assert_eq!(screens(&wm)[&1], Some(o(1)));
    assert_eq!(wm.shown_workspace(o(3)), Some(6));
    assert_eq!(wm.focused_window(), Some(w(6)));
    dock(&mut wm, 4);
    round(&mut wm);
    assert_eq!(
        [2, 5, 6].map(|number| screens(&wm)[&number]),
        [Some(o(4)); 3]
    );
    assert_eq!(wm.focused_window(), Some(w(6)));
}

#[test]
fn the_workspaces_of_the_main_screen_go_to_the_next_one_and_come_home() {
    let mut wm = with_a_projector();
    wm.main_output(Some(o(2)));
    round(&mut wm);
    wm.output_removed(o(2));
    wm.main_output(Some(o(3)));
    round(&mut wm);
    assert_eq!(
        [2, 5, 6].map(|number| screens(&wm)[&number]),
        [Some(o(3)); 3]
    );
    dock(&mut wm, 4);
    wm.main_output(Some(o(4)));
    round(&mut wm);
    assert_eq!(
        [2, 5, 6].map(|number| screens(&wm)[&number]),
        [Some(o(4)); 3]
    );
    assert_eq!(wm.focused_window(), Some(w(6)));
}

#[test]
fn a_main_screen_that_is_held_gone_or_unknown_takes_no_workspace() {
    for (main, held) in [(o(3), true), (o(9), false)] {
        let mut wm = with_a_projector();
        wm.main_output(Some(main));
        wm.output_held(o(3), held);
        round(&mut wm);
        wm.output_removed(o(2));
        round(&mut wm);
        assert_eq!(screens(&wm)[&6], Some(o(1)));
    }
}

#[test]
fn a_workspace_stays_where_it_went_when_another_screen_becomes_the_main_one() {
    let mut wm = with_a_projector();
    wm.output_removed(o(2));
    round(&mut wm);
    let waiting = screens(&wm);
    wm.main_output(Some(o(3)));
    round(&mut wm);
    assert_eq!(screens(&wm), waiting);
    assert_eq!(wm.focused_output(), Some(o(1)));
}

#[test]
fn a_tie_and_a_move_by_hand_win_over_the_main_screen() {
    let mut wm = tying(&[(5, "big")], false);
    wm.output_identity(o(1), "panel".to_string());
    add_output(&mut wm, 3, LEFT_SCREEN);
    wm.output_identity(o(3), "projector".to_string());
    wm.main_output(Some(o(3)));
    round(&mut wm);
    desk(&mut wm, 2);
    round(&mut wm);
    press(&mut wm, KEY_0 + 5, LOGO);
    open(&mut wm, 5);
    assert_eq!(screens(&wm)[&5], Some(o(2)));
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(3)));
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(screens(&wm)[&5], Some(o(1)));
    wm.main_output(Some(o(1)));
    round(&mut wm);
    wm.main_output(Some(o(3)));
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(1)));
}

fn a_login(ties: &[(u32, &str)], homes: &str) -> Wm {
    let mut wm = tying(ties, false);
    wm.homes_read(homes);
    wm.output_identity(o(1), "panel".to_string());
    dock(&mut wm, 2);
    wm.main_output(Some(o(2)));
    round(&mut wm);
    wm
}

#[test]
fn a_login_begins_on_the_main_screen() {
    let homes = "bach-wm homes 1\nhome 1 panel\nhome 4 Dell\n";
    let everything: Vec<(u32, &str)> = (1..=MAX_WORKSPACE).map(|it| (it, "panel")).collect();
    let cases = [
        (a_login(&[], ""), Some(1), 2, o(2)),
        (a_login(&[(2, "Dell")], ""), Some(2), 1, o(2)),
        (a_login(&[], homes), Some(4), 1, o(2)),
        (a_login(&everything, ""), None, 1, o(1)),
    ];
    for (wm, main, other, focus) in cases {
        assert_eq!(wm.shown_workspace(o(2)), main);
        assert_eq!(wm.shown_workspace(o(1)), Some(other));
        assert_eq!(wm.focused_output(), Some(focus));
    }
}

#[test]
fn another_screen_takes_no_workspace_from_one_that_is_away() {
    let mut wm = on_a_dock();
    wm.output_removed(o(2));
    round(&mut wm);
    add_output(&mut wm, 4, RIGHT_SCREEN);
    wm.output_identity(o(4), "projector".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(4)), Some(3));
    assert_eq!(screens(&wm)[&6], Some(o(1)));
    wm.output_removed(o(1));
    round(&mut wm);
    assert_eq!(screens(&wm)[&6], Some(o(4)));
    dock(&mut wm, 5);
    round(&mut wm);
    assert_eq!(screens(&wm)[&6], Some(o(5)));
    assert_eq!(screens(&wm)[&1], Some(o(4)));
}

#[test]
fn a_workspace_moved_by_hand_stays_where_it_was_put() {
    let mut wm = on_a_dock();
    wm.output_removed(o(2));
    add_output(&mut wm, 4, LEFT_SCREEN);
    wm.output_identity(o(4), "projector".to_string());
    round(&mut wm);
    press(&mut wm, KEY_0 + 5, LOGO);
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(4)), Some(5));
    assert_eq!(wm.focused_window(), Some(w(5)));
    assert_eq!(wm.shown_workspace(o(1)), Some(6));
    dock(&mut wm, 2);
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(4)));
    assert_eq!(screens(&wm)[&2], Some(o(2)));
    assert_eq!(screens(&wm)[&6], Some(o(2)));
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(4)), Some(5));
}

#[test]
fn with_one_screen_a_workspace_moves_nowhere() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert_eq!(wm.workspace_numbers(), vec![1]);
}

#[test]
fn a_held_screen_keeps_its_workspaces_and_takes_none() {
    let mut wm = on_a_dock();
    let docked = screens(&wm);
    wm.output_held(o(2), true);
    round(&mut wm);
    assert_eq!(screens(&wm), docked);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    wm.output_held(o(2), false);
    round(&mut wm);
    assert_eq!(screens(&wm), docked);
    assert_eq!(wm.shown_workspace(o(2)), Some(6));
}

#[test]
fn every_screen_gone_and_back_in_another_order_puts_every_workspace_home() {
    let mut wm = on_a_dock();
    wm.output_removed(o(1));
    wm.output_removed(o(2));
    round(&mut wm);
    assert!(screens(&wm).values().all(Option::is_none));
    dock(&mut wm, 7);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(7)), Some(6));
    assert_eq!(wm.focused_window(), Some(w(6)));
    add_output(&mut wm, 8, SCREEN);
    wm.output_identity(o(8), "panel".to_string());
    round(&mut wm);
    let home = |number: u32| screens(&wm).get(&number).copied().flatten();
    assert_eq!(home(1), Some(o(8)));
    assert_eq!([home(2), home(5), home(6)], [Some(o(7)); 3]);
    assert_eq!(wm.shown_workspace(o(8)), Some(1));
}

#[test]
fn a_monitor_whose_name_comes_late_gets_its_workspaces_then() {
    let mut wm = on_a_dock();
    wm.output_removed(o(2));
    round(&mut wm);
    add_output(&mut wm, 3, RIGHT_SCREEN);
    wm.output_identity(o(3), "DP-1".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(3)), Some(3));
    wm.output_identity(o(3), "Dell".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(3)), Some(6));
    assert_eq!(wm.workspace_numbers(), vec![1, 2, 5, 6]);
}

#[test]
fn a_pinned_window_returns_with_its_screen_and_one_of_the_other_screen_stays() {
    let mut wm = on_a_dock();
    press(&mut wm, letter('s'), LOGO | SHIFT);
    press(&mut wm, KEY_0 + 1, LOGO);
    open(&mut wm, 8);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.window_workspace(w(6)), Some(5));
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(6)), Some(5));
    assert_eq!(wm.window_workspace(w(8)), Some(5));
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(wm.window_workspace(w(6)), Some(1));
    dock(&mut wm, 3);
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(8)), Some(1));
    assert_eq!(
        wm.window_workspace(w(6)),
        wm.shown_workspace(o(3)),
        "{:?}",
        wm.shown_workspace(o(3))
    );
    assert!(wm.is_pinned(w(6)) && wm.is_pinned(w(8)));
}

#[test]
fn a_workspace_with_a_window_stays_in_view_when_a_late_name_brings_the_others_home() {
    let mut wm = on_a_dock();
    wm.output_removed(o(2));
    round(&mut wm);
    add_output(&mut wm, 3, RIGHT_SCREEN);
    wm.output_identity(o(3), "DP-1".to_string());
    round(&mut wm);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 7);
    wm.output_identity(o(3), "Dell".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(3)), Some(3));
    assert_eq!(wm.focused_window(), Some(w(7)));
    assert_eq!(screens(&wm)[&6], Some(o(3)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn a_pinned_window_sent_to_another_screen_by_hand_stays_there() {
    let mut wm = on_a_dock();
    press(&mut wm, letter('s'), LOGO | SHIFT);
    press(&mut wm, KEY_0 + 1, LOGO | SHIFT);
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(6)), Some(1));
    wm.output_removed(o(2));
    round(&mut wm);
    dock(&mut wm, 3);
    round(&mut wm);
    assert!(wm.is_pinned(w(6)));
    assert_eq!(wm.window_workspace(w(6)), wm.shown_workspace(o(1)));
}

#[test]
fn workspaces_wait_for_a_lit_screen_when_only_a_held_one_is_left() {
    let mut wm = on_a_dock();
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.output_held(o(2), true);
    round(&mut wm);
    wm.output_removed(o(1));
    round(&mut wm);
    assert_eq!(screens(&wm)[&1], None);
    assert_eq!(wm.focused_window(), None);
    open(&mut wm, 7);
    assert_eq!(wm.window_workspace(w(7)), Some(1));
    add_output(&mut wm, 4, LEFT_SCREEN);
    wm.output_identity(o(4), "projector".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(4)), Some(1));
    assert_eq!(wm.focused_output(), Some(o(4)));
    assert_eq!(wm.focused_window(), Some(w(7)));
    assert_eq!(wm.shown_workspace(o(2)), Some(6));
    let mut wm = on_a_dock();
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.output_removed(o(1));
    wm.output_held(o(2), true);
    round(&mut wm);
    wm.output_held(o(2), false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_pinned_window_follows_to_the_screen_in_use_when_its_own_goes_without_the_focus() {
    let mut wm = on_a_dock();
    press(&mut wm, letter('s'), LOGO | SHIFT);
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(6)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.window_workspace(w(6)), Some(5));
    assert_eq!(wm.focused_window(), Some(w(5)));
    dock(&mut wm, 3);
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(3)));
    assert_eq!(wm.window_workspace(w(6)), wm.shown_workspace(o(3)));
}

#[test]
fn a_workspace_on_a_held_screen_is_not_moved_and_a_held_screen_is_skipped() {
    let mut wm = on_a_dock();
    let docked = screens(&wm);
    wm.output_held(o(2), true);
    round(&mut wm);
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(screens(&wm), docked);
    add_output(&mut wm, 4, Rect::new(3200, 0, 1280, 1024));
    wm.output_identity(o(4), "projector".to_string());
    round(&mut wm);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(4)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_output(), Some(o(1)));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_output(), Some(o(4)));
}

#[test]
fn a_moved_workspace_leaves_an_empty_one_and_not_one_that_was_never_in_view() {
    let mut wm = on_a_dock();
    press(&mut wm, KEY_0 + 1, LOGO);
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 3, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(3)), Some(3));
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(2)), Some(1));
    assert_eq!(wm.shown_workspace(o(1)), Some(4));
    assert_eq!(screens(&wm)[&3], Some(o(1)));
}

#[test]
fn what_a_screen_showed_before_survives_a_restart() {
    let mut wm = on_a_dock();
    for id in [1, 2, 5, 6] {
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 4, LOGO);
    numbered(&mut wm, 4);
    press(&mut wm, KEY_0 + 6, LOGO);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(6));
    let windows = [1, 2, 4, 5, 6];
    let mut again = restarted_with(&wm.note(), &[(1, SCREEN, Some("panel"))], &windows);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(1)), Some(6));
    dock(&mut again, 2);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(2)), Some(6));
    assert_eq!(again.shown_workspace(o(1)), Some(4));
    assert_eq!(again.focused_output(), Some(o(2)));
}

#[test]
fn a_screen_that_goes_during_a_restart_or_before_any_returns_leaves_the_person_where_they_were() {
    let mut wm = on_a_dock();
    for id in [1, 2, 5, 6] {
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 5, LOGO);
    let panel = [(1, SCREEN, Some("panel"))];
    let mut again = restarted_with(&wm.note(), &panel, &[1, 2, 5, 6]);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(1)), Some(5));
    dock(&mut again, 2);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(2)), Some(5));
    assert_eq!(again.focused_output(), Some(o(2)));
    assert_eq!(again.shown_workspace(o(1)), Some(1));
    wm.output_removed(o(1));
    wm.output_removed(o(2));
    round(&mut wm);
    let mut again = restarted_with(&wm.note(), &panel, &[1, 2, 5, 6]);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(1)), Some(5));
}

#[test]
fn an_activation_during_a_restart_wins_over_the_workspace_of_a_screen_that_went() {
    let mut wm = on_a_dock();
    for id in [1, 2, 5, 6] {
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 4, LOGO);
    numbered(&mut wm, 4);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 6, LOGO);
    let note = wm.note();
    let windows = [1, 2, 4, 5, 6];
    let mut again = restarted_with(&note, &[(1, SCREEN, Some("panel"))], &windows);
    again.activation_requested(w(14), true);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(1)), Some(4));
    assert_eq!(again.focused_window(), Some(w(14)));
    for number in [6, 4, 6] {
        press(&mut again, KEY_TAB, LOGO);
        assert_eq!(again.shown_workspace(o(1)), Some(number));
    }
    let mut again = restarted_with(&note, &[], &windows);
    again.activation_requested(w(14), true);
    round(&mut again);
    add_output(&mut again, 1, SCREEN);
    again.output_identity(o(1), "panel".to_string());
    round(&mut again);
    assert_eq!(again.shown_workspace(o(1)), Some(4));
    assert_eq!(again.focused_window(), Some(w(14)));
}

#[test]
fn a_screen_that_goes_during_a_restart_leaves_the_mark_of_another_monitor_alone() {
    let mut wm = on_a_dock();
    for id in [1, 2, 5, 6] {
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 6, LOGO);
    add_output(&mut wm, 4, LEFT_SCREEN);
    wm.output_identity(o(4), "projector".to_string());
    round(&mut wm);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(6));
    press(&mut wm, KEY_0 + 3, LOGO);
    assert_eq!(wm.focused_output(), Some(o(4)));
    let projector = [(4, LEFT_SCREEN, Some("projector"))];
    let mut again = restarted_with(&wm.note(), &projector, &[1, 2, 5, 6]);
    round(&mut again);
    dock(&mut again, 2);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(2)), Some(6));
}

#[test]
fn a_new_workspace_with_the_number_of_one_that_vanished_is_not_the_one_before() {
    let mut wm = on_a_dock();
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 4, LOGO);
    press(&mut wm, KEY_0 + 6, LOGO);
    open(&mut wm, 7);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(6));
    press(&mut wm, KEY_0 + 4, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(7)), Some(4));
    dock(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(6));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn a_new_workspace_is_made_on_a_lit_screen_while_the_one_with_the_focus_is_held() {
    let mut wm = on_a_dock();
    let docked = screens(&wm);
    wm.output_held(o(2), true);
    round(&mut wm);
    press(&mut wm, KEY_0 + 7, LOGO | SHIFT);
    assert_eq!(screens(&wm)[&7], Some(o(1)));
    assert_eq!(wm.window_workspace(w(6)), Some(7));
    press(&mut wm, KEY_0 + 8, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(8));
    assert_eq!(wm.focused_output(), Some(o(1)));
    assert_eq!(wm.shown_workspace(o(2)), Some(6));
    wm.output_removed(o(1));
    round(&mut wm);
    let waiting = screens(&wm);
    press(&mut wm, KEY_0 + 9, LOGO);
    assert_eq!(screens(&wm), waiting);
    add_output(&mut wm, 1, SCREEN);
    wm.output_identity(o(1), "panel".to_string());
    wm.output_held(o(2), false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(8));
    assert_eq!(wm.shown_workspace(o(2)), Some(6));
    for (number, output) in docked {
        assert_eq!(screens(&wm)[&number], output);
    }
}

fn on_a_held_panel_with_the_dock_away() -> Wm {
    let mut wm = on_a_dock();
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.output_held(o(1), true);
    round(&mut wm);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.focused_output(), Some(o(1)));
    assert_eq!(screens(&wm)[&6], None);
    wm
}

fn a_projector(wm: &mut Wm) {
    add_output(wm, 4, LEFT_SCREEN);
    wm.output_identity(o(4), "projector".to_string());
    round(wm);
}

#[test]
fn an_activation_on_a_waiting_workspace_wins_over_the_held_screen_with_the_focus() {
    for expires in [false, true] {
        let mut wm = on_a_held_panel_with_the_dock_away();
        wm.activation_requested(w(6), true);
        round(&mut wm);
        let lit = if expires {
            wm.output_removed(o(1));
            round(&mut wm);
            a_projector(&mut wm);
            o(4)
        } else {
            wm.output_held(o(1), false);
            round(&mut wm);
            o(1)
        };
        assert_eq!(wm.focused_output(), Some(lit));
        assert_eq!(wm.shown_workspace(lit), Some(6));
        assert_eq!(wm.focused_window(), Some(w(6)));
        assert_eq!(wm.broken(), None);
    }
}

#[test]
fn a_pinned_window_that_was_brought_up_goes_home_in_view_and_leaves_the_focus() {
    let mut wm = on_a_dock();
    press(&mut wm, letter('s'), LOGO | SHIFT);
    assert!(wm.is_pinned(w(6)));
    wm.activation_requested(w(1), true);
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(6)), Some(1));
    wm.activation_requested(w(6), true);
    dock(&mut wm, 2);
    round(&mut wm);
    let back = wm.window_workspace(w(6));
    assert_eq!(back, wm.shown_workspace(o(2)));
    assert!(wm.visible(w(6)));
    assert_eq!(wm.focused_output(), Some(o(1)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_dialog_of_a_waiting_window_waits_with_it_for_a_lit_screen() {
    let mut wm = on_a_held_panel_with_the_dock_away();
    wm.window_opened(w(7));
    wm.window_parent(w(7), Some(w(6)));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(7)), Some(6));
    assert_eq!(screens(&wm)[&6], None);
    a_projector(&mut wm);
    assert_eq!(screens(&wm)[&6], Some(o(4)));
    assert_eq!(screens(&wm)[&1], Some(o(1)));
    wm.window_dimensions(w(7), 400, 300);
    press(&mut wm, KEY_0 + 6, LOGO);
    round(&mut wm);
    assert!(wm.placement(w(6)).is_some() && wm.placement(w(7)).is_some());
}

#[test]
fn a_number_out_of_range_in_the_note_is_no_workspace() {
    for line in [
        "left 0",
        "left 257",
        "adrift 0",
        "focus 0 0 gone\noutput 0 0 0 gone",
        "before 257 0 0 panel",
    ] {
        let mut again = restarted_with(&format!("bach-wm note 1\n{line}\n"), &[], &[1]);
        round(&mut again);
        assert_eq!(again.workspace_numbers(), vec![1], "{line}");
        add_output(&mut again, 1, SCREEN);
        round(&mut again);
        assert_eq!(again.shown_workspace(o(1)), Some(1), "{line}");
        assert_eq!(again.broken(), None);
    }
}

#[test]
fn homes_survive_a_restart_while_the_screen_is_away() {
    let mut wm = on_a_dock();
    for id in [1, 2, 5, 6] {
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.output_removed(o(2));
    round(&mut wm);
    let mut again = restarted_with(&wm.note(), &[(1, SCREEN, Some("panel"))], &[1, 2, 5, 6]);
    round(&mut again);
    let undocked = [1, 2, 5, 6].map(|number| (number, Some(o(1))));
    assert_eq!(screens(&again), BTreeMap::from(undocked));
    dock(&mut again, 2);
    round(&mut again);
    let home = |number: u32| screens(&again).get(&number).copied().flatten();
    assert_eq!([home(2), home(5), home(6)], [Some(o(2)); 3]);
    assert_eq!(home(1), Some(o(1)));
    assert_eq!(again.shown_workspace(o(2)), Some(6));
}

#[test]
fn with_every_screen_gone_windows_wait_and_come_back() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.output_removed(o(1));
    round(&mut wm);
    open(&mut wm, 2);
    add_output(&mut wm, 3, SCREEN);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(3)), Some(1));
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert!(wm.placement(w(1)).is_some());
}

#[test]
fn a_trusted_activation_brings_the_window_up_and_an_untrusted_one_marks_it() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    wm.activation_requested(w(1), false);
    let (_, render) = round(&mut wm);
    assert!(
        render
            .workspaces
            .iter()
            .any(|view| view.number == 1 && view.urgent)
    );
    wm.activation_requested(w(1), true);
    let (_, render) = round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(render.workspaces.iter().all(|view| !view.urgent));
}

#[test]
fn bars_see_every_workspace_with_its_screen_and_state() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    let id = binding(&wm, KEY_0 + 4, LOGO | SHIFT);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(
        render.workspaces,
        vec![
            WorkspaceView {
                number: 1,
                name: "1".to_string(),
                output: Some(o(1)),
                active: true,
                urgent: false,
                spare: false,
            },
            WorkspaceView {
                number: 2,
                name: "2".to_string(),
                output: Some(o(2)),
                active: true,
                urgent: false,
                spare: false,
            },
            WorkspaceView {
                number: 4,
                name: "4".to_string(),
                output: Some(o(1)),
                active: false,
                urgent: false,
                spare: false,
            },
        ]
    );
    assert_eq!(render.window_workspaces, vec![(w(1), Some(4))]);
}

#[test]
fn windows_told_after_a_restart_are_all_taken_in() {
    let mut wm = wm();
    for id in 1..=3 {
        wm.window_opened(w(id));
    }
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.sizes.len(), 3);
    assert_eq!(render.shown.len(), 3);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_window_closed_during_a_drag_ends_the_drag() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(&mut wm);
    wm.window_closed(w(1));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.drag, [false]);
}

#[derive(Clone, Debug)]
enum Step {
    Open(u8),
    Dialog(u8, u8),
    Close(u8),
    Key(u8),
    Repeat(u8),
    Enter(u8),
    Hover,
    Arrive(u8),
    Click(u8),
    Button(u8),
    Drag(i16, i16),
    DragAt(u16, u16),
    Release,
    Fullscreen(u8, bool),
    Maximize(u8, bool),
    Activate(u8, bool),
    AddOutput(u8),
    RemoveOutput(u8),
    Held(u8, bool),
    Main(u8),
    Settings(u8, u32),
    Bars(u8, u8),
    Title(u8, bool),
    Parent(u8, u8),
    Later(u8),
    Call(bool),
    PutAway,
    Name(bool),
    Switch(bool),
    LetGo,
    SwipeBegins(bool),
    Overview,
    Types(u8),
    Finds(bool),
    Takes(u8, u16, u16),
    Swipes(i16, i16, u8),
    SwipeEnds(bool),
    Round,
}

#[test]
fn a_float_follows_its_workspace_to_another_screen() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    let before = wm.placement(w(1)).unwrap_or_default();
    wm.output_removed(o(2));
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    let after = wm.placement(w(1)).unwrap_or_default();
    assert_eq!(after.x, before.x - RIGHT_SCREEN.x);
    assert!(SCREEN.contains(after.x, after.y));
}

#[test]
fn a_float_off_the_screen_is_brought_back_into_reach() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(&mut wm);
    wm.drag_moved(10_000, 10_000);
    round(&mut wm);
    wm.drag_released();
    round(&mut wm);
    let rect = wm.placement(w(1)).unwrap_or_default();
    assert_eq!(rect.x, SCREEN.right() - KEPT_IN_VIEW);
    assert_eq!(rect.y, SCREEN.bottom() - KEPT_IN_VIEW);
}

#[test]
fn a_dialog_told_its_parent_after_its_first_round_floats() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.window_parent(w(2), Some(w(1)));
    wm.window_dimensions(w(2), 300, 200);
    round(&mut wm);
    assert!(wm.is_floating(w(2)));
    assert_eq!(wm.tiled_windows(1), vec![w(1)]);
    let (cx, cy) = wm.placement(w(1)).unwrap_or_default().centre();
    assert_eq!(
        wm.placement(w(2)),
        Some(Rect::new(cx - 150, cy - 100, 300, 200))
    );
}

#[test]
fn a_window_told_a_fixed_size_after_its_first_round_floats() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.window_hint(w(2), (400, 300), (400, 300));
    round(&mut wm);
    assert!(wm.is_floating(w(2)));
}

#[test]
fn a_window_tiled_by_hand_stays_tiled_when_its_hints_change() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.window_hint(w(1), (400, 300), (400, 300));
    round(&mut wm);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert!(!wm.is_floating(w(1)));
    wm.window_hint(w(1), (500, 300), (500, 300));
    round(&mut wm);
    assert!(!wm.is_floating(w(1)));
}

#[test]
fn a_size_limited_in_one_direction_only_stays_tiled() {
    let mut wm = wm();
    wm.window_opened(w(1));
    wm.window_hint(w(1), (0, 300), (0, 300));
    wm.window_opened(w(2));
    wm.window_hint(w(2), (400, 0), (400, 0));
    round(&mut wm);
    assert!(!wm.is_floating(w(1)));
    assert!(!wm.is_floating(w(2)));
}

#[test]
fn keys_never_go_to_a_window_under_a_fullscreen_one() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.fullscreen_requested(w(2), true);
    round(&mut wm);
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.drag_requested(w(1), Drag::Move, 0);
    let (manage, _) = round(&mut wm);
    assert!(manage.drag.is_empty());
}

#[test]
fn a_trusted_activation_of_a_covered_window_ends_the_fullscreen() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.fullscreen_requested(w(2), true);
    round(&mut wm);
    wm.activation_requested(w(1), true);
    round(&mut wm);
    assert!(!wm.is_fullscreen(w(2)));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn fullscreen_asked_before_the_first_round_is_kept() {
    let mut wm = wm();
    wm.window_opened(w(1));
    wm.fullscreen_requested(w(1), true);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.fullscreen, vec![(w(1), true)]);
    assert!(manage.sizes.contains(&(w(1), 1920, 1080)));
}

#[test]
fn a_fullscreen_window_sent_onto_another_fullscreen_one_leaves_fullscreen() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.fullscreen_requested(w(1), true);
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    wm.fullscreen_requested(w(2), true);
    round(&mut wm);
    press(&mut wm, KEY_0 + 1, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert!(wm.is_fullscreen(w(1)));
    assert!(!wm.is_fullscreen(w(2)));
}

#[test]
fn a_resize_from_the_left_edge_keeps_the_right_edge() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_requested(w(1), Drag::Resize, EDGE_LEFT | EDGE_TOP);
    round(&mut wm);
    wm.drag_moved(100, 50);
    round(&mut wm);
    let rect = wm.placement(w(1)).unwrap_or_default();
    assert_eq!(rect.right(), start.right());
    assert_eq!(rect.bottom(), start.bottom());
    assert_eq!(rect.x, start.x + 100);
    assert_eq!(rect.y, start.y + 50);
}

#[test]
fn the_first_screen_back_takes_every_waiting_workspace() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    wm.output_removed(o(1));
    round(&mut wm);
    add_output(&mut wm, 3, SCREEN);
    let (_, render) = round(&mut wm);
    let mine: Vec<u32> = render
        .workspaces
        .iter()
        .filter(|view| view.output == Some(o(3)))
        .map(|view| view.number)
        .collect();
    assert_eq!(mine, vec![1, 2]);
    add_output(&mut wm, 4, RIGHT_SCREEN);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(4)), Some(3));
}

#[test]
fn a_dialog_opens_on_its_parent_s_workspace_whatever_screen_has_focus() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_output(), Some(o(2)));
    wm.window_opened(w(3));
    wm.window_parent(w(3), Some(w(1)));
    wm.manage();
    wm.window_dimensions(w(3), 300, 200);
    wm.render();
    assert_eq!(wm.broken(), None);
    assert_eq!(wm.window_workspace(w(3)), Some(1));
    let (cx, cy) = wm.placement(w(1)).unwrap_or_default().centre();
    assert_eq!(
        wm.placement(w(3)),
        Some(Rect::new(cx - 150, cy - 100, 300, 200))
    );
}

#[test]
fn a_dialog_told_its_parent_late_joins_the_parent_s_workspace() {
    let mut wm = wm();
    add_output(&mut wm, 2, RIGHT_SCREEN);
    open(&mut wm, 1);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    open(&mut wm, 2);
    assert_ne!(wm.window_workspace(w(2)), Some(1));
    wm.window_parent(w(2), Some(w(1)));
    wm.window_dimensions(w(2), 300, 200);
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert!(wm.is_floating(w(2)));
    assert!(SCREEN.contains(
        wm.placement(w(2)).unwrap_or_default().x,
        wm.placement(w(2)).unwrap_or_default().y
    ));
}

#[test]
fn a_trusted_activation_told_before_placement_is_kept() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.fullscreen_requested(w(1), true);
    round(&mut wm);
    wm.window_opened(w(2));
    wm.activation_requested(w(2), true);
    round(&mut wm);
    assert!(!wm.is_fullscreen(w(1)));
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn fullscreen_windows_lie_above_the_floats_of_every_screen() {
    for fullscreen_first in [true, false] {
        let mut wm = wm();
        add_output(&mut wm, 2, RIGHT_SCREEN);
        round(&mut wm);
        let (full, float) = if fullscreen_first { (1, 2) } else { (2, 1) };
        if !fullscreen_first {
            press(&mut wm, KEY_SEMICOLON, LOGO);
        }
        open(&mut wm, full);
        wm.fullscreen_requested(w(full), true);
        round(&mut wm);
        if fullscreen_first {
            press(&mut wm, KEY_SEMICOLON, LOGO);
        } else {
            press(&mut wm, letter('j'), LOGO);
        }
        open(&mut wm, float);
        press(&mut wm, KEY_SPACE, LOGO | SHIFT);
        let stack = wm.stack();
        assert_eq!(
            stack.last(),
            Some(&w(full)),
            "fullscreen first: {fullscreen_first}"
        );
    }
}

#[test]
fn a_resize_past_the_screen_top_keeps_the_bottom_edge() {
    for free in [SCREEN, Rect::new(0, 30, 1920, 1050)] {
        let mut wm = wm();
        wm.output_free(o(1), free);
        open(&mut wm, 1);
        press(&mut wm, KEY_SPACE, LOGO | SHIFT);
        let start = wm.placement(w(1)).unwrap_or_default();
        wm.drag_requested(w(1), Drag::Resize, EDGE_TOP);
        round(&mut wm);
        wm.drag_moved(0, -10_000);
        round(&mut wm);
        let rect = wm.placement(w(1)).unwrap_or_default();
        assert_eq!(rect.y, free.y);
        assert_eq!(rect.bottom(), start.bottom());
    }
}

#[test]
fn a_bar_that_comes_while_the_top_edge_is_dragged_leaves_the_smallest_height_at_least() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    wm.window_hint(w(1), (100, 100), (0, 0));
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_requested(w(1), Drag::Resize, EDGE_TOP);
    round(&mut wm);
    wm.drag_moved(0, 1);
    round(&mut wm);
    let taken = start.bottom() - 40;
    wm.output_free(o(1), Rect::new(0, taken, 1920, 1080 - taken));
    round(&mut wm);
    wm.drag_moved(0, -10_000);
    round(&mut wm);
    let rect = wm.placement(w(1)).unwrap_or_default();
    assert_eq!((rect.y, rect.height), (taken, 100));
}

#[test]
fn a_resize_never_goes_beyond_the_largest_size() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.window_hint(w(1), (400, 300), (400, 300));
    wm.window_dimensions(w(1), 400, 300);
    round(&mut wm);
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_requested(w(1), Drag::Resize, EDGE_LEFT);
    round(&mut wm);
    wm.drag_moved(-100, 0);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(start));
    wm.drag_released();
    press(&mut wm, letter('r'), LOGO);
    press(&mut wm, KEY_SEMICOLON, 0);
    assert_eq!(wm.placement(w(1)).map(|rect| rect.width), Some(400));
}

#[test]
fn a_float_dragged_above_the_screen_moves_from_where_it_is_shown() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_requested(w(1), Drag::Move, 0);
    round(&mut wm);
    wm.drag_moved(0, -(start.y + 200));
    round(&mut wm);
    wm.drag_released();
    round(&mut wm);
    assert_eq!(wm.placement(w(1)).map(|rect| rect.y), Some(0));
    press(&mut wm, letter('k'), LOGO | SHIFT);
    assert_eq!(wm.placement(w(1)).map(|rect| rect.y), Some(FLOAT_STEP));
}

#[test]
fn a_fixed_size_below_the_smallest_float_is_kept_when_resized() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.window_hint(w(1), (300, 32), (300, 32));
    wm.window_dimensions(w(1), 300, 32);
    round(&mut wm);
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_requested(w(1), Drag::Resize, EDGE_BOTTOM);
    round(&mut wm);
    wm.drag_moved(0, 1);
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(start));
    wm.drag_released();
    press(&mut wm, letter('r'), LOGO);
    press(&mut wm, letter('k'), 0);
    assert_eq!(wm.placement(w(1)).map(|rect| rect.height), Some(32));
}

#[test]
fn a_dialog_moved_by_hand_stays_when_its_parent_is_told_again() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.window_opened(w(2));
    wm.window_parent(w(2), Some(w(1)));
    wm.manage();
    wm.window_dimensions(w(2), 300, 200);
    wm.render();
    press(&mut wm, letter('j'), LOGO);
    wm.pointer_entered(Some(w(2)));
    wm.pointer_moved();
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, KEY_0 + 2, LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    wm.window_parent(w(2), Some(w(1)));
    wm.window_hint(w(2), (0, 0), (0, 0));
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
}

#[test]
fn a_centred_float_told_its_parent_is_centred_over_it() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 3);
    wm.window_opened(w(2));
    wm.window_hint(w(2), (300, 200), (300, 200));
    wm.manage();
    wm.window_dimensions(w(2), 300, 200);
    wm.render();
    let screen = SCREEN.centre();
    assert_eq!(
        wm.placement(w(2)),
        Some(Rect::new(screen.0 - 150, screen.1 - 100, 300, 200))
    );
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    let (cx, cy) = wm.placement(w(1)).unwrap_or_default().centre();
    assert_eq!(
        wm.placement(w(2)),
        Some(Rect::new(cx - 150, cy - 100, 300, 200))
    );
}

#[test]
fn a_float_moved_while_fullscreen_keeps_its_size() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.window_hint(w(1), (600, 400), (600, 400));
    wm.window_dimensions(w(1), 600, 400);
    round(&mut wm);
    let before = wm.placement(w(1)).unwrap_or_default();
    press(&mut wm, letter('f'), LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO | SHIFT);
    press(&mut wm, letter('f'), LOGO);
    let after = wm.placement(w(1)).unwrap_or_default();
    assert_eq!((after.width, after.height), (before.width, before.height));
}

#[test]
fn a_drag_released_in_the_round_of_its_last_move_keeps_that_move() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    let start = wm.placement(w(1)).unwrap_or_default();
    wm.drag_requested(w(1), Drag::Move, 0);
    round(&mut wm);
    wm.drag_moved(80, 0);
    wm.drag_released();
    round(&mut wm);
    assert_eq!(wm.placement(w(1)).map(|rect| rect.x), Some(start.x + 80));
}

fn master_of_three() -> Wm {
    let mut wm = wm();
    press(&mut wm, letter('s'), LOGO);
    for id in 1..=3 {
        open(&mut wm, id);
    }
    wm
}

pub(crate) fn at(wm: &Wm, id: u64) -> Rect {
    wm.placement(w(id)).unwrap_or_default()
}

#[test]
fn master_puts_the_first_window_left_and_the_rest_in_a_stack() {
    let wm = master_of_three();
    let (one, two, three) = (at(&wm, 1), at(&wm, 2), at(&wm, 3));
    assert_eq!((one.x, one.y, one.height), (10, 10, 1060));
    assert!(
        two.x > one.x + one.width && two.x == three.x,
        "{two:?} {three:?}"
    );
    assert_eq!(two.width, three.width);
    assert!(three.y > two.y + two.height - 1, "{two:?} {three:?}");
    assert!((two.height - three.height).abs() <= 1);
}

#[test]
fn a_new_window_joins_the_bottom_of_the_stack_wherever_focus_is() {
    let mut wm = master_of_three();
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    open(&mut wm, 4);
    assert_eq!(at(&wm, 1).x, 10);
    let (three, four) = (at(&wm, 3), at(&wm, 4));
    assert_eq!(three.x, four.x);
    assert!(four.y > three.y);
}

#[test]
fn swap_master_trades_places_with_the_master() {
    let mut wm = master_of_three();
    let master = at(&wm, 1);
    assert_eq!(wm.focused_window(), Some(w(3)));
    press(&mut wm, KEY_RETURN, LOGO | SHIFT);
    assert_eq!(at(&wm, 3), master);
    assert_eq!(wm.focused_window(), Some(w(3)));
    press(&mut wm, KEY_RETURN, LOGO | SHIFT);
    assert_eq!(at(&wm, 2), master);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn resize_in_master_moves_the_master_edge_and_flip_does_nothing() {
    let mut wm = master_of_three();
    let before = at(&wm, 1);
    press(&mut wm, letter('v'), LOGO);
    assert_eq!(at(&wm, 1), before);
    press(&mut wm, letter('r'), LOGO);
    press(&mut wm, KEY_SEMICOLON, 0);
    press(&mut wm, KEY_ESCAPE, 0);
    assert!(at(&wm, 1).width > before.width);
    assert_eq!(
        at(&wm, 2).x + at(&wm, 2).width,
        at(&wm, 1).x + 1900 - 10 + 10
    );
}

#[test]
fn each_workspace_keeps_its_own_layout() {
    let mut wm = master_of_three();
    open(&mut wm, 4);
    assert_eq!(at(&wm, 4).x, at(&wm, 2).x);
    press(&mut wm, KEY_0 + 2, LOGO);
    for id in 5..=8 {
        open(&mut wm, id);
    }
    assert_ne!(at(&wm, 8).x, at(&wm, 6).x);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(at(&wm, 4).x, at(&wm, 2).x);
    press(&mut wm, letter('e'), LOGO);
    assert_ne!(at(&wm, 4).x, at(&wm, 2).x);
}

fn steps() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0u8..12).prop_map(Step::Open),
        1 => (0u8..12, 0u8..12).prop_map(|(a, b)| Step::Dialog(a, b)),
        2 => (0u8..12).prop_map(Step::Close),
        6 => any::<u8>().prop_map(Step::Key),
        1 => any::<u8>().prop_map(Step::Repeat),
        1 => (0u8..12).prop_map(Step::Enter),
        1 => Just(Step::Hover),
        1 => (0u8..4).prop_map(Step::Arrive),
        1 => (0u8..12).prop_map(Step::Click),
        2 => (0u8..3).prop_map(Step::Button),
        1 => (any::<i16>(), any::<i16>()).prop_map(|(x, y)| Step::Drag(x, y)),
        2 => (0u16..8000, 0u16..1000).prop_map(|(x, y)| Step::DragAt(x, y)),
        1 => Just(Step::Release),
        1 => (0u8..12, any::<bool>()).prop_map(|(a, b)| Step::Fullscreen(a, b)),
        1 => (0u8..12, any::<bool>()).prop_map(|(a, b)| Step::Maximize(a, b)),
        1 => (0u8..12, any::<bool>()).prop_map(|(a, b)| Step::Activate(a, b)),
        1 => (0u8..4).prop_map(Step::AddOutput),
        1 => (0u8..4).prop_map(Step::RemoveOutput),
        1 => (0u8..4, any::<bool>()).prop_map(|(a, b)| Step::Held(a, b)),
        1 => (0u8..5).prop_map(Step::Main),
        1 => (any::<u8>(), any::<u32>()).prop_map(|(a, b)| Step::Settings(a, b)),
        1 => (0u8..4, 0u8..5).prop_map(|(a, b)| Step::Bars(a, b)),
        1 => (0u8..12, any::<bool>()).prop_map(|(a, b)| Step::Title(a, b)),
        1 => (0u8..12, 0u8..12).prop_map(|(a, b)| Step::Parent(a, b)),
        1 => (1u8..70).prop_map(Step::Later),
        2 => any::<bool>().prop_map(Step::Call),
        1 => Just(Step::PutAway),
        1 => any::<bool>().prop_map(Step::Name),
        2 => any::<bool>().prop_map(Step::Switch),
        1 => Just(Step::LetGo),
        2 => any::<bool>().prop_map(Step::SwipeBegins),
        1 => Just(Step::Overview),
        2 => (0u8..5).prop_map(Step::Types),
        1 => any::<bool>().prop_map(Step::Finds),
        1 => (0u8..4, 500u16..1400, 0u16..1000).prop_map(|(a, b, c)| Step::Takes(a, b, c)),
        3 => (-900i16..900, -40i16..40, 0u8..50).prop_map(|(x, y, ms)| Step::Swipes(x, y, ms)),
        3 => (-40i16..40, -400i16..400, 0u8..50).prop_map(|(x, y, ms)| Step::Swipes(x, y, ms)),
        1 => any::<bool>().prop_map(Step::SwipeEnds),
        3 => Just(Step::Round),
    ]
}

fn under_a_bar(wm: &Wm) -> Option<String> {
    for (id, window) in &wm.windows {
        let Some(placement) = wm.placements.get(id) else {
            continue;
        };
        let (Some(rect), Some(output)) = (placement.rect, wm.outputs.get(&placement.output)) else {
            continue;
        };
        let room = output.room();
        let on_a_strip = wm.on_a_strip(*id).is_some() && !window.maximized;
        let clear = if window.fullscreen {
            rect == output.rect
        } else if window.floating && !window.maximized {
            wm.in_hand(*id) || rect.y >= room.y && rect.y < room.bottom() && rect.right() > room.x
        } else if on_a_strip {
            let number = window.workspace;
            let glanced = wm.workspaces.get(&number).and_then(|one| one.eye.glanced);
            let moves = wm.pulls_a_row() || wm.grip_in_row(number).is_some();
            let in_view = wm.last_tiled(number, None) == Some(*id) && glanced.is_none() && !moves;
            let part = Rect { x: room.x, ..rect };
            let whole = if in_view { rect } else { part };
            whole.within(room) == whole
        } else {
            rect.within(room) == rect
        };
        if !clear {
            return Some(format!("{id:?} at {rect:?} is not clear of {room:?}"));
        }
    }
    None
}

fn arrives_otherwise_before_a_round(wm: &Wm, id: OutputId) -> Option<String> {
    let nothing_else_waits = !wm.is_switching()
        && wm.drag.is_none()
        && wm.restoring.is_none()
        && wm.summoned.is_empty()
        && wm.windows.values().all(Window::has_a_spot)
        && wm.outputs.get(&id).is_some_and(|output| !output.held);
    if !nothing_else_waits {
        return None;
    }
    let mut before = wm.clone();
    before.pointer_arrived(id);
    round(&mut before);
    let mut after = wm.clone();
    round(&mut after);
    after.pointer_arrived(id);
    round(&mut after);
    let stands = |wm: &Wm| {
        let shown: Vec<Option<u32>> = wm.outputs.values().map(|output| output.shown).collect();
        (wm.focused_output(), wm.focused_window(), wm.passed, shown)
    };
    let (before, after) = (stands(&before), stands(&after));
    (before != after).then(|| format!("{before:?} before a round, {after:?} after it"))
}

fn moved_by_a_main_screen(wm: &Wm, id: Option<OutputId>) -> Option<String> {
    let mut stays = wm.clone();
    round(&mut stays);
    let mut told = stays.clone();
    told.main_output(id);
    let (manage, render) = round(&mut told);
    let (as_ever, drawn) = round(&mut stays);
    stays.main = id;
    let same = told == stays && manage == as_ever && render == drawn;
    (!same).then(|| format!("{id:?} as the main screen moved something"))
}

fn drops_otherwise_before_a_round(wm: &Wm) -> Option<String> {
    let nothing_else_waits = !wm.is_switching()
        && wm.restoring.is_none()
        && wm.summoned.is_empty()
        && wm.windows.values().all(Window::has_a_spot);
    let id = wm.drag.filter(|_| nothing_else_waits)?.window;
    let was_in_hand = wm.in_hand(id);
    let mut settled = wm.clone();
    round(&mut settled);
    let view = |wm: &Wm, number: u32| wm.workspaces.get(&number).map(|one| one.eye);
    let scrolled = |number: u32| view(wm, number) != view(&settled, number);
    let lit = wm.outputs.iter().filter(|(_, output)| !output.held);
    lit.map(|(output, at)| (output, at.rect))
        .find_map(|(output, rect)| {
            let dropped = |wm: &Wm| {
                let mut wm = wm.clone();
                wm.drag_at(rect.x + rect.width / 2, rect.y + rect.height / 2);
                wm.drag_moved(100, 0);
                wm.drag_released();
                round(&mut wm);
                let shown: Vec<Option<u32>> =
                    wm.outputs.values().map(|output| output.shown).collect();
                let strip = wm.on_a_strip(id);
                let row = strip.map(|number| wm.tiled_windows(number));
                let along = |rect: Rect| match strip {
                    Some(number) if scrolled(number) => Rect { x: 0, ..rect },
                    _ => rect,
                };
                let stands = wm.placement(id).map(along);
                let on = (
                    wm.window_workspace(id),
                    stands.zip(Some(row)).filter(|_| was_in_hand),
                );
                (on, wm.focused_output(), wm.focused_window(), shown)
            };
            let (before, after) = (dropped(wm), dropped(&settled));
            (before != after)
                .then(|| format!("on {output:?}: {before:?} before a round, {after:?} after it"))
        })
}

fn given_to(screen: u64) -> String {
    if screen.is_multiple_of(3) {
        "desk".to_string()
    } else {
        String::new()
    }
}

fn astray(wm: &Wm) -> Option<String> {
    let lit = |home: &Option<String>| {
        wm.outputs
            .values()
            .any(|output| !output.held && home.is_some() && output.identity == *home)
    };
    let shows = |home: &Option<String>| {
        wm.outputs.values().any(|output| {
            !output.held && output.shows() && home.is_some() && output.identity == *home
        })
    };
    let screen = |number: u32| {
        wm.workspaces
            .get(&number)
            .and_then(|workspace| workspace.output)
            .and_then(|output| wm.outputs.get(&output))
    };
    let waits = wm.workspaces.iter().find(|(_, workspace)| {
        workspace.output.is_none() && wm.outputs.values().any(|output| !output.held)
    });
    if let Some((number, _)) = waits {
        return Some(format!("workspace {number} waits while a screen is lit"));
    }
    if wm.focused_output.is_none() && wm.outputs.values().any(|output| !output.held) {
        return Some("no screen has the focus".to_string());
    }
    let workspace = wm.workspaces.iter().find(|(number, workspace)| {
        lit(&workspace.home)
            && screen(**number).is_none_or(|output| output.identity != workspace.home)
    });
    let tied = wm.workspaces.iter().find(|(number, workspace)| {
        let named = |output: &&Output| {
            let name = wm.settings.ties.get(number);
            !output.held
                && name.is_some()
                && (output.given.as_ref() == name || output.identity.as_ref() == name)
        };
        let on = workspace.output.and_then(|output| wm.outputs.get(&output));
        let waits = on.is_some_and(|output| output.held && output.identity == workspace.home);
        !workspace.by_hand
            && !waits
            && wm.outputs.values().any(|output| named(&output))
            && on.filter(named).is_none()
    });
    let empty = |id: &OutputId| wm.outputs.get(id).is_some_and(|output| !output.shows());
    if wm.focused_output.as_ref().is_some_and(empty) {
        return Some("a screen that shows no workspace has the focus".to_string());
    }
    let pinned = wm.windows.iter().find(|(_, window)| {
        window.placed
            && window.pinned
            && shows(&window.pinned_home)
            && screen(window.workspace).is_none_or(|output| output.identity != window.pinned_home)
    });
    workspace
        .map(|(number, workspace)| format!("workspace {number} is away from {:?}", workspace.home))
        .or(tied.map(|(number, _)| format!("workspace {number} is away from its tie")))
        .or(pinned.map(|(id, window)| format!("{id:?} is away from {:?}", window.pinned_home)))
}

fn on_screen(wm: &Wm, id: WindowId) -> Option<OutputId> {
    let number = wm.window_workspace(id)?;
    wm.workspaces.get(&number)?.output
}

fn off_held_screens(wm: &Wm) -> BTreeMap<OutputId, BTreeMap<WindowId, u32>> {
    wm.outputs
        .iter()
        .filter(|(_, output)| output.held && output.shown.is_some())
        .map(|(id, _)| {
            let elsewhere = wm
                .windows
                .iter()
                .filter(|(window, state)| state.placed && on_screen(wm, **window) != Some(*id))
                .map(|(window, state)| (*window, state.workspace))
                .collect();
            (*id, elsewhere)
        })
        .collect()
}

fn taken_by_a_held_screen(
    wm: &Wm,
    before: &BTreeMap<OutputId, BTreeMap<WindowId, u32>>,
) -> Option<String> {
    before.iter().find_map(|(id, elsewhere)| {
        wm.outputs.get(id).filter(|output| output.held)?;
        let (window, number) = elsewhere.iter().find(|(window, number)| {
            wm.window_workspace(**window) == Some(**number) && on_screen(wm, **window) == Some(*id)
        })?;
        Some(format!(
            "{id:?} took workspace {number} with {window:?} while it was held"
        ))
    })
}

fn in_sight(wm: &Wm, number: u32) -> bool {
    let mut shown = wm.outputs.values().map(|output| output.shown);
    shown.any(|shown| shown == Some(number))
}

fn pins_in_sight(wm: &Wm, before: &BTreeMap<WindowId, u32>) -> BTreeMap<WindowId, u32> {
    let pinned = wm
        .windows
        .iter()
        .filter(|(_, window)| window.placed && window.pinned);
    pinned
        .map(|(id, window)| (*id, window.workspace))
        .filter(|(id, number)| in_sight(wm, *number) || before.get(id) == Some(number))
        .collect()
}

fn pin_out_of_sight(wm: &Wm, before: &BTreeMap<WindowId, u32>) -> Option<WindowId> {
    let lit = |output: &Output| !output.held && output.shows();
    if !wm.outputs.values().any(lit) {
        return None;
    }
    let mut pinned = wm
        .windows
        .iter()
        .filter(|(id, window)| before.contains_key(id) && window.pinned);
    pinned
        .find(|(_, window)| !in_sight(wm, window.workspace))
        .map(|(id, _)| *id)
}

fn viewed_wrong(wm: &Wm, was_held: Option<(OutputId, View)>, render: &Render) -> Option<String> {
    let mut held = was_held.map(|(output, _)| output);
    for (output, view) in &render.views {
        match view {
            View::LetGo { .. } if held != Some(*output) => {
                return Some(format!("{output:?} is let go and was not held"));
            }
            View::LetGo { .. } => held = None,
            View::Held { beside, by } => {
                let on = |number| wm.workspaces.get(&number).and_then(|one| one.output);
                let shown = wm.shown_workspace(*output);
                let is_beside = beside.is_none_or(|number| {
                    on(number) == Some(*output)
                        && shown.is_some_and(|it| (number > it) == (*by > 0))
                });
                if !is_beside && *by != 0 {
                    return Some(format!("{beside:?} is not beside {shown:?} at {by}"));
                }
                if held.is_some_and(|held| held != *output) {
                    return Some(format!("{held:?} stays held beside {output:?}"));
                }
                held = Some(*output);
            }
        }
    }
    let gone = |output: &OutputId| !wm.outputs.contains_key(output);
    let held = held.filter(|output| !gone(output));
    let holds = wm.view_sent.map(|(output, _)| output);
    (held != holds).then(|| format!("{held:?} is held and {holds:?} is known"))
}

pub fn of_width(width: u32) -> BorderSetting {
    BorderSetting {
        width: Some(width),
        ..BorderSetting::default()
    }
}

fn some_rules(n: u32) -> Vec<Rule> {
    let yes = |at: u32| [None, None, Some(true), Some(false)][(n >> at) as usize % 4];
    vec![
        Rule {
            matches: vec![Match {
                app_id: Some(format!("app {}", n % 4)),
                ..Match::default()
            }],
            wanted: Wanted {
                float: yes(0),
                size: (n & 1 << 20 != 0).then_some((Length::Percent(40), Length::Units(300))),
                position: (n & 1 << 21 != 0).then_some((Edge::End(5), Edge::Middle)),
                place: match n % 5 {
                    0 => Some(Place::Workspace(n % 11)),
                    1 => Some(Place::Monitor("desk".to_string())),
                    2 => Some(Place::Monitor("screen 3".to_string())),
                    3 => Some(Place::Scratchpad(
                        ["", "music"][n as usize >> 28 & 1].to_string(),
                    )),
                    _ => None,
                },
                fullscreen: yes(2),
                maximize: yes(4),
                pin: yes(6),
                focus: yes(8),
                remember: yes(16),
            },
            looks: Looks {
                corners: (n & 1 << 23 != 0).then_some(0),
                dim: (n & 1 << 24 != 0).then_some(30),
                blur: Some(BlurSetting {
                    behind: match n >> 25 & 3 {
                        0 => Some(Behind::Nothing),
                        1 => Some(Behind::Wallpaper),
                        2 => Some(Behind::Everything),
                        _ => None,
                    },
                    size: (n & 1 << 27 != 0).then_some(20),
                }),
                ..Looks::default()
            },
            ..Rule::default()
        },
        Rule {
            matches: vec![Match {
                dialog: Some(true),
                ..Match::default()
            }],
            wanted: Wanted {
                float: yes(10),
                size: (n & 1 << 22 != 0).then_some((Length::Units(200), Length::Percent(20))),
                focus: yes(12),
                pin: yes(14),
                remember: yes(18),
                ..Wanted::default()
            },
            looks: Looks {
                border: (n & 1 << 25 != 0).then_some(of_width(BORDER_MOST)),
                ..Looks::default()
            },
            ..Rule::default()
        },
        Rule {
            matches: vec![Match {
                title: Some("loud*".to_string()),
                ..Match::default()
            }],
            looks: Looks {
                border: (n & 1 << 26 != 0).then_some(of_width(n >> 27)),
                glow: Some(HaloSetting {
                    size: Some(n % 3),
                    ..HaloSetting::default()
                }),
                ..Looks::default()
            },
            ..Rule::default()
        },
    ]
}

fn other_settings(now: &Settings, n: u8, rules: u32) -> Settings {
    let mut settings = now.clone();
    settings.rules = some_rules(rules);
    let ruled = Some(Place::Scratchpad("music".to_string()));
    settings.scratchpads.clear();
    if settings.rules.iter().any(|rule| rule.wanted.place == ruled) {
        let program = vec![format!("pad {}", n % 2)];
        settings.scratchpads.insert("music".to_string(), program);
    }
    settings.gaps_inner = i32::from(n % 40);
    settings.gaps_outer = i32::from(n / 4);
    settings.look.border.width = u32::from(n % 5);
    settings.focus_follows_mouse = n.is_multiple_of(2);
    settings.back_and_forth = n.is_multiple_of(3);
    settings.workspace_swipe = [None, Some(3), Some(4)][usize::from(n % 3)];
    settings.overview_swipe = [Some(4), None, Some(3)][usize::from(n % 3)];
    settings.motion = [Motion::Full, Motion::Reduced, Motion::Off][usize::from(n / 3 % 3)];
    settings.layout = match n % 5 {
        0 => Layout::Master,
        1 | 2 => Layout::Scrolling,
        _ => Layout::Dwindle,
    };
    settings.layouts = [(2, Layout::Scrolling), (3, Layout::Master)]
        .into_iter()
        .filter(|_| n.is_multiple_of(2))
        .collect();
    settings.bindings = if n.is_multiple_of(7) {
        Bindings::buttons_only(LOGO)
    } else {
        Bindings::i3(LOGO, vec!["kitty".to_string()])
    };
    if n.is_multiple_of(2) {
        for key in vim_keys() {
            settings.bindings.bind(OVERVIEW_MODE, key);
        }
    }
    match n % 4 {
        0 => settings.ties.clear(),
        1 => {
            settings.ties.insert(2, "desk".to_string());
            settings.ties.insert(3, "screen 3".to_string());
        }
        _ => {}
    }
    settings
}

pub(crate) fn vim_keys() -> Vec<Key> {
    let key = |letter: char, modifiers, action| Key {
        keysym: u32::from(letter),
        modifiers,
        action: Act::Named(action),
        repeat: false,
    };
    vec![
        key('h', 0, Action::Focus(Dir::Left)),
        key('j', 0, Action::Focus(Dir::Down)),
        key('k', 0, Action::Focus(Dir::Up)),
        key('l', 0, Action::Focus(Dir::Right)),
        key('/', 0, Action::Search(None)),
        key('n', 0, Action::Search(Some(Way::Next))),
        key('n', SHIFT, Action::Search(Some(Way::Previous))),
    ]
}

fn led_astray(wm: &Wm, render: &Render) -> Option<String> {
    let focus = match render.pointer? {
        PointerTo::Window(id) => (Some(id), wm.focused_output()),
        PointerTo::Output(id) => (None, Some(id)),
    };
    let now = (wm.focused_window(), wm.focused_output());
    (focus != now).then(|| format!("the pointer goes to {focus:?} and the focus is on {now:?}"))
}

fn take(wm: &mut Wm, step: Step, open: &mut BTreeSet<u8>) {
    let id = |n: u8| WindowId(u64::from(n));
    match step {
        Step::Open(n) => {
            if open.insert(n) {
                wm.window_opened(id(n));
                wm.window_app_id(id(n), Some(format!("app {}", n % 4)));
                wm.window_identified(id(n), u64::from(n) + 1000);
            }
        }
        Step::Dialog(n, parent) => {
            if open.insert(n) {
                wm.window_opened(id(n));
                wm.window_identified(id(n), u64::from(n) + 1000);
                wm.window_parent(id(n), Some(id(parent)));
            }
        }
        Step::Close(n) => {
            if open.remove(&n) {
                wm.window_closed(id(n));
            }
        }
        Step::Key(n) => {
            let count = wm.settings().bindings.keys().count().max(1);
            wm.key_pressed(BindingId(usize::from(n) % count));
        }
        Step::Repeat(n) => {
            let count = wm.settings().bindings.keys().count().max(1);
            wm.key_repeated(BindingId(usize::from(n) % count));
        }
        Step::Enter(n) => wm.pointer_entered(Some(id(n))),
        Step::Hover => wm.pointer_moved(),
        Step::Arrive(n) => wm.pointer_arrived(OutputId(u64::from(n))),
        Step::Click(n) => wm.clicked(id(n)),
        Step::Button(n) => wm.button_pressed(usize::from(n)),
        Step::Drag(x, y) => wm.drag_moved(i32::from(x), i32::from(y)),
        Step::DragAt(x, y) => wm.drag_at(i32::from(x), i32::from(y)),
        Step::Release => wm.drag_released(),
        Step::Fullscreen(n, on) => wm.fullscreen_requested(id(n), on),
        Step::Maximize(n, on) => wm.maximize_requested(id(n), on),
        Step::Activate(n, trusted) => wm.activation_requested(id(n), trusted),
        Step::AddOutput(n) => {
            let x = i32::from(n) * 2000;
            add_output(wm, u64::from(n), Rect::new(x, 0, 1600, 900));
            wm.output_identity(OutputId(u64::from(n)), format!("screen {n}"));
            wm.output_given_name(OutputId(u64::from(n)), given_to(u64::from(n)));
        }
        Step::RemoveOutput(n) => wm.output_removed(OutputId(u64::from(n))),
        Step::Held(n, held) => wm.output_held(OutputId(u64::from(n)), held),
        Step::Main(n) => {
            let id = (n < 4).then_some(OutputId(u64::from(n)));
            assert_eq!(moved_by_a_main_screen(wm, id), None);
            wm.main_output(id);
        }
        Step::Settings(n, rules) => {
            let settings = other_settings(wm.settings(), n, rules);
            wm.settings_changed(settings);
        }
        Step::Bars(n, bars) => {
            let free = match bars {
                0 => Rect::new(0, 0, 1600, 900),
                1 => Rect::new(0, 30, 1600, 870),
                2 => Rect::new(0, 0, 1600, 860),
                3 => Rect::new(800, 30, 800, 840),
                _ => Rect::new(5000, 0, 1600, 900),
            };
            wm.output_free(OutputId(u64::from(n)), free);
        }
        Step::Title(n, loud) => {
            let title = if loud { "loud and clear" } else { "quiet" };
            wm.window_title(id(n), Some(title.to_string()));
        }
        Step::Parent(n, parent) => {
            let parent = Some(parent).filter(|parent| *parent != n && open.contains(parent));
            wm.window_parent(id(n), parent.map(id));
        }
        Step::Later(seconds) => wm.time_is(wm.now + Duration::from_secs(seconds.into())),
        Step::Call(starts) => {
            for order in wm.act(Action::Scratchpad("music".to_string())) {
                let Order::SpawnForPad(pad, program) = order else {
                    panic!("a call gave {order:?}");
                };
                assert_eq!(Some(&program), wm.settings().scratchpads.get(&pad));
                let again = |wm: &mut Wm| wm.act(Action::Scratchpad(pad.clone()));
                assert_eq!(again(wm), []);
                if !starts {
                    wm.not_started(&pad);
                    assert_eq!(again(wm), [Order::SpawnForPad(pad.clone(), program)]);
                }
            }
        }
        Step::LetGo => wm.modifiers_let_go(),
        Step::SwipeBegins(false) => wm.swipe_began(),
        Step::SwipeBegins(true) => wm.overview_swipe_began(),
        Step::Overview => {
            wm.act(Action::Overview);
        }
        Step::Types(at) => {
            let letters = ['q', 'u', 'l', 'd'];
            let letter = letters.get(usize::from(at)).copied();
            let typed = letter.map_or(crate::finding::Typed::Backspace, |typed| {
                crate::finding::Typed::Letter { typed, latin: None }
            });
            wm.typed(typed, BTreeMap::new);
            let lit = wm.lit_windows().unwrap_or_default();
            let chosen = wm.chosen().filter(|_| !lit.is_empty());
            assert!(!wm.is_typing() || chosen.is_none_or(|chosen| lit.contains(&chosen)));
        }
        Step::Finds(goes) => {
            wm.act(match (goes, wm.is_open()) {
                (_, false) => Act::Named(Action::Overview),
                (true, true) => Act::OverviewGoes,
                (false, true) => Act::OverviewBack,
            });
        }
        Step::Takes(n, x, y) => {
            if !wm.is_open() {
                wm.act(Action::Overview);
                take(wm, Step::Round, open);
            }
            wm.overview_pressed();
            wm.drag_at(i32::from(n) * 2000 + i32::from(x), i32::from(y));
            wm.drag_moved(0, 20);
            if let Some(aim) = wm.aim() {
                assert!(open.contains(&u8::try_from(aim.window.0).unwrap_or(u8::MAX)));
            }
        }
        Step::Swipes(x, y, ms) => {
            wm.time_is(wm.now + Duration::from_millis(ms.into()));
            wm.swipe_passed(wm.now, f64::from(x), f64::from(y));
        }
        Step::SwipeEnds(cancelled) => wm.swipe_ended(cancelled),
        Step::Switch(next) => {
            let way = if next { Way::Next } else { Way::Previous };
            let found = wm
                .settings()
                .bindings
                .keys()
                .find(|(_, _, key)| key.action == Act::Named(Action::SwitchWindow(way)))
                .map(|(id, ..)| id);
            if let Some(id) = found {
                wm.key_pressed(id);
            }
        }
        Step::PutAway => {
            wm.act(Action::SendToScratchpad("music".to_string()));
        }
        Step::Name(some) => {
            let name = if some { "some name" } else { "" };
            wm.act(Action::NameWorkspace(name.to_string()));
        }
        Step::Round => {
            let manage = wm.manage();
            for (window, width, height) in &manage.sizes {
                assert!(*width > 0 && *height > 0);
                wm.window_dimensions(*window, *width, *height);
            }
            if let Some(Some(focus)) = manage.focus {
                assert!(open.contains(&u8::try_from(focus.0).unwrap_or(u8::MAX)));
            }
            if let Some(focus) = wm.focused_window()
                && !wm.is_floating(focus)
                && !wm.is_fullscreen(focus)
            {
                for window in open.iter().map(|n| WindowId(u64::from(*n))) {
                    assert!(
                        window == focus
                            || wm.window_workspace(window) != wm.window_workspace(focus)
                            || !wm.is_maximized(window),
                        "{window:?} stays maximized over the focused tile {focus:?}"
                    );
                }
            }
            let was_held = wm.view_sent;
            let was_open = wm.told_open();
            let render = wm.render();
            assert_eq!(wm.zoomed_wrong(&was_open, &render), None);
            assert_eq!(viewed_wrong(wm, was_held, &render), None);
            assert_eq!(led_astray(wm, &render), None);
            for (id, mark) in &render.marks {
                assert!(mark.is_none() || wm.window_workspace(*id).is_some());
            }
            if let Some(stack) = render.stack {
                let unique: BTreeSet<WindowId> = stack.iter().copied().collect();
                assert_eq!(unique.len(), stack.len());
            }
            for view in &render.workspaces {
                assert!((1..=MAX_WORKSPACE).contains(&view.number));
            }
            assert_eq!(astray(wm), None);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_pointer_goes_only_where_the_focus_is_also_when_things_happen_during_a_round(
        steps in proptest::collection::vec((steps(), steps()), 1..100),
    ) {
        let mut wm = tying(&[], false);
        let mut open = BTreeSet::new();
        for (before, during) in steps {
            take(&mut wm, before, &mut open);
            for (window, width, height) in wm.manage().sizes {
                wm.window_dimensions(window, width, height);
            }
            if !matches!(during, Step::Round) {
                take(&mut wm, during, &mut open);
            }
            let render = wm.render();
            prop_assert_eq!(led_astray(&wm, &render), None);
        }
    }

    #[test]
    fn the_model_keeps_its_rules_whatever_happens(
        tied in 0..4u8,
        rebooted in any::<bool>(),
        steps in proptest::collection::vec(steps(), 1..200),
    ) {
        let ties: Vec<(u32, &str)> = match tied {
            0 => Vec::new(),
            1 => vec![(1, "screen 2"), (3, "screen 1"), (4, "desk"), (5, "desk")],
            2 => (1..=MAX_WORKSPACE).map(|number| (number, "desk")).collect(),
            _ => (2..=MAX_WORKSPACE)
                .map(|number| (number, "screen 1"))
                .collect(),
        };
        let mut wm = tying(&ties, tied > 0);
        wm.settings.look.border.width = 2;
        if rebooted {
            wm.homes_read("bach-wm homes 1\nhome 2 screen 1\nhome 3 screen 2\nhome 6 screen 3\n");
        }
        wm.output_identity(o(1), "screen 1".to_string());
        let mut open = BTreeSet::new();
        let mut screens = BTreeMap::from([(1u64, SCREEN)]);
        let mut pins = BTreeMap::new();
        let mut elsewhere = off_held_screens(&wm);
        for step in steps {
            match step {
                Step::AddOutput(n) => {
                    screens.insert(u64::from(n), Rect::new(i32::from(n) * 2000, 0, 1600, 900));
                }
                Step::RemoveOutput(n) => {
                    screens.remove(&u64::from(n));
                }
                _ => {}
            }
            if !wm.is_switching() {
                elsewhere = off_held_screens(&wm);
            }
            let round = matches!(step, Step::Round);
            if let Step::Arrive(n) = step {
                let id = OutputId(u64::from(n));
                prop_assert_eq!(arrives_otherwise_before_a_round(&wm, id), None);
            }
            take(&mut wm, step, &mut open);
            if round {
                prop_assert_eq!(pin_out_of_sight(&wm, &pins), None);
            }
            if !wm.is_switching() {
                pins = pins_in_sight(&wm, &pins);
            }
            prop_assert_eq!(wm.broken(), None);
            prop_assert_eq!(taken_by_a_held_screen(&wm, &elsewhere), None);
            prop_assert_eq!(drops_otherwise_before_a_round(&wm), None);
            if round {
                prop_assert_eq!(under_a_bar(&wm), None);
            }
        }
        take(&mut wm, Step::Round, &mut open);
        prop_assert_eq!(wm.broken(), None);
        prop_assert_eq!(pin_out_of_sight(&wm, &pins), None);
        if wm.pulls_a_row() {
            take(&mut wm, Step::SwipeEnds(false), &mut open);
            take(&mut wm, Step::Round, &mut open);
        }
        if wm.grip().is_some() {
            take(&mut wm, Step::Release, &mut open);
            take(&mut wm, Step::Round, &mut open);
        }
        let restarted = restarted_from_note(&wm, &screens, &open);
        prop_assert_eq!(restarted.broken(), None);
        for window in &open {
            let before = WindowId(u64::from(*window));
            let after = WindowId(u64::from(*window) + 100);
            prop_assert_eq!(restarted.is_stowed(after), wm.is_stowed(before));
            if wm.window_workspace(before).is_some() {
                prop_assert_eq!(restarted.window_workspace(after), wm.window_workspace(before));
                prop_assert_eq!(restarted.is_floating(after), wm.is_floating(before));
                prop_assert_eq!(restarted.is_maximized(after), wm.is_maximized(before));
                prop_assert_eq!(restarted.is_pinned(after), wm.is_pinned(before));
                if !wm.is_floating(before) {
                    prop_assert_eq!(restarted.placement(after), wm.placement(before));
                }
            }
        }
        for window in &open {
            let id = WindowId(u64::from(*window));
            let kept = [
                wm.window_workspace(id).is_some(),
                wm.is_stowed(id),
            ];
            prop_assert_eq!(kept.iter().filter(|kept| **kept).count(), 1);
            if let Some(rect) = wm.placement(id) {
                prop_assert!(rect.width > 0 && rect.height > 0);
            }
        }
    }

    #[test]
    fn an_activated_window_comes_into_view_when_the_screens_are_lit_again(
        steps in proptest::collection::vec(steps(), 0..20),
        dark in proptest::collection::vec((0u8..4, 0u8..4), 0..8),
        window in 0u8..12,
        light in proptest::collection::vec((0u8..4, 0u8..4), 0..8),
    ) {
        let screen = |n: u8, what: u8| match what {
            0 => Step::RemoveOutput(n),
            1 | 2 => Step::Held(n, true),
            _ => Step::Round,
        };
        let back = |n: u8, what: u8| match what {
            0 => Step::RemoveOutput(n),
            1 => Step::AddOutput(n),
            2 => Step::Held(n, false),
            _ => Step::Round,
        };
        let mut wm = on_a_dock();
        wm.output_identity(o(1), "screen 1".to_string());
        wm.output_identity(o(2), "screen 2".to_string());
        let mut open = BTreeSet::from([1, 2, 5, 6]);
        let id = WindowId(u64::from(window));
        let steps = steps.into_iter().chain([Step::Open(window), Step::Round]);
        let mut elsewhere = off_held_screens(&wm);
        for step in steps.chain(dark.into_iter().map(|(n, what)| screen(n, what))) {
            if !wm.is_switching() {
                elsewhere = off_held_screens(&wm);
            }
            take(&mut wm, step, &mut open);
            prop_assert_eq!(taken_by_a_held_screen(&wm, &elsewhere), None);
        }
        take(&mut wm, Step::Activate(window, true), &mut open);
        for step in light.into_iter().map(|(n, what)| back(n, what)) {
            let elsewhere = off_held_screens(&wm);
            take(&mut wm, step, &mut open);
            prop_assert_eq!(wm.broken(), None);
            prop_assert_eq!(taken_by_a_held_screen(&wm, &elsewhere), None);
        }
        for n in 0..4 {
            take(&mut wm, Step::Held(n, false), &mut open);
        }
        if wm.outputs.is_empty() {
            take(&mut wm, Step::AddOutput(3), &mut open);
        }
        take(&mut wm, Step::Round, &mut open);
        prop_assert!(wm.visible(id));
        if !wm.is_pinned(id) {
            let shown = wm.focused_output().and_then(|output| wm.shown_workspace(output));
            prop_assert_eq!(shown, wm.window_workspace(id));
        }
    }
}

#[test]
fn maximize_covers_the_workspace_inside_the_outer_gap_above_its_neighbours() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    let id = binding(&wm, letter('m'), LOGO);
    wm.key_pressed(id);
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.maximized, vec![(w(2), true)]);
    assert!(manage.sizes.contains(&(w(2), 1900, 1060)));
    assert!(manage.fullscreen.is_empty());
    assert!(render.positions.contains(&(w(2), 10, 10)));
    assert_eq!(render.stack, None);
    press(&mut wm, letter('j'), LOGO);
    wm.key_pressed(binding(&wm, letter('m'), LOGO));
    let (_, render) = round(&mut wm);
    assert_eq!(render.stack, Some(vec![w(2), w(1)]));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert!(!wm.is_maximized(w(1)));
    press(&mut wm, letter('m'), LOGO);
    round(&mut wm);
    let id = binding(&wm, letter('m'), LOGO);
    assert_eq!(at(&wm, 1), Rect::new(10, 10, 948, 1060));
    wm.key_pressed(id);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.maximized, vec![(w(2), false)]);
    assert!(manage.sizes.contains(&(w(2), 947, 1060)));
}

#[test]
fn focusing_or_opening_another_tile_ends_a_maximize() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, letter('m'), LOGO);
    assert!(wm.is_maximized(w(2)));
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(!wm.is_maximized(w(2)));
    press(&mut wm, letter('m'), LOGO);
    assert!(wm.is_maximized(w(1)));
    open(&mut wm, 3);
    assert!(!wm.is_maximized(w(1)));
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn an_app_may_ask_to_be_maximized_also_before_it_is_placed() {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.maximize_requested(w(1), true);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.maximized, vec![(w(1), true)]);
    wm.window_opened(w(2));
    wm.window_opened(w(3));
    wm.maximize_requested(w(2), true);
    wm.maximize_requested(w(3), true);
    round(&mut wm);
    assert!(!wm.is_maximized(w(1)));
    assert_eq!(
        [w(2), w(3)]
            .iter()
            .filter(|id| wm.is_maximized(**id))
            .count(),
        1
    );
    wm.maximize_requested(w(1), false);
    assert_eq!(wm.broken(), None);
}

#[test]
fn fake_fullscreen_tells_the_app_but_keeps_the_tile() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    let before = at(&wm, 2);
    let id = binding(&wm, letter('f'), LOGO | SHIFT);
    wm.key_pressed(id);
    let (manage, render) = round(&mut wm);
    assert!(wm.is_fake_fullscreen(w(2)));
    assert_eq!(manage.fullscreen, vec![(w(2), true)]);
    assert!(manage.sizes.is_empty() && render.positions.is_empty());
    assert_eq!(at(&wm, 2), before);
    wm.fullscreen_requested(w(2), true);
    let (manage, _) = round(&mut wm);
    assert!(manage.sizes.is_empty() && manage.fullscreen.is_empty());
    assert!(!wm.is_fullscreen(w(2)));
    wm.fullscreen_requested(w(2), false);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.fullscreen, vec![(w(2), false)]);
    assert!(!wm.is_fake_fullscreen(w(2)));
    wm.key_pressed(id);
    round(&mut wm);
    press(&mut wm, letter('f'), LOGO);
    assert!(wm.is_fullscreen(w(2)) && !wm.is_fake_fullscreen(w(2)));
    assert_eq!(at(&wm, 2), Rect::new(0, 0, 1920, 1080));
}

#[test]
fn a_pinned_window_floats_and_follows_every_workspace_of_its_screen() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    assert!(wm.is_pinned(w(2)) && wm.is_floating(w(2)));
    let spot = at(&wm, 2);
    press(&mut wm, KEY_0 + 3, LOGO);
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    assert_eq!(at(&wm, 2), spot);
    assert_eq!(wm.focused_window(), Some(w(2)));
    open(&mut wm, 4);
    open(&mut wm, 5);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    let (_, render) = round(&mut wm);
    assert_eq!(render.stack, None);
    assert_eq!(wm.focused_window(), Some(w(5)));
    wm.key_pressed(binding(&wm, KEY_0 + 1, LOGO));
    let (_, render) = round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert_eq!(wm.window_workspace(w(5)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(
        render
            .stack
            .is_some_and(|stack| stack.ends_with(&[w(2), w(5)]))
    );
    press(&mut wm, letter('s'), LOGO | SHIFT);
    assert!(!wm.is_pinned(w(1)) || wm.is_floating(w(1)));
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert!(!wm.is_pinned(w(1)) && !wm.is_floating(w(1)));
}

#[test]
fn mod_u_jumps_to_the_window_that_asked_for_attention_last() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, KEY_0 + 2, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, letter('u'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    wm.activation_requested(w(3), false);
    wm.activation_requested(w(2), false);
    round(&mut wm);
    press(&mut wm, letter('u'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    press(&mut wm, letter('u'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
}

#[test]
fn a_tile_that_gets_the_focus_by_a_move_or_a_retile_ends_a_maximize() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    press(&mut wm, letter('m'), LOGO);
    assert!(wm.is_maximized(w(2)));
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 2, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(!wm.is_maximized(w(2)));
    open(&mut wm, 3);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert!(wm.is_floating(w(3)));
    wm.clicked(w(1));
    press(&mut wm, letter('m'), LOGO);
    assert!(wm.is_maximized(w(1)));
    press(&mut wm, KEY_SPACE, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
    assert!(wm.is_maximized(w(1)));
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert_eq!(wm.focused_window(), Some(w(3)));
    assert!(!wm.is_floating(w(3)));
    assert!(!wm.is_maximized(w(1)));
}

#[test]
fn a_pinned_fullscreen_window_leaves_fullscreen_when_it_follows_to_another_workspace() {
    let mut wm = wm();
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 1, LOGO);
    open(&mut wm, 2);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    let spot = at(&wm, 2);
    press(&mut wm, letter('f'), LOGO);
    assert!(wm.is_fullscreen(w(2)));
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    assert!(!wm.is_fullscreen(w(2)));
    assert_eq!(wm.focused_window(), Some(w(3)));
    assert_eq!(at(&wm, 2), spot);
}

#[test]
fn pinned_windows_keep_their_stacking_when_they_follow() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    open(&mut wm, 3);
    wm.clicked(w(2));
    press(&mut wm, letter('s'), LOGO | SHIFT);
    wm.clicked(w(3));
    press(&mut wm, letter('s'), LOGO | SHIFT);
    wm.clicked(w(2));
    round(&mut wm);
    wm.key_pressed(binding(&wm, KEY_0 + 2, LOGO));
    let (_, render) = round(&mut wm);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    let stack = render.stack.unwrap_or_default();
    assert!(stack.ends_with(&[w(3), w(2)]), "{stack:?}");
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn mod_u_is_never_held_by_the_window_with_the_focus() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    wm.activation_requested(w(1), false);
    wm.activation_requested(w(2), false);
    let (_, render) = round(&mut wm);
    assert!(render.workspaces.iter().any(|view| view.urgent));
    press(&mut wm, letter('u'), LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
    let (_, render) = round(&mut wm);
    assert!(render.workspaces.iter().all(|view| !view.urgent));
}

#[test]
fn an_app_on_a_hidden_workspace_asking_to_be_maximized_moves_no_focus() {
    let mut wm = wm();
    open(&mut wm, 1);
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 3);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 2, LOGO);
    open(&mut wm, 2);
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.maximize_requested(w(3), true);
    let (manage, _) = round(&mut wm);
    assert!(wm.is_maximized(w(3)));
    assert_eq!(manage.focus, None);
    assert_eq!(wm.focused_output(), Some(o(2)));
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

fn restarted_from_note(wm: &Wm, screens: &BTreeMap<u64, Rect>, open: &BTreeSet<u8>) -> Wm {
    let note = wm.note();
    let mut next = Wm::new(wm.settings().clone());
    for (id, rect) in screens {
        add_output(&mut next, id + 100, *rect);
        next.output_identity(o(id + 100), format!("screen {id}"));
        next.output_given_name(o(id + 100), given_to(*id));
        let held = wm.outputs.get(&o(*id)).is_some_and(|output| output.held);
        next.output_held(o(id + 100), held);
        if let Some(free) = wm.outputs.get(&o(*id)).and_then(|output| output.free) {
            next.output_free(o(id + 100), free);
        }
    }
    for window in open {
        let id = WindowId(u64::from(*window) + 100);
        next.window_opened(id);
        next.window_identified(id, u64::from(*window) + 1000);
        if let Some(before) = wm.windows.get(&w(u64::from(*window))) {
            next.window_app_id(id, before.app_id.clone());
            next.window_title(id, before.title.clone());
            next.window_parent(id, before.parent.map(|parent| w(parent.0 + 100)));
        }
    }
    next.note_read(&note);
    round(&mut next);
    next
}

fn numbered(wm: &mut Wm, id: u64) {
    wm.window_opened(w(id));
    wm.window_identified(w(id), id + 1000);
    round(wm);
}

#[test]
fn a_window_that_an_older_note_has_behind_another_gets_a_place() {
    let mut before = wm();
    numbered(&mut before, 2);
    press(&mut before, KEY_SPACE, LOGO | SHIFT);
    round(&mut before);
    let note = before.note() + "window 1001 swallows\nbehind 1001 1002\n";
    let mut wm = wm();
    for id in [1, 2] {
        wm.window_opened(w(id));
        wm.window_identified(w(id), id + 1000);
    }
    wm.note_read(&note);
    round(&mut wm);
    assert_eq!(wm.broken(), None);
    for id in [1, 2] {
        assert_eq!(wm.window_workspace(w(id)), Some(1));
        assert!(wm.visible(w(id)));
        assert_eq!(wm.is_floating(w(id)), id == 2, "the note was not read");
    }
}

#[test]
fn a_restarted_window_manager_puts_every_window_back_from_the_note() {
    let mut wm = wm();
    wm.output_identity(o(1), "left".to_string());
    add_output(&mut wm, 2, RIGHT_SCREEN);
    wm.output_identity(o(2), "right".to_string());
    round(&mut wm);
    numbered(&mut wm, 1);
    numbered(&mut wm, 2);
    numbered(&mut wm, 3);
    press(&mut wm, letter('v'), LOGO);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    press(&mut wm, letter('j'), LOGO);
    press(&mut wm, KEY_0 + 2, LOGO);
    numbered(&mut wm, 4);
    numbered(&mut wm, 5);
    press(&mut wm, letter('s'), LOGO);
    press(&mut wm, letter('m'), LOGO);
    press(&mut wm, KEY_0 + 5, LOGO);
    numbered(&mut wm, 6);
    press(&mut wm, KEY_0 + 2, LOGO);
    let note = wm.note();
    let mut next = Wm::new(wm.settings().clone());
    add_output(&mut next, 7, SCREEN);
    next.output_identity(o(7), "left".to_string());
    add_output(&mut next, 8, RIGHT_SCREEN);
    next.output_identity(o(8), "right".to_string());
    for n in [6, 5, 4, 3, 2, 1] {
        next.window_opened(w(n + 10));
        next.window_identified(w(n + 10), n + 1000);
    }
    next.note_read(&note);
    round(&mut next);
    for n in 1..=6 {
        let (before, after) = (w(n), w(n + 10));
        assert_eq!(
            next.window_workspace(after),
            wm.window_workspace(before),
            "{n}"
        );
        assert_eq!(next.placement(after), wm.placement(before), "{n}");
        assert_eq!(next.is_floating(after), wm.is_floating(before), "{n}");
        assert_eq!(next.is_pinned(after), wm.is_pinned(before), "{n}");
        assert_eq!(next.is_maximized(after), wm.is_maximized(before), "{n}");
    }
    assert!(wm.is_pinned(w(3)) && wm.is_maximized(w(5)));
    assert_eq!(next.shown_workspace(o(7)), wm.shown_workspace(o(1)));
    assert_eq!(next.shown_workspace(o(8)), wm.shown_workspace(o(2)));
    assert_eq!(next.focused_output(), Some(o(8)));
    assert_eq!(
        next.focused_window().map(|id| id.0 - 10),
        wm.focused_window().map(|id| id.0)
    );
    assert_eq!(next.note(), note);
}

#[test]
fn windows_the_note_does_not_name_are_placed_as_new_and_a_bad_note_changes_nothing() {
    let mut wm = wm();
    numbered(&mut wm, 1);
    press(&mut wm, KEY_0 + 3, LOGO);
    numbered(&mut wm, 2);
    let note = wm.note();
    let mut next = Wm::new(wm.settings().clone());
    add_output(&mut next, 1, SCREEN);
    next.window_opened(w(2));
    next.window_identified(w(2), 1002);
    next.window_opened(w(9));
    next.window_identified(w(9), 1009);
    next.note_read(&note);
    round(&mut next);
    assert_eq!(next.window_workspace(w(2)), Some(3));
    assert!(next.window_workspace(w(9)).is_some());
    for bad in [
        String::new(),
        "bach-wm note 2\nworkspace 3 - -\ntree 3 1002\n".to_string(),
        note.replace("tree 3 1002", "tree 3 s 500 0 1002"),
        note.replace("workspace 3", "workspace 0"),
        format!("{note}workspace\nfloat 3 x\nhistory 3 -1\nwindow\ntree 3 s s s\n"),
    ] {
        let mut other = Wm::new(wm.settings().clone());
        add_output(&mut other, 1, SCREEN);
        other.window_opened(w(2));
        other.window_identified(w(2), 1002);
        other.note_read(&bad);
        round(&mut other);
        assert!(other.window_workspace(w(2)).is_some());
        assert_eq!(other.broken(), None);
    }
}

fn restarted_with(note: &str, screens: &[(u64, Rect, Option<&str>)], windows: &[u64]) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    let mut next = Wm::new(settings);
    for (id, rect, identity) in screens {
        add_output(&mut next, *id, *rect);
        if let Some(identity) = identity {
            next.output_identity(o(*id), (*identity).to_string());
        }
    }
    for n in windows {
        next.window_opened(w(n + 10));
        next.window_identified(w(n + 10), n + 1000);
    }
    next.note_read(note);
    next
}

#[test]
fn a_screen_without_a_name_shows_the_same_workspace_after_a_restart() {
    let mut wm = wm();
    numbered(&mut wm, 1);
    press(&mut wm, KEY_0 + 3, LOGO);
    numbered(&mut wm, 2);
    let mut next = restarted_with(&wm.note(), &[(5, SCREEN, None)], &[1, 2]);
    round(&mut next);
    assert_eq!(next.shown_workspace(o(5)), Some(3));
    assert_eq!(next.focused_window(), Some(w(12)));
    next.window_opened(w(30));
    round(&mut next);
    assert_eq!(next.window_workspace(w(30)), Some(3));
}

#[test]
fn two_screens_with_the_same_name_are_told_apart_by_where_they_stand() {
    let mut wm = wm();
    wm.output_identity(o(1), "same".to_string());
    add_output(&mut wm, 2, RIGHT_SCREEN);
    wm.output_identity(o(2), "same".to_string());
    round(&mut wm);
    numbered(&mut wm, 1);
    press(&mut wm, KEY_0 + 2, LOGO);
    numbered(&mut wm, 2);
    let mut next = restarted_with(
        &wm.note(),
        &[(5, SCREEN, Some("same")), (6, RIGHT_SCREEN, Some("same"))],
        &[1, 2],
    );
    round(&mut next);
    assert_eq!(next.shown_workspace(o(5)), Some(1));
    assert_eq!(next.shown_workspace(o(6)), Some(2));
    assert_eq!(next.placement(w(11)), wm.placement(w(1)));
    assert_eq!(next.placement(w(12)), wm.placement(w(2)));
    assert_eq!(next.focused_output(), Some(o(6)));
}

#[test]
fn what_an_app_asks_during_the_restart_wins_over_the_note() {
    let mut wm = wm();
    numbered(&mut wm, 1);
    numbered(&mut wm, 2);
    press(&mut wm, letter('f'), LOGO);
    press(&mut wm, KEY_0 + 3, LOGO);
    numbered(&mut wm, 3);
    press(&mut wm, letter('m'), LOGO);
    numbered(&mut wm, 4);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert!(wm.is_fullscreen(w(2)));
    let note = wm.note();
    let mut next = restarted_with(&note, &[(5, SCREEN, None)], &[1, 2, 3, 4]);
    next.fullscreen_requested(w(12), false);
    next.activation_requested(w(13), true);
    round(&mut next);
    assert!(!next.is_fullscreen(w(12)));
    assert_eq!(next.shown_workspace(o(5)), Some(3));
    assert_eq!(next.focused_window(), Some(w(13)));
    assert!(!next.is_maximized(w(14)));
    wm.key_pressed(binding(&wm, KEY_0 + 3, LOGO));
    wm.clicked(w(4));
    press(&mut wm, letter('m'), LOGO);
    assert!(wm.is_maximized(w(4)));
    let mut next = restarted_with(&wm.note(), &[(5, SCREEN, None)], &[1, 2, 3, 4]);
    next.maximize_requested(w(14), false);
    round(&mut next);
    assert!(!next.is_maximized(w(14)));
}

#[test]
fn a_tile_that_asks_during_the_restart_takes_the_state_from_the_one_with_the_focus() {
    for (key, held) in [(None, false), (Some('f'), true), (Some('m'), false)] {
        for asks_fullscreen in [true, false] {
            let mut wm = wm();
            numbered(&mut wm, 1);
            numbered(&mut wm, 2);
            wm.clicked(w(1));
            round(&mut wm);
            if let Some(key) = key {
                press(&mut wm, letter(key), LOGO);
            }
            assert_eq!(wm.focused_window(), Some(w(1)));
            assert_eq!(wm.is_fullscreen(w(1)), held);
            let mut next = restarted_with(&wm.note(), &[(5, SCREEN, None)], &[1, 2]);
            if asks_fullscreen {
                next.fullscreen_requested(w(12), true);
            } else {
                next.maximize_requested(w(12), true);
            }
            round(&mut next);
            if asks_fullscreen {
                wm.fullscreen_requested(w(2), true);
            } else {
                wm.maximize_requested(w(2), true);
            }
            round(&mut wm);
            let lived = |id: u64| (wm.is_fullscreen(w(id)), wm.is_maximized(w(id)));
            let restarted = |id: u64| (next.is_fullscreen(w(id)), next.is_maximized(w(id)));
            assert_eq!(restarted(11), lived(1), "{key:?} {asks_fullscreen}");
            assert_eq!(restarted(12), lived(2), "{key:?} {asks_fullscreen}");
            assert_eq!(
                next.focused_window().map(|id| id.0 - 10),
                wm.focused_window().map(|id| id.0)
            );
            if !held || asks_fullscreen {
                assert_eq!(next.focused_window(), Some(w(12)));
                assert_eq!(restarted(12), (asks_fullscreen, !asks_fullscreen));
                assert_eq!(restarted(11), (false, false));
            }
        }
    }
}

#[test]
fn a_tree_that_cannot_be_read_leaves_its_windows_to_be_placed_as_new() {
    let note = "bach-wm note 1\noutput 1 0 0\nworkspace 1 - - 0 0\nworkspace 3 - - 0 0\ntree 3 s 500 0 1002\nhistory 3 1002 1002\n";
    let mut next = restarted_with(note, &[(5, SCREEN, None)], &[2]);
    round(&mut next);
    assert_eq!(next.window_workspace(w(12)), Some(1));
    let note =
        "bach-wm note 1\noutput 3 0 0\nworkspace 3 - - 0 0\ntree 3 1002\nhistory 3 1002 1002\n";
    let mut next = restarted_with(note, &[(5, SCREEN, None)], &[2]);
    round(&mut next);
    assert_eq!(next.window_workspace(w(12)), Some(3));
    assert!(next.note().contains("history 3 1002\n"));
}

#[test]
fn a_tied_workspace_is_made_on_its_monitor_and_the_others_on_the_screen_with_the_focus() {
    let mut wm = tying(&[(3, "big"), (4, "Dell"), (9, "nobody")], false);
    wm.output_identity(o(1), "panel".to_string());
    desk(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert_eq!(wm.shown_workspace(o(2)), Some(3));
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 4, LOGO);
    assert_eq!(wm.shown_workspace(o(2)), Some(4));
    assert_eq!(wm.focused_output(), Some(o(2)));
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 9, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(9));
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 3, LOGO | SHIFT);
    assert_eq!(screens(&wm)[&3], Some(o(2)));
    assert_eq!(wm.focused_output(), Some(o(1)));
}

#[test]
fn a_screen_shows_no_empty_workspace_that_is_tied_to_another_that_is_lit() {
    let mut wm = tying(&[(1, "big"), (2, "big")], false);
    wm.output_identity(o(1), "panel".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    open(&mut wm, 1);
    desk(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(1));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
}

#[test]
fn a_tied_workspace_moved_by_hand_stays_until_it_is_moved_back() {
    let mut wm = tying(&[(3, "big")], false);
    wm.output_identity(o(1), "panel".to_string());
    desk(&mut wm, 2);
    round(&mut wm);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 1);
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    wm.output_removed(o(2));
    round(&mut wm);
    desk(&mut wm, 4);
    round(&mut wm);
    assert_eq!(screens(&wm)[&3], Some(o(1)));
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(screens(&wm)[&3], Some(o(4)));
    wm.output_given_name(o(1), "big".to_string());
    wm.output_given_name(o(4), String::new());
    round(&mut wm);
    assert_eq!(screens(&wm)[&3], Some(o(1)));
}

#[test]
fn a_tie_in_a_changed_file_moves_a_workspace_after_a_restart_unless_it_was_moved_by_hand() {
    let mut wm = tying(&[], false);
    wm.output_identity(o(1), "panel".to_string());
    dock(&mut wm, 2);
    round(&mut wm);
    for (number, id) in [(5, 5), (6, 6)] {
        press(&mut wm, KEY_0 + 1, LOGO);
        press(&mut wm, KEY_0 + number, LOGO);
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    press(&mut wm, letter('j'), LOGO | CTRL);
    let note = wm.note();
    let mut again = tying(&[(5, "Dell"), (6, "Dell")], false);
    again.output_identity(o(1), "panel".to_string());
    dock(&mut again, 2);
    for id in [5, 6] {
        again.window_opened(w(id));
        again.window_identified(w(id), id + 1000);
    }
    again.note_read(&note);
    round(&mut again);
    assert_eq!(screens(&again)[&5], Some(o(2)));
    assert_eq!(screens(&again)[&6], Some(o(1)));
}

#[test]
fn the_key_goes_back_to_the_last_workspace_and_again_to_the_first() {
    let mut wm = wm();
    press(&mut wm, KEY_TAB, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 7, LOGO);
    press(&mut wm, KEY_0 + 7, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(7));
    press(&mut wm, KEY_TAB, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    press(&mut wm, KEY_TAB, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(7));
    add_output(&mut wm, 2, RIGHT_SCREEN);
    round(&mut wm);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    assert_eq!(wm.focused_output(), Some(o(2)));
    press(&mut wm, KEY_TAB, LOGO);
    assert_eq!(wm.focused_output(), Some(o(1)));
    assert_eq!(wm.shown_workspace(o(1)), Some(7));
}

#[test]
fn back_and_forth_makes_a_workspace_s_own_key_go_back() {
    let mut wm = tying(&[], true);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    for id in [1, 2] {
        press(&mut wm, KEY_0 + u32::try_from(id).unwrap(), LOGO);
        numbered(&mut wm, id);
    }
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    let mut again = restarted_with(&wm.note(), &[(1, SCREEN, None)], &[1, 2]);
    round(&mut again);
    assert_eq!(again.shown_workspace(o(1)), Some(1));
    press(&mut again, KEY_TAB, LOGO);
    assert_eq!(again.shown_workspace(o(1)), Some(2));
}

#[test]
fn a_tied_workspace_leaves_a_held_screen_only_when_it_is_lit_again_or_gone() {
    for goes in [false, true] {
        let mut wm = tying(&[(3, "big")], false);
        wm.output_identity(o(1), "panel".to_string());
        round(&mut wm);
        press(&mut wm, KEY_0 + 3, LOGO);
        open(&mut wm, 1);
        wm.output_held(o(1), true);
        desk(&mut wm, 2);
        for _ in 0..2 {
            round(&mut wm);
            assert_eq!(screens(&wm)[&3], Some(o(1)));
            assert_eq!(wm.shown_workspace(o(1)), Some(3));
        }
        if goes {
            wm.output_removed(o(1));
        } else {
            wm.output_held(o(1), false);
        }
        round(&mut wm);
        assert_eq!(screens(&wm)[&3], Some(o(2)));
        assert_eq!(wm.shown_workspace(o(2)), Some(3));
        assert_eq!(wm.focused_window(), Some(w(1)));
    }
}

#[test]
fn a_screen_shows_no_workspace_when_every_number_is_tied_to_another() {
    let all: Vec<(u32, &str)> = (1..=MAX_WORKSPACE).map(|number| (number, "big")).collect();
    let mut wm = tying(&all, false);
    wm.output_identity(o(1), "panel".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    open(&mut wm, 1);
    desk(&mut wm, 2);
    round(&mut wm);
    let now = screens(&wm);
    assert_eq!(now, BTreeMap::from([(1, Some(o(2)))]));
    for _ in 0..3 {
        round(&mut wm);
        assert_eq!(screens(&wm), now);
        assert_eq!(wm.shown_workspace(o(1)), None);
        assert_eq!(wm.shown_workspace(o(2)), Some(1));
        assert_eq!(wm.broken(), None);
    }
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.shown_workspace(o(2)), Some(5));
    press(&mut wm, letter('j'), LOGO);
    assert_eq!(wm.focused_output(), Some(o(2)));
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert!(wm.placement(w(2)).is_some());
    press(&mut wm, letter('j'), LOGO | SHIFT);
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
    let moved = screens(&wm);
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(screens(&wm), moved);
    assert_eq!(wm.broken(), None);
}

#[test]
fn a_held_screen_that_shows_no_workspace_gets_one_only_when_it_is_lit() {
    let all: Vec<(u32, &str)> = (1..=MAX_WORKSPACE).map(|number| (number, "big")).collect();
    let mut wm = tying(&all, false);
    wm.output_identity(o(1), "panel".to_string());
    desk(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), None);
    assert_eq!(wm.focused_output(), Some(o(2)));
    open(&mut wm, 1);
    wm.output_held(o(1), true);
    wm.output_given_name(o(2), String::new());
    for _ in 0..2 {
        round(&mut wm);
        assert_eq!(wm.shown_workspace(o(1)), None);
    }
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.focused_output(), Some(o(2)));
    wm.output_held(o(1), false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    assert_eq!(wm.broken(), None);
}

#[test]
fn a_tied_workspace_brought_back_by_hand_to_any_monitor_of_that_name_is_no_longer_moved_by_hand() {
    let mut wm = tying(&[(3, "big")], false);
    wm.output_identity(o(1), "panel".to_string());
    monitor(&mut wm, 2, "big");
    monitor(&mut wm, 3, "big");
    round(&mut wm);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 1);
    assert_eq!(screens(&wm)[&3], Some(o(2)));
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(screens(&wm)[&3], Some(o(1)));
    wm.output_removed(o(2));
    round(&mut wm);
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(screens(&wm)[&3], Some(o(3)));
    monitor(&mut wm, 2, "big");
    round(&mut wm);
    assert_eq!(screens(&wm)[&3], Some(o(3)));
    press(&mut wm, letter('j'), LOGO | CTRL);
    assert_eq!(screens(&wm)[&3], Some(o(2)));
    press(&mut wm, KEY_SEMICOLON, LOGO | CTRL);
    assert_eq!(screens(&wm)[&3], Some(o(3)));
    wm.output_given_name(o(3), String::new());
    round(&mut wm);
    assert_eq!(screens(&wm)[&3], Some(o(2)));
}

#[test]
fn a_new_tie_leaves_a_workspace_on_a_monitor_of_that_name_that_is_not_its_home() {
    let mut wm = tying(&[], false);
    wm.output_identity(o(1), "panel".to_string());
    monitor(&mut wm, 3, "");
    monitor(&mut wm, 4, "");
    round(&mut wm);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    press(&mut wm, KEY_0 + 5, LOGO);
    numbered(&mut wm, 1);
    assert_eq!(screens(&wm)[&5], Some(o(4)));
    wm.output_removed(o(1));
    wm.output_removed(o(4));
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(3)));
    let mut again = tying(&[(5, "big")], false);
    again.output_removed(o(1));
    monitor(&mut again, 2, "big");
    monitor(&mut again, 3, "big");
    again.window_opened(w(1));
    again.window_identified(w(1), 1001);
    again.note_read(&wm.note());
    round(&mut again);
    assert_eq!(screens(&again)[&5], Some(o(3)));
}

#[test]
fn a_guest_on_a_held_screen_goes_to_its_tie_and_not_to_its_old_home() {
    let mut wm = tying(&[(5, "big")], false);
    wm.output_identity(o(1), "panel".to_string());
    monitor(&mut wm, 2, "");
    round(&mut wm);
    press(&mut wm, KEY_SEMICOLON, LOGO);
    press(&mut wm, KEY_0 + 5, LOGO);
    open(&mut wm, 1);
    assert_eq!(screens(&wm)[&5], Some(o(2)));
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(1)));
    wm.output_held(o(1), true);
    monitor(&mut wm, 2, "");
    monitor(&mut wm, 3, "big");
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(3)));
    assert_eq!(wm.shown_workspace(o(1)), None);
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(screens(&wm)[&1], Some(o(2)));
    assert_eq!(wm.focused_output(), Some(o(2)));
    wm.output_held(o(1), false);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
}

#[test]
fn a_held_screen_that_loses_a_guest_shows_its_own_workspace_again() {
    let mut wm = tying(&[(5, "big")], false);
    wm.output_identity(o(1), "panel".to_string());
    open(&mut wm, 1);
    press(&mut wm, KEY_0 + 5, LOGO);
    open(&mut wm, 2);
    monitor(&mut wm, 2, "big");
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(2)));
    wm.output_removed(o(2));
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
    wm.output_held(o(1), true);
    monitor(&mut wm, 2, "big");
    round(&mut wm);
    assert_eq!(screens(&wm)[&5], Some(o(2)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn a_pinned_window_stays_in_sight_when_its_screen_runs_out_of_workspaces_and_goes_back_later() {
    let all: Vec<(u32, &str)> = (1..=MAX_WORKSPACE).map(|number| (number, "big")).collect();
    let mut wm = tying(&all, false);
    wm.output_identity(o(1), "panel".to_string());
    monitor(&mut wm, 2, "");
    round(&mut wm);
    open(&mut wm, 1);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    assert!(wm.is_pinned(w(1)));
    press(&mut wm, KEY_SEMICOLON, LOGO);
    open(&mut wm, 2);
    assert_eq!(wm.window_workspace(w(2)), Some(2));
    wm.output_given_name(o(2), "big".to_string());
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), None);
    assert_eq!(wm.shown_workspace(o(2)), Some(2));
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert!(wm.placement(w(1)).is_some());
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.output_given_name(o(2), String::new());
    round(&mut wm);
    let back = wm.shown_workspace(o(1));
    assert!(back.is_some());
    assert_eq!(wm.window_workspace(w(1)), back);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_bar_that_asks_for_the_workspace_in_view_twice_stays_there() {
    let mut wm = tying(&[], true);
    for (number, id) in [(1, 1), (3, 3)] {
        press(&mut wm, KEY_0 + number, LOGO);
        open(&mut wm, id);
    }
    for _ in 0..2 {
        wm.workspace_requested(3);
        round(&mut wm);
        assert_eq!(wm.shown_workspace(o(1)), Some(3));
    }
    wm.workspace_requested(1);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    press(&mut wm, KEY_0 + 1, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    wm.workspace_requested(MAX_WORKSPACE + 1);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
}

#[test]
fn the_way_back_works_while_no_screen_is_lit() {
    for presses in [1u32, 2, 3] {
        let mut wm = wm();
        wm.output_identity(o(1), "panel".to_string());
        for (number, id) in [(1, 1), (2, 2)] {
            press(&mut wm, KEY_0 + number, LOGO);
            open(&mut wm, id);
        }
        wm.output_removed(o(1));
        round(&mut wm);
        for _ in 0..presses {
            press(&mut wm, KEY_TAB, LOGO);
        }
        add_output(&mut wm, 5, SCREEN);
        round(&mut wm);
        let shows = if presses % 2 == 0 { 2 } else { 1 };
        assert_eq!(wm.shown_workspace(o(5)), Some(shows), "{presses}");
    }
}

#[test]
fn a_screen_shows_a_number_tied_to_it_before_one_it_only_had_before_the_reboot() {
    let mut wm = tying(&[(5, "Dell")], false);
    wm.homes_read("bach-wm homes 1\nhome 2 Dell\nhome 5 panel\n");
    wm.output_identity(o(1), "panel".to_string());
    dock(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(5));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    press(&mut wm, KEY_0 + 2, LOGO);
    assert_eq!(wm.shown_workspace(o(2)), Some(2));
}

fn after_a_reboot(homes: &str) -> Wm {
    let mut wm = wm();
    wm.homes_read(homes);
    wm.output_identity(o(1), "panel".to_string());
    wm
}

#[test]
fn after_a_reboot_each_workspace_is_made_on_the_monitor_it_was_on() {
    let mut before = on_a_dock();
    for id in [1, 2, 5, 6] {
        before.window_closed(w(id));
    }
    press(&mut before, KEY_0 + 1, LOGO);
    let homes = homes_joined("", "", &before.homes_changed()).unwrap();
    assert_eq!(
        homes,
        "bach-wm homes 1\nhome 1 panel\nhome 2 Dell\nhome 5 Dell\nhome 6 Dell\n"
    );
    let mut wm = after_a_reboot(&homes);
    dock(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    assert_eq!(wm.shown_workspace(o(2)), Some(2));
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.shown_workspace(o(2)), Some(5));
    assert_eq!(wm.focused_output(), Some(o(2)));
    press(&mut wm, KEY_0 + 2, LOGO);
    press(&mut wm, KEY_0 + 1, LOGO);
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
    let now = homes_joined(&homes, "", &wm.homes_changed());
    assert_eq!(now, Some(homes.replace("5 Dell", "5 panel")));
}

#[test]
fn after_a_reboot_without_the_dock_a_workspace_goes_home_when_it_is_plugged_in() {
    let mut wm = after_a_reboot("bach-wm homes 1\nhome 1 panel\nhome 5 Dell\n");
    round(&mut wm);
    press(&mut wm, KEY_0 + 5, LOGO);
    open(&mut wm, 1);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
    dock(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(5));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn the_note_and_a_tie_win_over_what_was_known_before_a_reboot() {
    let mut wm = tying(&[(5, "panel")], false);
    wm.homes_read("bach-wm homes 1\nhome 5 Dell\nhome 6 Dell\n");
    wm.output_identity(o(1), "panel".to_string());
    dock(&mut wm, 2);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(2)), Some(6));
    press(&mut wm, KEY_0 + 5, LOGO);
    assert_eq!(wm.shown_workspace(o(1)), Some(5));
    let homes = "bach-wm homes 1\nhome 5 Dell\nhome 6 Dell\n";
    let mut wm = after_a_reboot(homes);
    dock(&mut wm, 2);
    wm.note_read("bach-wm note 1\nworkspace 6 - - 0 0 panel\nhome 6 panel\noutput 6 0 0 panel\n");
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(6));
    assert_eq!(wm.shown_workspace(o(2)), Some(1));
    let now = homes_joined(homes, "", &wm.homes_changed()).unwrap();
    assert_eq!(
        now,
        "bach-wm homes 1\nhome 1 Dell\nhome 5 Dell\nhome 6 panel\n"
    );
}

#[test]
fn a_homes_file_that_cannot_be_read_says_nothing() {
    let long = format!("bach-wm homes 1\nhome 5 {}\n", "m".repeat(129));
    let big = format!("bach-wm homes 1\nhome 5 Dell\n{}", "#\n".repeat(HOMES_MOST));
    for text in [
        "",
        "home 5 Dell\n",
        "bach-wm homes 2\nhome 5 Dell\n",
        "bach-wm homes 1\nhome 0 Dell\nhome 257 Dell\nhome five Dell\nhome 5\nhome 5 \n5 Dell\n",
        "bach-wm homes 1\nhome 5 De\u{7}ll\n",
        long.as_str(),
        big.as_str(),
    ] {
        let mut wm = wm();
        let ours = text.is_empty() || (text.starts_with("bach-wm homes 1\n") && text != big);
        assert_eq!(wm.homes_read(text), ours, "{text:.60}");
        assert!(wm.known.kept().is_empty(), "{text:.60}");
        assert_eq!(wm.homes_changed(), "", "{text:.60}");
    }
}

#[test]
fn changed_settings_count_for_the_windows_that_are_open() {
    let mut wm = with_border(2);
    open(&mut wm, 1);
    open(&mut wm, 2);
    let mut settings = wm.settings().clone();
    settings.gaps_outer = 0;
    settings.gaps_inner = 0;
    settings.look.border.focused = Shade::plain(0xffff_0000);
    assert!(wm.settings_changed(settings.clone()).is_empty());
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.sizes, vec![(w(1), 956, 1076), (w(2), 956, 1076)]);
    assert!(manage.keys.is_empty() && manage.buttons.is_empty());
    let border = settings.look.border;
    assert_eq!(render.borders, vec![(w(1), border), (w(2), border)]);
    settings.layout = Layout::Master;
    settings.gaps_inner = 10;
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    assert!(render.borders.is_empty());
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_layout_chosen_by_hand_stays_when_the_settings_name_another() {
    let mut wm = wm();
    open(&mut wm, 1);
    open(&mut wm, 2);
    open(&mut wm, 3);
    press(&mut wm, letter('e'), LOGO);
    let before = at(&wm, 1);
    let mut settings = wm.settings().clone();
    settings.layout = Layout::Master;
    wm.settings_changed(settings);
    round(&mut wm);
    assert_eq!(wm.layout_of(1), Layout::Dwindle);
    assert_eq!(wm.layout_of(2), Layout::Master);
    assert_eq!(at(&wm, 1), before);
}

#[test]
fn changed_keys_are_enabled_anew_and_a_mode_that_is_gone_is_left() {
    let mut wm = wm();
    round(&mut wm);
    press(&mut wm, letter('r'), LOGO);
    assert_eq!(wm.mode(), "resize");
    let mut settings = wm.settings().clone();
    settings.bindings.unbind("resize", keys::KEY_ESCAPE, 0);
    assert!(wm.settings_changed(settings.clone()).is_empty());
    let (manage, _) = round(&mut wm);
    assert_eq!(wm.mode(), "resize");
    let resize = settings.bindings.of_mode("resize").count();
    assert_eq!(manage.keys.len(), resize);
    assert!(manage.keys.iter().all(|(_, on)| *on));
    assert_eq!(manage.buttons, vec![(0, true), (1, true)]);
    settings.bindings = Bindings::buttons_only(LOGO);
    assert_eq!(
        wm.settings_changed(settings),
        vec![Order::Mode(keys::DEFAULT_MODE.to_string())]
    );
    let (manage, _) = round(&mut wm);
    assert_eq!(wm.mode(), keys::DEFAULT_MODE);
    assert!(manage.keys.is_empty());
}

#[test]
fn a_tie_added_later_moves_the_workspace_that_was_not_moved_by_hand() {
    let mut wm = tying(&[], false);
    monitor(&mut wm, 2, "big");
    round(&mut wm);
    press(&mut wm, KEY_0 + 3, LOGO);
    open(&mut wm, 1);
    assert_eq!(
        wm.workspaces.get(&3).and_then(|kept| kept.output),
        Some(o(1))
    );
    let mut settings = wm.settings().clone();
    settings.ties.insert(3, "big".to_string());
    wm.settings_changed(settings);
    round(&mut wm);
    assert_eq!(
        wm.workspaces.get(&3).and_then(|kept| kept.output),
        Some(o(2))
    );
    assert_eq!(wm.broken(), None);
}

fn ruled(rules: Vec<(&str, Wanted)>) -> Wm {
    let mut wm = wm();
    let mut settings = wm.settings().clone();
    settings.rules = rules
        .into_iter()
        .map(|(app_id, wanted)| Rule {
            matches: vec![Match {
                app_id: Some(app_id.to_string()),
                ..Match::default()
            }],
            wanted,
            ..Rule::default()
        })
        .collect();
    wm.settings_changed(settings);
    round(&mut wm);
    wm
}

fn open_app(wm: &mut Wm, id: u64, app_id: &str) -> (Manage, Render) {
    wm.window_opened(w(id));
    wm.window_app_id(w(id), Some(app_id.to_string()));
    round(wm)
}

#[test]
fn a_rule_floats_a_window_with_its_size_and_its_position_from_the_first_round() {
    let mut wm = ruled(vec![(
        "calc",
        Wanted {
            float: Some(true),
            size: Some((Length::Units(400), Length::Percent(50))),
            position: Some((Edge::End(20), Edge::Start(10))),
            ..Wanted::default()
        },
    )]);
    wm.output_free(o(1), Rect::new(0, 30, 1920, 1050));
    open_app(&mut wm, 1, "other");
    assert!(!wm.is_floating(w(1)));
    let (manage, render) = open_app(&mut wm, 2, "calc");
    assert!(wm.is_floating(w(2)));
    assert_eq!(manage.sizes, vec![(w(2), 400, 525)]);
    assert_eq!(render.positions, vec![(w(2), 1500, 40)]);
    assert_eq!(wm.focused_window(), Some(w(2)));
}

#[test]
fn a_rule_may_place_a_window_that_chooses_its_own_size() {
    let corner = Wanted {
        float: Some(true),
        position: Some((Edge::End(0), Edge::End(0))),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("pip", corner)]);
    wm.window_opened(w(1));
    wm.window_app_id(w(1), Some("pip".to_string()));
    let manage = wm.manage();
    assert_eq!(manage.sizes, Vec::new());
    wm.window_dimensions(w(1), 320, 180);
    let render = wm.render();
    assert_eq!(render.positions, vec![(w(1), 1600, 900)]);
}

#[test]
fn a_rule_keeps_a_dialog_tiled_and_later_hints_do_not_float_it() {
    let tiled = Wanted {
        float: Some(false),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("calc", tiled)]);
    open_app(&mut wm, 1, "calc");
    wm.window_hint(w(1), (300, 300), (300, 300));
    round(&mut wm);
    assert!(!wm.is_floating(w(1)));
}

#[test]
fn a_rule_opens_a_window_on_another_workspace_and_takes_the_person_along() {
    let third = Wanted {
        place: Some(Place::Workspace(3)),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("chat", third)]);
    open_app(&mut wm, 1, "other");
    open_app(&mut wm, 2, "chat");
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    assert_eq!(wm.focused_window(), Some(w(2)));
    press(&mut wm, KEY_TAB, LOGO);
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_window_that_may_not_take_the_focus_opens_out_of_sight_or_beside_the_focus() {
    let quiet = Wanted {
        place: Some(Place::Workspace(3)),
        focus: Some(false),
        ..Wanted::default()
    };
    let here = Wanted {
        focus: Some(false),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("chat", quiet), ("log", here)]);
    open_app(&mut wm, 1, "log");
    assert_eq!(wm.focused_window(), Some(w(1)));
    open_app(&mut wm, 2, "other");
    wm.window_opened(w(3));
    wm.activation_requested(w(3), true);
    open_app(&mut wm, 3, "chat");
    assert_eq!(wm.window_workspace(w(3)), Some(3));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    open_app(&mut wm, 4, "log");
    assert_eq!(wm.focused_window(), Some(w(2)));
    wm.window_closed(w(2));
    round(&mut wm);
    assert_eq!(wm.focused_window(), Some(w(4)));
    press(&mut wm, KEY_0 + 3, LOGO);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_window_that_may_not_take_the_focus_leaves_a_maximized_one_as_it_is() {
    let quiet = Wanted {
        focus: Some(false),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("log", quiet)]);
    open_app(&mut wm, 1, "other");
    press(&mut wm, letter('m'), LOGO);
    open_app(&mut wm, 2, "log");
    assert!(wm.is_maximized(w(1)));
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn a_rule_opens_a_window_on_a_monitor_by_either_of_its_names_while_it_is_there() {
    let on = |name: &str, focus| Wanted {
        place: Some(Place::Monitor(name.to_string())),
        focus,
        fullscreen: Some(true),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![
        ("film", on("big", Some(false))),
        ("game", on("Dell U2720Q", None)),
        ("lost", on("away", None)),
    ]);
    add_output(&mut wm, 2, RIGHT_SCREEN);
    wm.output_identity(o(2), "Dell U2720Q".to_string());
    wm.output_given_name(o(2), "big".to_string());
    round(&mut wm);
    open_app(&mut wm, 1, "other");
    open_app(&mut wm, 2, "film");
    assert_eq!(wm.placement(w(2)), Some(RIGHT_SCREEN));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(wm.focused_output(), Some(o(1)));
    open_app(&mut wm, 3, "lost");
    assert_eq!(wm.placement(w(3)), Some(SCREEN));
    open_app(&mut wm, 4, "game");
    assert_eq!(wm.placement(w(4)), Some(RIGHT_SCREEN));
    assert_eq!(wm.focused_output(), Some(o(2)));
}

#[test]
fn a_dialog_stays_with_its_parent_whatever_a_rule_says_about_the_place() {
    let third = Wanted {
        place: Some(Place::Workspace(3)),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("chat", third)]);
    open_app(&mut wm, 1, "chat");
    press(&mut wm, KEY_0 + 5, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.window_opened(w(2));
    wm.window_parent(w(2), Some(w(1)));
    open_app(&mut wm, 2, "chat");
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn a_rule_can_refuse_the_whole_screen_and_ask_for_a_maximized_window() {
    let no = Wanted {
        fullscreen: Some(false),
        maximize: Some(true),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("game", no)]);
    wm.window_opened(w(1));
    wm.fullscreen_requested(w(1), true);
    let (manage, _) = open_app(&mut wm, 1, "game");
    assert!(!wm.is_fullscreen(w(1)));
    assert_eq!(manage.maximized, vec![(w(1), true)]);
    wm.fullscreen_requested(w(1), true);
    round(&mut wm);
    assert!(wm.is_fullscreen(w(1)));
}

#[test]
fn a_pinned_window_opens_on_the_workspace_its_screen_shows() {
    let pin = Wanted {
        pin: Some(true),
        float: Some(false),
        size: Some((Length::Units(320), Length::Units(180))),
        place: Some(Place::Workspace(3)),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("pip", pin)]);
    open_app(&mut wm, 1, "other");
    open_app(&mut wm, 2, "pip");
    assert!(wm.is_pinned(w(2)) && wm.is_floating(w(2)));
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    assert!(!wm.workspace_numbers().contains(&3));
    press(&mut wm, KEY_0 + 4, LOGO);
    assert_eq!(wm.window_workspace(w(2)), Some(4));
}

#[test]
fn new_rules_count_for_the_next_window_and_never_move_an_open_one() {
    let mut wm = ruled(Vec::new());
    open_app(&mut wm, 1, "chat");
    let mut settings = wm.settings().clone();
    settings.rules = vec![Rule {
        wanted: Wanted {
            float: Some(true),
            place: Some(Place::Workspace(3)),
            ..Wanted::default()
        },
        ..Rule::default()
    }];
    wm.settings_changed(settings);
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    assert!(!wm.is_floating(w(1)));
    open_app(&mut wm, 2, "chat");
    assert_eq!(wm.window_workspace(w(2)), Some(3));
}

#[test]
fn a_restart_applies_the_rules_only_to_windows_the_note_does_not_know() {
    let third = Wanted {
        place: Some(Place::Workspace(3)),
        float: Some(true),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("chat", third)]);
    wm.window_opened(w(1));
    wm.window_identified(w(1), 1001);
    open_app(&mut wm, 1, "chat");
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, KEY_0 + 5, LOGO | SHIFT);
    let note = wm.note();
    let mut again = Wm::new(wm.settings().clone());
    add_output(&mut again, 1, SCREEN);
    again.note_read(&note);
    for (id, number) in [(1, 1001), (2, 1002)] {
        again.window_opened(w(id));
        again.window_app_id(w(id), Some("chat".to_string()));
        again.window_identified(w(id), number);
    }
    round(&mut again);
    assert_eq!(again.window_workspace(w(1)), Some(5));
    assert!(!again.is_floating(w(1)));
    assert_eq!(again.window_workspace(w(2)), Some(3));
    assert!(again.is_floating(w(2)));
}

#[test]
fn a_window_that_opened_out_of_sight_gets_its_size_and_position_once_its_workspace_is_shown() {
    let quiet = Wanted {
        float: Some(true),
        size: Some((Length::Units(400), Length::Units(300))),
        position: Some((Edge::Middle, Edge::End(0))),
        place: Some(Place::Workspace(3)),
        focus: Some(false),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("chat", quiet)]);
    let (manage, _) = open_app(&mut wm, 1, "chat");
    assert_eq!(manage.sizes, Vec::new());
    wm.key_pressed(binding(&wm, KEY_0 + 3, LOGO));
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.sizes, vec![(w(1), 400, 300)]);
    assert_eq!(render.positions, vec![(w(1), 760, 780)]);
}

fn dialog(wm: &mut Wm, id: u64, parent: u64, app_id: &str) -> (Manage, Render) {
    wm.window_opened(w(id));
    wm.window_parent(w(id), Some(w(parent)));
    open_app(wm, id, app_id)
}

fn sized(width: i32, height: i32, position: Option<(Edge, Edge)>) -> Wanted {
    Wanted {
        float: Some(true),
        size: Some((Length::Units(width), Length::Units(height))),
        position,
        ..Wanted::default()
    }
}

#[test]
fn a_float_that_may_not_take_the_focus_lies_under_the_one_with_it_and_a_dialog_over_its_parent() {
    let quiet = |wanted: Wanted| Wanted {
        focus: Some(false),
        ..wanted
    };
    let float = sized(400, 300, None);
    let mut wm = ruled(vec![
        ("loud", float.clone()),
        ("log", quiet(float.clone())),
        ("ask", quiet(float)),
    ]);
    open_app(&mut wm, 1, "loud");
    open_app(&mut wm, 2, "loud");
    let (_, render) = open_app(&mut wm, 3, "log");
    assert_eq!(render.stack, Some(vec![w(1), w(3), w(2)]));
    assert_eq!(wm.focused_window(), Some(w(2)));
    let (_, render) = dialog(&mut wm, 4, 2, "ask");
    assert_eq!(render.stack, Some(vec![w(1), w(3), w(2), w(4)]));
    assert_eq!(wm.focused_window(), Some(w(2)));
    let (_, render) = dialog(&mut wm, 5, 1, "ask");
    assert_eq!(render.stack, Some(vec![w(1), w(3), w(5), w(2), w(4)]));
}

#[test]
fn a_pinned_dialog_waits_with_its_parent_until_the_person_goes_there() {
    let pin = Wanted {
        pin: Some(true),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("ask", pin)]);
    monitor(&mut wm, 2, "big");
    for id in 1..=2 {
        wm.window_opened(w(id));
        wm.window_identified(w(id), 1000 + id);
        if id == 1 {
            open_app(&mut wm, 1, "other");
            press(&mut wm, KEY_0 + 5, LOGO | SHIFT);
        }
    }
    dialog(&mut wm, 2, 1, "ask");
    assert_eq!(wm.window_workspace(w(2)), Some(5));
    assert!(!wm.is_pinned(w(2)));
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
    let mut again = Wm::new(wm.settings().clone());
    add_output(&mut again, 1, SCREEN);
    again.note_read(&wm.note());
    for id in 1..=2 {
        again.window_opened(w(id));
        again.window_identified(w(id), 1000 + id);
    }
    again.window_parent(w(2), Some(w(1)));
    round(&mut again);
    for wm in [&mut wm, &mut again] {
        assert_eq!(wm.window_workspace(w(1)), Some(5));
        assert_eq!(wm.window_workspace(w(2)), Some(5));
        press(wm, KEY_0 + 5, LOGO);
        assert!(wm.is_pinned(w(2)));
        press(wm, KEY_0 + 1, LOGO);
        assert_eq!(wm.window_workspace(w(2)), Some(1));
        assert_eq!(wm.broken(), None);
    }
}

#[test]
fn a_dialog_goes_with_a_parent_that_opens_in_the_same_round_whichever_came_first() {
    let quiet = Wanted {
        place: Some(Place::Workspace(3)),
        focus: Some(false),
        ..Wanted::default()
    };
    for (child, parent) in [(1, 2), (2, 1)] {
        let mut wm = ruled(vec![("chat", quiet.clone())]);
        wm.window_opened(w(1));
        wm.window_opened(w(2));
        wm.window_app_id(w(parent), Some("chat".to_string()));
        dialog(&mut wm, child, parent, "ask");
        assert_eq!(wm.window_workspace(w(parent)), Some(3));
        assert_eq!(wm.window_workspace(w(child)), Some(3));
    }
    let mut wm = ruled(Vec::new());
    for id in 1..=3 {
        wm.window_opened(w(id));
        wm.window_parent(w(id), Some(w(id % 3 + 1)));
    }
    round(&mut wm);
    round(&mut wm);
    assert_eq!(wm.window_workspace(w(3)), Some(1));
    assert_eq!(wm.broken(), None);
}

#[test]
fn a_dialog_stands_over_a_parent_that_gets_its_own_place_in_the_same_round() {
    let corner = Some((Edge::Start(0), Edge::Start(0)));
    for (child, parent) in [(1, 2), (2, 1)] {
        let mut wm = ruled(vec![
            ("main", sized(400, 300, corner)),
            (
                "own",
                Wanted {
                    size: None,
                    ..sized(1, 1, corner)
                },
            ),
            ("ask", sized(200, 100, None)),
        ]);
        let mut settings = wm.settings().clone();
        settings.look.border.width = 0;
        wm.settings_changed(settings);
        wm.window_opened(w(1));
        wm.window_opened(w(2));
        wm.window_app_id(w(parent), Some("main".to_string()));
        dialog(&mut wm, child, parent, "ask");
        assert_eq!(wm.placement(w(child)), Some(Rect::new(100, 100, 200, 100)));
        let (child, parent) = (child + 2, parent + 2);
        wm.window_opened(w(child));
        wm.window_parent(w(child), Some(w(parent)));
        wm.window_app_id(w(child), Some("ask".to_string()));
        wm.window_opened(w(parent));
        wm.window_parent(w(child), Some(w(parent)));
        wm.window_app_id(w(parent), Some("own".to_string()));
        assert!(wm.manage().sizes.contains(&(w(child), 200, 100)));
        wm.render();
        wm.manage();
        wm.window_dimensions(w(parent), 600, 500);
        wm.render();
        assert_eq!(wm.placement(w(parent)), Some(Rect::new(0, 0, 600, 500)));
        assert_eq!(wm.placement(w(child)), Some(Rect::new(200, 200, 200, 100)));
        wm.output_free(o(1), Rect::new(0, 0, 1000, 800));
        round(&mut wm);
        assert_eq!(wm.placement(w(child)), Some(Rect::new(200, 200, 200, 100)));
    }
}

#[test]
fn a_size_and_a_position_are_only_for_a_window_that_opens_floating() {
    let mut corner = sized(400, 300, Some((Edge::End(0), Edge::End(0))));
    corner.float = None;
    let mut wm = ruled(vec![("chat", corner)]);
    open_app(&mut wm, 1, "other");
    open_app(&mut wm, 2, "chat");
    assert!(!wm.is_floating(w(2)));
    let tile = wm.placement(w(2)).unwrap();
    wm.window_dimensions(w(2), tile.width, tile.height);
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    assert!(wm.is_floating(w(2)));
    let at = wm.placement(w(2)).unwrap();
    assert_eq!((at.width, at.height), (tile.width, tile.height));
}

#[test]
fn a_size_and_a_position_that_still_wait_for_their_workspace_survive_a_restart() {
    let hidden = Wanted {
        place: Some(Place::Workspace(3)),
        focus: Some(false),
        ..sized(400, 300, Some((Edge::Middle, Edge::End(0))))
    };
    let mut wm = ruled(vec![("chat", hidden)]);
    wm.window_opened(w(1));
    wm.window_identified(w(1), 1001);
    open_app(&mut wm, 1, "chat");
    let mut again = Wm::new(Settings::i3(vec!["foot".to_string()]));
    add_output(&mut again, 1, SCREEN);
    again.note_read(&wm.note());
    again.window_opened(w(1));
    again.window_identified(w(1), 1001);
    round(&mut again);
    again.key_pressed(binding(&again, KEY_0 + 3, LOGO));
    let (manage, render) = round(&mut again);
    assert_eq!(manage.sizes, vec![(w(1), 400, 300)]);
    assert_eq!(render.positions, vec![(w(1), 760, 778)]);
}

#[test]
fn a_pinned_window_that_opens_while_no_screen_is_there_is_in_sight_when_one_comes() {
    let pin = Wanted {
        pin: Some(true),
        focus: Some(false),
        place: Some(Place::Workspace(3)),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("pip", pin.clone())]);
    open_app(&mut wm, 1, "other");
    wm.output_removed(o(1));
    round(&mut wm);
    open_app(&mut wm, 2, "pip");
    let mut fresh = Wm::new(wm.settings().clone());
    fresh.window_opened(w(1));
    round(&mut fresh);
    open_app(&mut fresh, 2, "pip");
    for wm in [&mut wm, &mut fresh] {
        add_output(wm, 2, SCREEN);
        round(wm);
        assert_eq!(wm.shown_workspace(o(2)), Some(1));
        assert_eq!(wm.window_workspace(w(2)), Some(1));
        assert_eq!(wm.focused_window(), Some(w(1)));
        press(wm, KEY_0 + 2, LOGO);
        assert_eq!(wm.window_workspace(w(2)), Some(2));
        assert_eq!(wm.broken(), None);
    }
}

#[test]
fn a_dialog_stands_over_a_covering_parent_as_it_is_seen() {
    let corner = Some((Edge::Start(0), Edge::Start(0)));
    let big = Wanted {
        maximize: Some(true),
        ..sized(400, 300, corner)
    };
    let whole = Wanted {
        fullscreen: Some(true),
        ..sized(400, 300, corner)
    };
    for wanted in [big, whole] {
        for together in [true, false] {
            let ask = sized(200, 100, None);
            let mut wm = ruled(vec![("main", wanted.clone()), ("ask", ask)]);
            wm.window_opened(w(1));
            wm.window_app_id(w(1), Some("main".to_string()));
            if !together {
                round(&mut wm);
            }
            dialog(&mut wm, 2, 1, "ask");
            assert_eq!(wm.placement(w(2)), Some(Rect::new(860, 490, 200, 100)));
        }
    }
}

#[test]
fn a_dialog_that_is_pinned_in_sight_goes_along_when_the_same_round_changes_the_workspace() {
    let pin = Wanted {
        pin: Some(true),
        ..Wanted::default()
    };
    let third = Wanted {
        place: Some(Place::Workspace(3)),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("pip", pin), ("chat", third)]);
    open_app(&mut wm, 1, "pip");
    wm.window_opened(w(2));
    wm.window_parent(w(2), Some(w(1)));
    wm.window_app_id(w(2), Some("pip".to_string()));
    open_app(&mut wm, 3, "chat");
    assert_eq!(wm.shown_workspace(o(1)), Some(3));
    assert_eq!(wm.window_workspace(w(1)), Some(3));
    assert_eq!(wm.window_workspace(w(2)), Some(3));
    assert!(wm.is_pinned(w(2)));
}

#[test]
fn a_dialog_is_drawn_over_its_parent_whether_that_is_pinned_or_raised() {
    let float = sized(600, 400, None);
    let pin = Wanted {
        pin: Some(true),
        ..float.clone()
    };
    let mut wm = ruled(vec![("pip", pin), ("loud", float)]);
    open_app(&mut wm, 1, "pip");
    let (_, render) = dialog(&mut wm, 2, 1, "ask");
    assert_eq!(render.stack, Some(vec![w(1), w(2)]));
    assert_eq!(wm.focused_window(), Some(w(2)));
    dialog(&mut wm, 3, 2, "ask");
    open_app(&mut wm, 4, "loud");
    let (_, render) = dialog(&mut wm, 5, 4, "ask");
    assert_eq!(render.stack, Some(vec![w(4), w(5), w(1), w(2), w(3)]));
    open_app(&mut wm, 6, "loud");
    wm.clicked(w(4));
    wm.clicked(w(1));
    let (_, render) = round(&mut wm);
    assert_eq!(render.stack, Some(vec![w(6), w(4), w(5), w(1), w(2), w(3)]));
    wm.window_parent(w(1), Some(w(3)));
    round(&mut wm);
    assert_eq!(wm.stack().len(), 6);
}

#[test]
fn a_tiled_or_maximized_dialog_is_drawn_over_its_floating_parent() {
    let whole = Wanted {
        float: Some(true),
        size: Some((Length::Percent(100), Length::Percent(100))),
        ..Wanted::default()
    };
    let tiled = Wanted {
        float: Some(false),
        ..Wanted::default()
    };
    let maximized = Wanted {
        maximize: Some(true),
        ..Wanted::default()
    };
    for ask in [tiled, maximized] {
        let mut wm = ruled(vec![("main", whole.clone()), ("ask", ask)]);
        open_app(&mut wm, 1, "other");
        open_app(&mut wm, 2, "main");
        let (_, render) = dialog(&mut wm, 3, 2, "ask");
        assert_eq!(render.stack, Some(vec![w(1), w(2), w(3)]));
        assert_eq!(wm.focused_window(), Some(w(3)));
        assert_eq!(wm.broken(), None);
    }
}

#[test]
fn a_window_that_a_rule_floats_joins_a_parent_named_later_until_it_is_moved_by_hand() {
    let corner = Some((Edge::Start(10), Edge::Start(10)));
    let rules = || {
        let plain = Wanted {
            float: Some(true),
            ..Wanted::default()
        };
        vec![("tool", plain), ("corner", sized(400, 300, corner))]
    };
    for (app, moved, at) in [
        ("tool", false, Some(Rect::new(860, 490, 200, 100))),
        ("corner", false, Some(Rect::new(10, 10, 400, 300))),
        ("corner", true, None),
        ("tool", true, None),
    ] {
        let mut wm = ruled(rules());
        open_app(&mut wm, 1, "other");
        press(&mut wm, KEY_0 + 2, LOGO);
        wm.window_opened(w(2));
        wm.window_app_id(w(2), Some(app.to_string()));
        wm.manage();
        wm.window_dimensions(w(2), 200, 100);
        wm.render();
        if moved {
            press(&mut wm, keys::KEY_LEFT, LOGO | SHIFT);
        }
        wm.window_parent(w(2), Some(w(1)));
        round(&mut wm);
        assert!(wm.is_floating(w(2)));
        assert_eq!(wm.window_workspace(w(2)), Some(if moved { 2 } else { 1 }));
        press(&mut wm, KEY_0 + 1, LOGO);
        assert_eq!(wm.placement(w(2)), at, "{app}");
    }
}

#[test]
fn a_screen_takes_a_number_that_the_same_round_freed_and_its_pinned_window_comes_home() {
    let ties: Vec<(u32, &str)> = (1..=MAX_WORKSPACE)
        .filter(|n| *n != 3)
        .map(|n| (n, "desk"))
        .collect();
    let mut wm = Wm::new(tying(&ties, false).settings().clone());
    monitor(&mut wm, 1, "side");
    round(&mut wm);
    press(&mut wm, KEY_0 + 4, LOGO);
    open(&mut wm, 1);
    open(&mut wm, 2);
    press(&mut wm, KEY_SPACE, LOGO | SHIFT);
    press(&mut wm, letter('s'), LOGO | SHIFT);
    monitor(&mut wm, 2, "other");
    round(&mut wm);
    monitor(&mut wm, 0, "desk");
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), None);
    wm.output_removed(o(2));
    round(&mut wm);
    let number = wm.shown_workspace(o(1));
    assert!(number.is_some());
    assert_eq!(wm.window_workspace(w(2)), number);
}

#[test]
fn a_workspace_left_without_screens_is_shown_when_its_new_screen_is_lost_before_the_first_round() {
    let mut wm = wm();
    round(&mut wm);
    wm.output_removed(o(1));
    open(&mut wm, 1);
    monitor(&mut wm, 2, "");
    wm.key_pressed(binding(&wm, letter('e'), LOGO));
    wm.output_held(o(2), true);
    monitor(&mut wm, 3, "");
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(3)), Some(1));
    assert_eq!(wm.shown_workspace(o(2)), None);
    assert!(wm.placement(w(1)).is_some());
    assert_eq!(wm.broken(), None);
}

#[test]
fn a_layout_key_does_not_put_a_workspace_on_a_monitor_that_goes_again() {
    let mut wm = wm();
    wm.output_identity(o(1), "left".to_string());
    add_output(&mut wm, 2, RIGHT_SCREEN);
    wm.output_identity(o(2), "right".to_string());
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    numbered(&mut wm, 1);
    assert_eq!(wm.focused_output(), Some(o(2)));
    wm.output_removed(o(2));
    add_output(&mut wm, 0, RIGHT_SCREEN);
    wm.output_identity(o(0), "right".to_string());
    let key = binding(&wm, letter('e'), LOGO);
    wm.key_pressed(key);
    wm.output_held(o(0), true);
    round(&mut wm);
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    assert!(wm.placement(w(1)).is_some());
}

#[test]
fn a_window_joins_a_parent_that_opens_in_the_same_round_and_a_new_dialog_comes_along() {
    let float = Wanted {
        float: Some(true),
        ..Wanted::default()
    };
    let third = Wanted {
        place: Some(Place::Workspace(3)),
        ..Wanted::default()
    };
    for moved in [false, true] {
        let mut wm = ruled(vec![("tool", float.clone()), ("main", third.clone())]);
        open_app(&mut wm, 1, "tool");
        if moved {
            press(&mut wm, keys::KEY_LEFT, LOGO | SHIFT);
        }
        wm.window_opened(w(2));
        wm.window_app_id(w(2), Some("main".to_string()));
        wm.window_parent(w(1), Some(w(2)));
        wm.window_opened(w(3));
        wm.window_parent(w(3), Some(w(1)));
        round(&mut wm);
        let with = Some(if moved { 1 } else { 3 });
        assert_eq!(wm.window_workspace(w(2)), Some(3));
        assert_eq!(wm.window_workspace(w(1)), with);
        assert_eq!(wm.window_workspace(w(3)), with);
        assert_eq!(wm.broken(), None);
    }
}

#[test]
fn a_window_sent_to_the_workspace_it_is_on_still_joins_its_parent() {
    let float = Wanted {
        float: Some(true),
        ..Wanted::default()
    };
    for (number, with) in [(2, 1), (3, 3)] {
        let mut wm = ruled(vec![("tool", float.clone())]);
        open_app(&mut wm, 1, "other");
        press(&mut wm, KEY_0 + 2, LOGO);
        open_app(&mut wm, 2, "tool");
        press(&mut wm, KEY_0 + number, LOGO | SHIFT);
        assert_eq!(wm.window_workspace(w(2)), Some(number));
        wm.window_parent(w(2), Some(w(1)));
        round(&mut wm);
        assert_eq!(wm.window_workspace(w(2)), Some(with));
    }
}

#[test]
fn a_float_that_no_rule_sizes_or_places_takes_no_line_of_the_note() {
    let mut wm = ruled(vec![("tool", sized(400, 300, None))]);
    open_app(&mut wm, 1, "other");
    numbered(&mut wm, 2);
    wm.window_opened(w(3));
    wm.window_identified(w(3), 1003);
    wm.window_parent(w(3), Some(w(2)));
    round(&mut wm);
    assert!(wm.is_floating(w(3)));
    assert!(!wm.note().contains("spot"), "{}", wm.note());
    wm.window_opened(w(4));
    wm.window_identified(w(4), 1004);
    wm.window_app_id(w(4), Some("tool".to_string()));
    round(&mut wm);
    assert_eq!(wm.note().matches("\nspot ").count(), 1);
}

#[test]
fn a_shadow_and_a_glow_are_asked_only_when_set_and_not_for_a_fullscreen_window() {
    let mut wm = with_border(2);
    let (_, render) = open(&mut wm, 1);
    assert!(render.shadows.is_empty() && render.glows.is_empty());
    let shadow = Halo {
        size: 20,
        color: 0x6600_0000,
        x: 0,
        y: 4,
    };
    let glow = Halo {
        size: 12,
        color: 0x9900_ff00,
        ..Halo::default()
    };
    let mut settings = wm.settings().clone();
    (settings.look.shadow, settings.look.glow) = (shadow, glow);
    wm.settings_changed(settings.clone());
    let (_, render) = round(&mut wm);
    assert_eq!(render.shadows, vec![(w(1), shadow)]);
    assert_eq!(render.glows, vec![(w(1), glow)]);
    let (_, render) = open(&mut wm, 2);
    assert_eq!(render.shadows, vec![(w(2), shadow)]);
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.shadows, vec![(w(2), Halo::default())]);
    assert_eq!(render.glows, vec![(w(2), Halo::default())]);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.shadows, vec![(w(2), shadow)]);
    settings.look.shadow = Halo::default();
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    let none = Halo::default();
    assert_eq!(render.shadows, vec![(w(1), none), (w(2), none)]);
    assert!(render.glows.is_empty());
}

#[test]
fn opacity_and_dimming_are_asked_only_when_set_and_not_for_a_fullscreen_window() {
    let mut wm = with_border(2);
    let (_, render) = open(&mut wm, 1);
    assert!(render.opacities.is_empty() && render.dimmings.is_empty());
    let opacity = Opacity {
        focused: 100,
        other: 90,
    };
    let mut settings = wm.settings().clone();
    (settings.look.opacity, settings.look.dimming) = (opacity, 15);
    wm.settings_changed(settings.clone());
    let (_, render) = round(&mut wm);
    assert_eq!(render.opacities, vec![(w(1), opacity)]);
    assert_eq!(render.dimmings, vec![(w(1), 15)]);
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.opacities, vec![(w(1), Opacity::default())]);
    assert_eq!(render.dimmings, vec![(w(1), 0)]);
    wm.key_pressed(id);
    round(&mut wm);
    settings.look.opacity = Opacity::default();
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    assert_eq!(render.opacities, vec![(w(1), Opacity::default())]);
    assert!(render.dimmings.is_empty());
}

#[test]
fn a_blur_is_asked_for_every_window_but_a_fullscreen_one_and_can_be_switched_off() {
    let mut wm = with_border(2);
    let (_, render) = open(&mut wm, 1);
    assert_eq!(render.blurs, vec![(w(1), BLUR)]);
    let (_, render) = open(&mut wm, 2);
    assert_eq!(render.blurs, vec![(w(2), BLUR)]);
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.blurs, vec![(w(2), 0)]);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.blurs, vec![(w(2), BLUR)]);
    let mut settings = wm.settings().clone();
    settings.look.blur = 0;
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    assert_eq!(render.blurs, vec![(w(1), 0), (w(2), 0)]);
}

#[test]
fn a_rule_can_be_for_x11_apps_or_for_all_others() {
    let floats = Wanted {
        float: Some(true),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("*", floats)]);
    let mut settings = wm.settings().clone();
    for (wanted, tiled) in [(true, 2), (false, 1)] {
        settings.rules[0].matches[0].x11 = Some(wanted);
        wm.settings_changed(settings.clone());
        for (id, x11) in [(1, true), (2, false)] {
            wm.window_opened(w(id));
            wm.window_app_id(w(id), Some("same".to_string()));
            if x11 {
                wm.window_x11(w(id));
            }
            round(&mut wm);
        }
        let floating = wm.state().windows.into_iter();
        let seen: Vec<_> = floating
            .map(|window| (window.x11, window.floating))
            .collect();
        assert_eq!(seen.len(), 2);
        assert!(
            seen.iter()
                .all(|(x11, floating)| (*x11 == wanted) == *floating)
        );
        assert!(!wm.is_floating(w(tiled)));
        for id in [1, 2] {
            wm.window_closed(w(id));
        }
        round(&mut wm);
    }
}

#[test]
fn a_rule_for_the_time_after_login_counts_only_then() {
    let sent = Wanted {
        place: Some(Place::Workspace(5)),
        focus: Some(false),
        ..Wanted::default()
    };
    let mut wm = ruled(vec![("Slack", sent)]);
    let mut settings = wm.settings().clone();
    for rule in &mut settings.rules {
        rule.line = 2;
        rule.matches[0].at_startup = Some(true);
    }
    wm.settings_changed(settings);
    wm.starting_up(true);
    open_app(&mut wm, 1, "Slack");
    assert_eq!(wm.window_workspace(w(1)), Some(5));
    wm.starting_up(false);
    open_app(&mut wm, 2, "Slack");
    assert_eq!(wm.window_workspace(w(2)), Some(1));
    let ruled = wm.ruled().into_iter();
    let mut lines: Vec<Vec<usize>> = ruled
        .map(|window| window.lines(&wm.settings().rules))
        .collect();
    lines.sort();
    assert_eq!(lines, [vec![], vec![2]]);
}

#[test]
fn a_window_from_the_time_after_login_stays_one_when_bach_wm_starts_again() {
    let mut wm = wm();
    wm.starting_up(true);
    numbered(&mut wm, 1);
    round(&mut wm);
    wm.starting_up(false);
    numbered(&mut wm, 2);
    round(&mut wm);
    let mut again = restarted_with(&wm.note(), &[(1, SCREEN, None)], &[1, 2]);
    numbered(&mut again, 30);
    let marks = |wm: &Wm| {
        let windows = wm.windows.values();
        windows.map(|window| window.at_startup).collect::<Vec<_>>()
    };
    assert_eq!(marks(&wm), [true, false]);
    assert_eq!(marks(&again), [true, false, false]);
}

#[test]
fn a_first_note_that_would_be_too_long_says_only_that_there_was_a_bach_wm() {
    let mut wm = wm();
    let few = wm.note_to_keep("").unwrap();
    assert_eq!(few, wm.note());
    assert_eq!(wm.note_to_keep(&few), None);
    for id in 1..=3000 {
        wm.window_opened(w(id));
        wm.window_identified(w(id), 1_000_000 + id);
        wm.window_parent(w(id), (id > 1).then_some(w(1)));
    }
    wm.manage();
    wm.render();
    assert!(wm.note().len() > NOTE_MOST);
    assert_eq!(wm.note_to_keep(&few), None);
    let bare = wm.note_to_keep("").unwrap();
    assert_eq!(bare, "bach-wm note 1\n");
    assert_eq!(wm.note_to_keep(&bare), None);
    let mut again = restarted_with(&bare, &[(1, SCREEN, None)], &[1, 2]);
    round(&mut again);
    assert_eq!(again.note_to_keep(&bare), Some(again.note()));
}

fn places_kept(wm: &Wm) -> String {
    places_joined("", "", &wm.places_changed()).unwrap()
}

fn remembering(app: &str, wanted: Wanted) -> Wm {
    let remember = Wanted {
        float: Some(true),
        remember: Some(true),
        ..wanted
    };
    ruled(vec![(app, remember)])
}

#[test]
fn a_window_opens_where_the_last_one_of_its_app_was_left_by_hand() {
    let corner = Some((Edge::Start(10), Edge::Start(10)));
    for border in [0, 4] {
        let mut wm = remembering("calc", sized(400, 300, corner));
        let mut settings = wm.settings().clone();
        settings.look.border.width = border;
        wm.settings_changed(settings);
        round(&mut wm);
        open_app(&mut wm, 1, "calc");
        let first = wm.placement(w(1)).unwrap();
        assert_eq!(places_kept(&wm), "bach-wm places 1\n");
        press(&mut wm, keys::KEY_RIGHT, LOGO | SHIFT);
        press(&mut wm, letter('r'), LOGO);
        press(&mut wm, keys::KEY_RIGHT, 0);
        let left = wm.placement(w(1)).unwrap();
        assert!(left.x > first.x && left.width > first.width);
        let kept = places_kept(&wm);
        open_app(&mut wm, 2, "calc");
        assert_eq!(wm.placement(w(2)), Some(left));
        assert_eq!(places_kept(&wm), kept);
        let mut next = remembering("calc", sized(400, 300, corner));
        let mut settings = next.settings().clone();
        settings.look.border.width = border;
        next.settings_changed(settings);
        next.places_read(&kept);
        open_app(&mut next, 7, "calc");
        assert_eq!(next.placement(w(7)), Some(left));
    }
}

#[test]
fn a_place_is_the_same_on_another_screen_and_stays_inside_a_smaller_one() {
    let mut wm = remembering("calc", Wanted::default());
    wm.places_read(
        "bach-wm places 1\nplace 100 50 300 200 main calc\nplace 1800 900 300 200 dialog calc\n",
    );
    add_output(&mut wm, 2, Rect::new(1920, 0, 1280, 720));
    wm.output_free(o(2), Rect::new(0, 30, 1280, 690));
    round(&mut wm);
    press(&mut wm, KEY_0 + 2, LOGO);
    open_app(&mut wm, 1, "calc");
    assert_eq!(wm.placement(w(1)), Some(Rect::new(2020, 80, 300, 200)));
    wm.window_opened(w(2));
    wm.window_app_id(w(2), Some("calc".to_string()));
    wm.window_parent(w(2), Some(w(1)));
    round(&mut wm);
    let dialog = wm.placement(w(2)).unwrap();
    let screen = Rect::new(1920, 30, 1280, 690);
    assert_eq!((dialog.width, dialog.height), (300, 200));
    assert!(dialog.x < screen.x + screen.width && dialog.y < screen.y + screen.height);
}

#[test]
fn only_a_rule_that_says_so_remembers_and_a_drag_counts_when_it_ends() {
    let float = Wanted {
        float: Some(true),
        ..sized(400, 300, None)
    };
    let mut wm = ruled(vec![("calc", float)]);
    open_app(&mut wm, 1, "calc");
    press(&mut wm, keys::KEY_RIGHT, LOGO | SHIFT);
    assert_eq!(places_kept(&wm), "bach-wm places 1\n");
    let mut wm = remembering("calc", sized(400, 300, None));
    open_app(&mut wm, 1, "calc");
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(&mut wm);
    wm.drag_moved(30, 40);
    round(&mut wm);
    assert_eq!(places_kept(&wm), "bach-wm places 1\n");
    wm.drag_released();
    round(&mut wm);
    let left = wm.placement(w(1)).unwrap();
    let line = format!("place {} {} 400 300 main calc\n", left.x, left.y);
    assert_eq!(places_kept(&wm), format!("bach-wm places 1\n{line}"));
}

const NO_PLACES: &str = "bach-wm places 1\n";

fn drag(wm: &mut Wm, id: u64, dx: i32, dy: i32) {
    wm.pointer_entered(Some(w(id)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(wm);
    if (dx, dy) != (0, 0) {
        wm.drag_moved(dx, dy);
        round(wm);
    }
    wm.drag_released();
}

#[test]
fn what_the_rules_said_when_a_window_opened_decides_whether_it_is_remembered() {
    let retitled = |wm: &mut Wm, title: &str| {
        wm.window_title(w(1), Some(title.to_string()));
        round(wm);
    };
    let with_title = |remember: Option<bool>| {
        let pattern = Match {
            title: Some("small".to_string()),
            ..Match::default()
        };
        let wanted = Wanted {
            float: Some(true),
            remember,
            ..sized(400, 300, None)
        };
        let mut wm = ruled(vec![(
            "calc",
            Wanted {
                remember: None,
                ..wanted.clone()
            },
        )]);
        let mut settings = wm.settings().clone();
        settings.rules.push(Rule {
            matches: vec![pattern],
            wanted,
            ..Rule::default()
        });
        wm.settings_changed(settings);
        wm
    };
    let opens = |wm: &mut Wm, title: &str| {
        wm.window_opened(w(1));
        wm.window_identified(w(1), 1001);
        wm.window_app_id(w(1), Some("calc".to_string()));
        wm.window_title(w(1), Some(title.to_string()));
        round(wm);
    };
    let mut wm = with_title(Some(true));
    opens(&mut wm, "small");
    retitled(&mut wm, "a video");
    wm.window_app_id(w(1), Some("other".to_string()));
    let mut settings = wm.settings().clone();
    settings.rules.clear();
    wm.settings_changed(settings);
    round(&mut wm);
    let note = wm.note();
    drag(&mut wm, 1, 30, 40);
    assert!(places_kept(&wm).ends_with(" 400 300 main calc\n"));
    let mut again = restarted_with(&note, &[(1, SCREEN, None)], &[1]);
    round(&mut again);
    drag(&mut again, 11, 30, 40);
    assert_eq!(places_kept(&again), places_kept(&wm));
    let mut wm = with_title(Some(true));
    opens(&mut wm, "large");
    retitled(&mut wm, "small");
    drag(&mut wm, 1, 30, 40);
    assert_eq!(places_kept(&wm), NO_PLACES);
}

#[test]
fn a_click_or_a_key_that_moves_nothing_leaves_no_place() {
    let mut wm = remembering("calc", sized(400, 300, None));
    open_app(&mut wm, 1, "calc");
    open_app(&mut wm, 2, "calc");
    drag(&mut wm, 1, 0, 0);
    assert_eq!(places_kept(&wm), NO_PLACES);
    drag(&mut wm, 2, 200, 0);
    let kept = places_kept(&wm);
    assert_ne!(kept, NO_PLACES);
    drag(&mut wm, 1, 0, 0);
    assert_eq!(places_kept(&wm), kept);
    wm.window_hint(w(1), (400, 300), (400, 300));
    round(&mut wm);
    press(&mut wm, letter('r'), LOGO);
    press(&mut wm, keys::KEY_RIGHT, 0);
    assert_eq!(places_kept(&wm), kept);
}

#[test]
fn a_window_dragged_out_and_back_leaves_no_place() {
    let mut wm = remembering("calc", sized(400, 300, None));
    open_app(&mut wm, 1, "calc");
    let before = wm.placement(w(1));
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(&mut wm);
    for (x, dx) in [(102, 2), (100, 0)] {
        wm.drag_at(x, 100);
        wm.drag_moved(dx, 0);
        round(&mut wm);
    }
    wm.drag_released();
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), before);
    assert_eq!(places_kept(&wm), NO_PLACES);
}

#[test]
fn a_window_moved_while_it_is_maximized_leaves_no_place_later() {
    let mut wm = remembering("calc", sized(400, 300, None));
    open_app(&mut wm, 1, "calc");
    open_app(&mut wm, 2, "calc");
    drag(&mut wm, 2, 200, 0);
    let kept = places_kept(&wm);
    for change in [Action::Maximize, Action::Fullscreen] {
        wm.focus(w(1), true);
        wm.act(change.clone());
        round(&mut wm);
        press(&mut wm, keys::KEY_RIGHT, LOGO | SHIFT);
        wm.act(change);
        round(&mut wm);
        assert_eq!(places_kept(&wm), kept);
    }
}

#[test]
fn a_window_that_opens_in_the_round_of_a_drags_end_opens_where_it_ended() {
    let mut wm = remembering("calc", sized(400, 300, None));
    open_app(&mut wm, 1, "calc");
    drag(&mut wm, 1, 50, 60);
    let left = wm.float_rect(w(1));
    open_app(&mut wm, 2, "calc");
    assert_eq!(wm.placement(w(2)), left);
}

#[test]
fn a_screen_that_moves_during_a_drag_neither_makes_nor_loses_a_place() {
    let mut wm = remembering(
        "calc",
        sized(400, 300, Some((Edge::Start(10), Edge::Start(10)))),
    );
    let at = |wm: &mut Wm, x: i32| {
        wm.output_position(o(1), x, 0);
        round(wm);
    };
    at(&mut wm, 100);
    open_app(&mut wm, 1, "calc");
    let grab = |wm: &mut Wm| {
        wm.pointer_entered(Some(w(1)));
        wm.pointer_moved();
        wm.button_pressed(0);
        round(wm);
    };
    grab(&mut wm);
    at(&mut wm, 0);
    wm.drag_released();
    assert_eq!(places_kept(&wm), NO_PLACES);
    at(&mut wm, 100);
    grab(&mut wm);
    wm.drag_moved(100, 0);
    round(&mut wm);
    at(&mut wm, 0);
    wm.drag_released();
    let line = "place 110 10 400 300 main calc\n";
    assert_eq!(places_kept(&wm), format!("{NO_PLACES}{line}"));
    let mut wm = remembering(
        "calc",
        sized(400, 300, Some((Edge::Start(10), Edge::Start(10)))),
    );
    at(&mut wm, 1920);
    open_app(&mut wm, 1, "calc");
    grab(&mut wm);
    at(&mut wm, 0);
    wm.drag_moved(-20, 0);
    wm.drag_released();
    let line = "place -10 10 400 300 main calc\n";
    assert_eq!(places_kept(&wm), format!("{NO_PLACES}{line}"));
}

#[test]
fn a_window_left_on_another_screen_is_remembered_by_the_room_of_that_screen() {
    let mut wm = remembering(
        "calc",
        sized(400, 300, Some((Edge::Start(100), Edge::Start(100)))),
    );
    add_output(&mut wm, 2, Rect::new(1920, 0, 1920, 1080));
    wm.output_free(o(2), Rect::new(0, 30, 1920, 1050));
    round(&mut wm);
    open_app(&mut wm, 1, "calc");
    let before = wm.placement(w(1)).unwrap();
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.button_pressed(0);
    round(&mut wm);
    wm.drag_at(2100, 200);
    wm.drag_moved(1920, 0);
    wm.drag_released();
    round(&mut wm);
    assert_eq!(wm.placement(w(1)), Some(before.moved(1920, 0)));
    let line = "place 100 70 400 300 main calc\n";
    assert_eq!(places_kept(&wm), format!("{NO_PLACES}{line}"));
}

#[test]
fn the_blur_for_apps_that_ask_is_said_once_and_again_when_the_settings_change_it() {
    let mut wm = with_border(2);
    let (_, render) = round(&mut wm);
    assert_eq!(render.apps_blur, Some(BLUR));
    let (_, render) = open(&mut wm, 1);
    assert_eq!(render.apps_blur, None);
    for blur in [0, 12] {
        let mut settings = wm.settings().clone();
        settings.look.blur = blur;
        wm.settings_changed(settings);
        let (_, render) = round(&mut wm);
        assert_eq!(render.apps_blur, Some(blur));
    }
}

#[test]
fn how_windows_move_is_said_once_and_again_when_the_settings_change_it() {
    let mut wm = with_border(2);
    let (_, render) = round(&mut wm);
    let usual = Animations::USUAL;
    assert_eq!(render.animations, Some(usual));
    let (_, render) = open(&mut wm, 1);
    assert_eq!(render.animations, None);
    let slow = Animations {
        moves: Some(Pace::Spring { ms: 900, bounce: 0 }),
        ..usual
    };
    let only_fades = Animations {
        moves: None,
        opens: Style::Fade,
        closes: Style::Fade,
        passes: PassStyle::Fade,
        ..usual
    };
    for (motion, animations, said) in [
        (Motion::Off, usual, Some(Animations::NONE)),
        (Motion::Off, slow, None),
        (Motion::Full, slow, Some(slow)),
        (Motion::Reduced, slow, Some(only_fades)),
        (Motion::Reduced, usual, None),
        (Motion::Full, usual, Some(usual)),
    ] {
        let mut settings = wm.settings().clone();
        settings.motion = motion;
        settings.animations = animations;
        wm.settings_changed(settings);
        let (_, render) = round(&mut wm);
        assert_eq!(render.animations, said, "{motion:?}");
    }
}

#[test]
fn real_blur_is_asked_for_only_when_the_settings_want_it_and_never_without_a_blur() {
    let mut wm = with_border(2);
    let (_, render) = open(&mut wm, 1);
    assert!(render.real_blurs.is_empty() && render.apps_real_blur.is_none());
    for (blur, real) in [(12, true), (0, false), (12, true)] {
        let mut settings = wm.settings().clone();
        settings.look.blur = blur;
        settings.look.real_blur = true;
        wm.settings_changed(settings);
        let (_, render) = round(&mut wm);
        assert_eq!(render.real_blurs, vec![(w(1), real)]);
        assert_eq!(render.apps_real_blur, Some(real));
        let (_, render) = round(&mut wm);
        assert!(render.real_blurs.is_empty() && render.apps_real_blur.is_none());
    }
    let id = binding(&wm, letter('f'), LOGO);
    wm.key_pressed(id);
    let (_, render) = round(&mut wm);
    assert_eq!(render.real_blurs, vec![(w(1), false)]);
}

fn looking(pattern: Match, looks: Looks) -> Rule {
    Rule {
        matches: vec![pattern],
        looks,
        ..Rule::default()
    }
}

fn with_looks(rules: Vec<Rule>) -> Wm {
    let mut wm = with_border(2);
    let mut settings = wm.settings().clone();
    settings.rules = rules;
    wm.settings_changed(settings);
    round(&mut wm);
    wm
}

fn named(app_id: &str) -> Match {
    Match {
        app_id: Some(app_id.to_string()),
        ..Match::default()
    }
}

fn wide(width: u32) -> Border {
    Border {
        width,
        ..Border::I3
    }
}

const RED: u32 = 0xffff_0000;

#[test]
fn a_rule_gives_a_window_a_look_of_its_own_and_room_for_its_border() {
    let looks = Looks {
        border: Some(BorderSetting {
            width: Some(6),
            focused: Some(RED),
            ..BorderSetting::default()
        }),
        corners: Some(0),
        shadow: Some(HaloSetting {
            size: Some(30),
            ..HaloSetting::default()
        }),
        opacity: Some(OpacitySetting {
            unfocused: Some(80),
            ..OpacitySetting::default()
        }),
        dim: Some(10),
        blur: Some(BlurSetting {
            behind: Some(Behind::Everything),
            size: Some(20),
        }),
        ..Looks::default()
    };
    let mut wm = with_looks(vec![looking(named("kitty"), looks)]);
    let (_, render) = open_app(&mut wm, 1, "foot");
    assert_eq!(render.borders, [(w(1), wide(2))]);
    assert_eq!(render.corners, [(w(1), CORNERS)]);
    let (_, render) = open_app(&mut wm, 2, "kitty");
    let red = Border {
        focused: Shade { from: RED, to: RED },
        ..wide(6)
    };
    assert_eq!(render.borders, [(w(2), red)]);
    assert_eq!(render.corners, [(w(2), 0)]);
    let shadow = Halo {
        size: 30,
        ..Halo::SHADOW
    };
    assert_eq!(render.shadows, [(w(2), shadow)]);
    assert!(render.glows.is_empty());
    let opacity = Opacity {
        focused: 100,
        other: 80,
    };
    assert_eq!(render.opacities, [(w(2), opacity)]);
    assert_eq!(render.dimmings, [(w(2), 10)]);
    assert_eq!(render.blurs, [(w(2), 20)]);
    assert_eq!(render.real_blurs, [(w(2), true)]);
    assert_eq!(render.apps_real_blur, None);
    assert_eq!(at(&wm, 1), Rect::new(12, 12, 944, 1056));
    assert_eq!(at(&wm, 2), Rect::new(969, 16, 935, 1048));
    let told = wm.state().windows.into_iter().map(|window| window.rect);
    let told: Vec<_> = told.collect();
    assert!(
        told.contains(&Some(Rect::new(963, 10, 947, 1060))),
        "{told:?}"
    );
}

#[test]
fn a_look_follows_the_title_while_the_window_is_open_and_its_place_does_not() {
    let secret = Match {
        title: Some("*secret*".to_string()),
        ..Match::default()
    };
    let looks = Looks {
        border: Some(of_width(8)),
        dim: Some(0),
        ..Looks::default()
    };
    let mut rule = looking(secret, looks);
    rule.wanted.float = Some(true);
    let mut wm = with_looks(vec![rule]);
    open_app(&mut wm, 1, "notes");
    let title = |wm: &mut Wm, title: &str| {
        wm.window_title(w(1), Some(title.to_string()));
        round(wm)
    };
    title(&mut wm, "plain");
    let (manage, render) = title(&mut wm, "my secret");
    assert_eq!(manage.sizes, [(w(1), 1884, 1044)]);
    assert_eq!(render.positions, [(w(1), 18, 18)]);
    assert_eq!(render.borders, [(w(1), wide(8))]);
    assert!(render.dimmings.is_empty() && !wm.is_floating(w(1)));
    let (manage, render) = title(&mut wm, "another secret");
    assert!(manage.sizes.is_empty() && render.borders.is_empty());
    let (manage, render) = title(&mut wm, "plain");
    assert_eq!(manage.sizes, [(w(1), 1896, 1056)]);
    assert_eq!(render.borders, [(w(1), wide(2))]);
}

#[test]
fn a_look_is_for_floating_and_maximized_windows_too_and_rests_in_fullscreen() {
    let looks = Looks {
        border: Some(of_width(10)),
        corners: Some(3),
        opacity: Some(OpacitySetting {
            focused: Some(90),
            ..OpacitySetting::default()
        }),
        ..Looks::default()
    };
    let mut wm = with_looks(vec![looking(named("app"), looks)]);
    open_app(&mut wm, 1, "app");
    let toggle = |wm: &mut Wm, keysym: u32, modifiers: u32| {
        let id = binding(wm, keysym, modifiers);
        wm.key_pressed(id);
        round(wm)
    };
    let (_, render) = toggle(&mut wm, KEY_SPACE, LOGO | SHIFT);
    assert!(wm.is_floating(w(1)) && render.borders.is_empty() && render.corners.is_empty());
    wm.maximize_requested(w(1), true);
    let (_, render) = round(&mut wm);
    assert_eq!(at(&wm, 1), Rect::new(20, 20, 1880, 1040));
    assert!(render.borders.is_empty() && render.opacities.is_empty());
    let (_, render) = toggle(&mut wm, letter('f'), LOGO);
    assert_eq!(render.borders, [(w(1), wide(0))]);
    assert_eq!(render.corners, [(w(1), 0)]);
    assert_eq!(render.opacities, [(w(1), Opacity::OWN)]);
    assert_eq!(render.blurs, [(w(1), 0)]);
    let (_, render) = toggle(&mut wm, letter('f'), LOGO);
    assert_eq!(render.blurs, [(w(1), BLUR)]);
    assert_eq!(render.borders, [(w(1), wide(10))]);
    assert_eq!(render.corners, [(w(1), 3)]);
}

#[test]
fn a_saved_file_changes_the_look_its_rules_give_to_open_windows() {
    let border = |width: u32| Looks {
        border: Some(of_width(width)),
        ..Looks::default()
    };
    let mut wm = with_looks(vec![looking(named("app"), border(4))]);
    open_app(&mut wm, 1, "app");
    let mut settings = wm.settings().clone();
    settings.rules[0].looks = border(5);
    wm.settings_changed(settings.clone());
    let (_, render) = round(&mut wm);
    assert_eq!(render.borders, [(w(1), wide(5))]);
    settings.rules.clear();
    settings.look.border.width = 3;
    wm.settings_changed(settings);
    let (_, render) = round(&mut wm);
    assert_eq!(render.borders, [(w(1), wide(3))]);
}

#[test]
fn a_look_follows_whatever_else_a_rule_can_ask_about_a_window() {
    let border = |pattern: Match, width: u32| {
        let looks = Looks {
            border: Some(of_width(width)),
            ..Looks::default()
        };
        looking(pattern, looks)
    };
    let mut wm = with_looks(vec![
        border(
            Match {
                dialog: Some(true),
                ..Match::default()
            },
            3,
        ),
        border(
            Match {
                x11: Some(true),
                ..Match::default()
            },
            4,
        ),
        border(
            Match {
                at_startup: Some(true),
                ..Match::default()
            },
            5,
        ),
        border(named("late"), 6),
    ]);
    open_app(&mut wm, 1, "app");
    let (_, render) = dialog(&mut wm, 2, 1, "app");
    assert_eq!(render.borders, [(w(2), wide(3))]);
    wm.window_closed(w(1));
    let (_, render) = round(&mut wm);
    assert_eq!(render.borders, [(w(2), wide(2))]);
    wm.window_x11(w(2));
    let (_, render) = round(&mut wm);
    assert_eq!(render.borders, [(w(2), wide(4))]);
    wm.starting_up(true);
    let (_, render) = open_app(&mut wm, 3, "app");
    assert_eq!(render.borders, [(w(3), wide(5))]);
    wm.starting_up(false);
    wm.window_app_id(w(3), Some("late".to_string()));
    let (_, render) = round(&mut wm);
    assert_eq!(render.borders, [(w(3), wide(6))]);
}

#[test]
fn a_window_from_the_time_after_login_keeps_its_look_when_bach_wm_starts_again() {
    let pattern = Match {
        at_startup: Some(true),
        ..Match::default()
    };
    let looks = Looks {
        border: Some(of_width(6)),
        ..Looks::default()
    };
    let mut wm = with_looks(vec![looking(pattern, looks)]);
    wm.starting_up(true);
    numbered(&mut wm, 1);
    wm.starting_up(false);
    numbered(&mut wm, 2);
    let mut again = restarted_with(&wm.note(), &[(1, SCREEN, None)], &[1, 2]);
    again.settings_changed(wm.settings().clone());
    round(&mut again);
    let look = |wm: &Wm, id| wm.windows[&w(id)].look;
    assert_ne!(look(&wm, 1), look(&wm, 2));
    assert_eq!(look(&again, 11), look(&wm, 1));
    assert_eq!(look(&again, 12), look(&wm, 2));
}
