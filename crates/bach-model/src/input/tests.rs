use std::collections::BTreeSet;

use super::*;
use crate::layout::{Point, Size};
use crate::motion::Overview;
use crate::windows::{PopupId, Rect};

fn spot(place: u64, x: i32, y: i32, width: u32, height: u32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y },
        size: Size { width, height },
    }
}

fn at(x: i64, y: i64) -> Position {
    Position {
        x: x * UNIT,
        y: y * UNIT,
    }
}

fn with(lit: &[Spot]) -> (Windows, Input) {
    let mut windows = Windows::new();
    windows.screens(lit);
    let mut input = Input::new();
    input.follow(&windows);
    (windows, input)
}

fn shows(windows: &mut Windows, input: &mut Input, id: u64, width: u32, height: u32) {
    windows.open(WindowId(id)).unwrap();
    windows
        .sized(WindowId(id), Some(Size { width, height }))
        .unwrap();
    input.follow(windows);
}

fn sound(input: &Input, windows: &Windows) {
    assert_eq!(input.broken(windows), None, "{input:?} {windows:?}");
}

const MOUSE: DeviceId = DeviceId(1);
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

#[test]
fn the_pointer_starts_in_the_middle_of_the_first_lit_screen() {
    let (windows, input) = with(&[spot(2, 1920, 0, 1280, 1024), spot(1, 0, 0, 1920, 1080)]);
    assert_eq!(input.on(), Some(PlaceId(1)));
    assert_eq!(input.pointer(), at(960, 540));
    sound(&input, &windows);
}

#[test]
fn with_no_lit_screen_the_pointer_is_nowhere_and_does_not_move() {
    let (windows, mut input) = with(&[]);
    assert_eq!(input.on(), None);
    input.moved(at(10, 10), &windows);
    assert_eq!(input.pointer(), Position::default());
    assert_eq!(input.under(), None);
    sound(&input, &windows);
}

#[test]
fn the_pointer_crosses_from_one_screen_to_the_next() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080), spot(2, 1920, 0, 1280, 1024)]);
    input.moved(at(1000, 0), &windows);
    assert_eq!(input.on(), Some(PlaceId(2)));
    assert_eq!(input.pointer(), at(1960, 540));
    sound(&input, &windows);
}

#[test]
fn the_pointer_stops_at_the_edge_of_the_desktop() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080), spot(2, 1920, 0, 1280, 1024)]);
    input.moved(at(-5000, 0), &windows);
    assert_eq!(input.pointer(), at(0, 540));
    input.moved(at(10_000, 10_000), &windows);
    assert_eq!(input.on(), Some(PlaceId(2)));
    assert_eq!(
        input.pointer(),
        Position {
            x: 3200 * UNIT - 1,
            y: 1024 * UNIT - 1
        }
    );
    sound(&input, &windows);
}

#[test]
fn the_pointer_never_stands_in_a_corner_no_screen_covers() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080), spot(2, 1920, 0, 1280, 720)]);
    input.moved_to(at(2500, 900), &windows);
    assert_eq!(input.on(), Some(PlaceId(2)));
    assert_eq!(
        input.pointer(),
        Position {
            x: 2500 * UNIT,
            y: 720 * UNIT - 1
        }
    );
    sound(&input, &windows);
}

#[test]
fn the_pointer_keeps_its_share_of_a_screen_that_is_scaled_or_turned() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 3840, 2160)]);
    input.moved_to(at(2880, 540), &windows);
    windows.screens(&[spot(1, 0, 0, 1920, 1080)]);
    input.follow(&windows);
    assert_eq!(input.pointer(), at(1440, 270));
    windows.screens(&[spot(1, 0, 0, 1080, 1920)]);
    input.follow(&windows);
    assert_eq!(input.pointer(), at(810, 480));
    sound(&input, &windows);
}

#[test]
fn a_point_goes_along_with_its_screen_as_the_pointer_does() {
    let screens = [spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)];
    let (mut windows, mut input) = with(&screens);
    let point = at(1750, 200);
    input.moved_to(point, &windows);
    assert_eq!(input.along_with_its_screen(point, &windows), point);
    for (now, there) in [
        (spot(2, 1000, 300, 1000, 800), at(1750, 500)),
        (spot(2, 1000, 0, 500, 400), at(1375, 100)),
    ] {
        let mut input = input.clone();
        windows.screens(&[screens[0], now]);
        assert_eq!(input.along_with_its_screen(point, &windows), there);
        assert_eq!(input.along_with_its_screen(at(5, 5), &windows), at(5, 5));
        input.follow(&windows);
        assert_eq!(input.pointer(), there);
    }
    windows.screens(&screens[..1]);
    assert_eq!(input.along_with_its_screen(point, &windows), point);
}

#[test]
fn a_step_after_a_screen_change_starts_where_the_change_put_the_pointer() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    let mut followed = input.clone();
    windows.screens(&[spot(1, 0, 0, 1280, 720)]);
    followed.follow(&windows);
    followed.moved(at(1, 0), &windows);
    input.moved(at(1, 0), &windows);
    assert_eq!(input.pointer(), at(641, 360));
    assert_eq!(input, followed);
    sound(&input, &windows);
}

#[test]
fn a_pointer_off_the_middle_of_a_scaled_screen_is_heard_from_the_window_s_new_corner() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 3840, 2160)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    input.moved_to(at(2120, 1080), &windows);
    assert_eq!(input.under().unwrap().at, at(600, 300));
    windows.screens(&[spot(1, 0, 0, 1920, 1080)]);
    input.follow(&windows);
    assert_eq!(input.pointer(), at(1060, 540));
    assert_eq!(input.under().unwrap().at, at(500, 300));
    sound(&input, &windows);
}

#[test]
fn the_nearest_screen_wins_also_from_the_farthest_point() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080), spot(2, 1920, 0, 1920, 1080)]);
    input.moved_to(at(3000, 500), &windows);
    assert_eq!(input.on(), Some(PlaceId(2)));
    input.moved_to(
        Position {
            x: i64::MIN,
            y: i64::MIN,
        },
        &windows,
    );
    assert_eq!(input.on(), Some(PlaceId(1)));
    assert_eq!(input.pointer(), Position::default());
    input.moved_to(
        Position {
            x: i64::MAX,
            y: i64::MIN,
        },
        &windows,
    );
    assert_eq!(input.on(), Some(PlaceId(2)));
    sound(&input, &windows);
}

#[test]
fn a_window_under_a_scaled_screen_hears_the_pointer_in_its_own_units() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 3840, 2160)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    input.moved_to(at(1920, 1080), &windows);
    assert_eq!(
        input.under(),
        Some(Under {
            part: Part::Window(WindowId(1)),
            at: at(400, 300)
        })
    );
    windows.screens(&[spot(1, 0, 0, 1920, 1080)]);
    input.follow(&windows);
    assert_eq!(input.pointer(), at(960, 540));
    assert_eq!(
        input.under(),
        Some(Under {
            part: Part::Window(WindowId(1)),
            at: at(400, 300)
        })
    );
    sound(&input, &windows);
}

#[test]
fn a_pointer_whose_screen_goes_moves_to_the_middle_of_the_screen_with_the_keyboard() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080), spot(2, 1920, 0, 1280, 1024)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    input.moved_to(at(2000, 100), &windows);
    assert_eq!(input.on(), Some(PlaceId(2)));
    windows.screens(&[spot(1, 0, 0, 1920, 1080)]);
    input.follow(&windows);
    assert_eq!(input.on(), Some(PlaceId(1)));
    assert_eq!(input.pointer(), at(960, 540));
    sound(&input, &windows);
}

#[test]
fn the_keyboard_goes_to_the_topmost_window_and_a_new_window_takes_it() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    assert_eq!(input.focus(), None);
    windows.open(WindowId(1)).unwrap();
    input.follow(&windows);
    assert_eq!(input.focus(), None);
    windows
        .sized(
            WindowId(1),
            Some(Size {
                width: 400,
                height: 300,
            }),
        )
        .unwrap();
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    shows(&mut windows, &mut input, 2, 400, 300);
    assert_eq!(input.focus(), Some(WindowId(2)));
    windows.close(WindowId(2)).unwrap();
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    sound(&input, &windows);
}

#[test]
fn the_next_window_brought_up_gives_the_keyboard_to_the_topmost_of_its_family() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    shows(&mut windows, &mut input, 2, 300, 200);
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    shows(&mut windows, &mut input, 3, 400, 300);
    assert_eq!(input.focus(), Some(WindowId(3)));
    assert_eq!(windows.next_up(), Some(WindowId(1)));
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(2)));
    assert_eq!(windows.next_up(), Some(WindowId(3)));
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(3)));
    sound(&input, &windows);
}

#[test]
fn the_keyboard_stays_with_its_window_when_the_window_moves_to_another_screen() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080), spot(2, 1920, 0, 1280, 1024)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    windows.screens(&[spot(2, 0, 0, 1280, 1024)]);
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    sound(&input, &windows);
}

#[test]
fn with_no_lit_screen_no_window_has_the_keyboard_until_one_lights() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    windows.screens(&[]);
    input.follow(&windows);
    assert_eq!(input.focus(), None);
    assert_eq!(input.under(), None);
    assert_eq!(input.on(), None);
    windows.screens(&[spot(3, 0, 0, 1280, 720)]);
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    assert_eq!(input.on(), Some(PlaceId(3)));
    assert_eq!(input.pointer(), at(640, 360));
    sound(&input, &windows);
}

#[test]
fn the_topmost_part_under_the_pointer_hears_it() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    shows(&mut windows, &mut input, 2, 400, 300);
    input.moved_to(at(960, 540), &windows);
    assert_eq!(input.under().unwrap().part, Part::Window(WindowId(2)));
    assert_eq!(input.under().unwrap().at, at(200, 150));
    input.moved_to(at(600, 300), &windows);
    assert_eq!(input.under().unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.under().unwrap().at, at(40, 60));
    input.moved_to(at(10, 10), &windows);
    assert_eq!(input.under(), None);
    sound(&input, &windows);
}

#[test]
fn a_popup_hears_the_pointer_above_its_window() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    windows
        .pop(
            PopupId(9),
            Part::Window(WindowId(1)),
            Rect {
                at: Point { x: 10, y: 20 },
                size: Size {
                    width: 100,
                    height: 50,
                },
            },
        )
        .unwrap();
    input.moved_to(at(580, 280), &windows);
    assert_eq!(
        input.under(),
        Some(Under {
            part: Part::Popup(PopupId(9)),
            at: at(10, 20)
        })
    );
    assert_eq!(input.focus(), Some(WindowId(1)));
    sound(&input, &windows);
}

#[test]
fn a_click_raises_the_window_and_a_click_on_its_popup_raises_the_popup_s_window() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    shows(&mut windows, &mut input, 2, 400, 300);
    input.moved_to(at(600, 300), &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(press.raise, Some(WindowId(1)));
    assert_eq!(press.to.unwrap().part, Part::Window(WindowId(1)));
    windows.raise(WindowId(1));
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    input.released(MOUSE, LEFT, &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(press.raise, None);
    input.released(MOUSE, LEFT, &windows);
    windows
        .pop(
            PopupId(9),
            Part::Window(WindowId(2)),
            Rect {
                at: Point { x: 300, y: 350 },
                size: Size {
                    width: 200,
                    height: 200,
                },
            },
        )
        .unwrap();
    input.moved_to(at(1100, 900), &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(press.to.unwrap().part, Part::Popup(PopupId(9)));
    assert_eq!(press.raise, Some(WindowId(2)));
    sound(&input, &windows);
}

#[test]
fn a_part_pressed_keeps_the_pointer_until_every_button_is_let_go() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    input.moved_to(at(960, 540), &windows);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    input.moved_to(at(10, 10), &windows);
    assert_eq!(
        input.under(),
        Some(Under {
            part: Part::Window(WindowId(1)),
            at: Position {
                x: -750 * UNIT,
                y: -380 * UNIT
            }
        })
    );
    input.pressed(MOUSE, RIGHT, &windows).unwrap();
    let to = input.released(MOUSE, LEFT, &windows).to.unwrap();
    assert_eq!(to.part, Part::Window(WindowId(1)));
    assert_eq!(input.grab(), Some(Part::Window(WindowId(1))));
    let to = input.released(MOUSE, RIGHT, &windows).to.unwrap();
    assert_eq!(to.part, Part::Window(WindowId(1)));
    assert_eq!(input.grab(), None);
    assert_eq!(input.under(), None);
    sound(&input, &windows);
}

#[test]
fn while_a_window_manager_is_in_control_it_gives_the_keyboard_and_a_click_raises_nothing() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    shows(&mut windows, &mut input, 2, 400, 300);
    let mut laid = windows.standing();
    laid.keyboard = Some(WindowId(1));
    windows.lay(laid.clone());
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 10, 10);
    assert!(input.menu(PopupId(9), &windows));
    sound(&input, &windows);
    laid.keyboard = Some(WindowId(2));
    windows.lay(laid.clone());
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(2)));
    assert!(input.menus().is_empty());
    assert_eq!(input.dismissed(), [PopupId(9)]);
    input.moved_to(at(1000, 700), &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(press.to.unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(press.raise, None);
    input.released(MOUSE, LEFT, &windows);
    laid.hidden.insert(WindowId(2));
    windows.lay(laid);
    input.follow(&windows);
    assert_eq!(input.focus(), None);
    sound(&input, &windows);
}

#[test]
fn a_pointer_whose_screen_goes_moves_to_the_screen_of_the_window_the_window_manager_gave_the_keys()
{
    let (mut windows, mut input) = with(&[
        spot(1, 0, 0, 1000, 800),
        spot(2, 1000, 0, 1000, 800),
        spot(3, 2000, 0, 1000, 800),
    ]);
    shows(&mut windows, &mut input, 1, 100, 100);
    shows(&mut windows, &mut input, 2, 100, 100);
    let mut laid = windows.standing();
    laid.at.insert(WindowId(1), Point { x: 1010, y: 10 });
    laid.at.insert(WindowId(2), Point { x: 10, y: 10 });
    laid.keyboard = Some(WindowId(1));
    windows.lay(laid);
    input.follow(&windows);
    input.moved_to(at(2500, 400), &windows);
    assert_eq!(input.on(), Some(PlaceId(3)));
    windows.screens(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)]);
    input.follow(&windows);
    assert_eq!(input.on(), Some(PlaceId(2)));
    assert_eq!(input.pointer(), at(1500, 400));
    sound(&input, &windows);
}

fn menu_on(windows: &mut Windows, id: u64, above: Part, x: i32, y: i32) {
    windows
        .pop(
            PopupId(id),
            above,
            Rect {
                at: Point { x, y },
                size: Size {
                    width: 100,
                    height: 100,
                },
            },
        )
        .unwrap();
}

#[test]
fn a_menu_of_the_window_with_the_keyboard_takes_the_keys_and_so_does_its_submenu_after_it() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    assert_eq!(input.keyed(), Some(Part::Window(WindowId(1))));
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 10, 10);
    assert!(input.menu(PopupId(9), &windows));
    assert_eq!(input.keyed(), Some(Part::Popup(PopupId(9))));
    menu_on(&mut windows, 10, Part::Popup(PopupId(9)), 100, 0);
    menu_on(&mut windows, 11, Part::Popup(PopupId(9)), 100, 50);
    menu_on(&mut windows, 12, Part::Window(WindowId(1)), 300, 300);
    assert!(input.menu(PopupId(10), &windows));
    assert_eq!(input.keyed(), Some(Part::Popup(PopupId(10))));
    assert!(!input.menu(PopupId(11), &windows));
    assert!(!input.menu(PopupId(12), &windows));
    assert!(!input.menu(PopupId(9), &windows));
    assert!(!input.menu(PopupId(10), &windows));
    assert!(!input.menu(PopupId(99), &windows));
    assert_eq!(input.menus(), [PopupId(9), PopupId(10)]);
    assert!(input.dismissed().is_empty());
    sound(&input, &windows);
}

#[test]
fn a_menu_of_a_window_without_the_keyboard_is_refused() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    shows(&mut windows, &mut input, 2, 400, 300);
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 10, 10);
    input.follow(&windows);
    assert!(!input.menu(PopupId(9), &windows));
    assert!(input.menus().is_empty());
    sound(&input, &windows);
}

#[test]
fn while_a_menu_is_open_only_its_window_hears_the_pointer_and_a_click_elsewhere_dismisses_every_menu()
 {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 1600, 1000);
    shows(&mut windows, &mut input, 2, 400, 300);
    menu_on(&mut windows, 9, Part::Window(WindowId(2)), 10, 10);
    menu_on(&mut windows, 10, Part::Popup(PopupId(9)), 100, 0);
    assert!(input.menu(PopupId(9), &windows));
    assert!(input.menu(PopupId(10), &windows));
    input.moved_to(at(900, 450), &windows);
    assert_eq!(
        input.under().map(|under| under.part),
        Some(Part::Popup(PopupId(10)))
    );
    input.moved_to(at(1100, 600), &windows);
    assert_eq!(
        input.under().map(|under| under.part),
        Some(Part::Window(WindowId(2)))
    );
    input.moved_to(at(200, 100), &windows);
    assert_eq!(input.under(), None);
    sound(&input, &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(
        press,
        Press {
            to: None,
            raise: None
        }
    );
    assert_eq!(input.dismissed(), [PopupId(10), PopupId(9)]);
    assert!(input.menus().is_empty());
    assert_eq!(input.keyed(), Some(Part::Window(WindowId(2))));
    assert_eq!(
        input.under().map(|under| under.part),
        Some(Part::Window(WindowId(1)))
    );
    assert_eq!(input.released(MOUSE, LEFT, &windows), Released::default());
    assert!(input.dismissed().is_empty());
    sound(&input, &windows);
}

#[test]
fn the_release_of_a_button_the_app_heard_is_passed_on_also_off_the_menus_window() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    input.moved_to(at(600, 300), &windows);
    input.pressed(MOUSE, RIGHT, &windows).unwrap();
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 50, 50);
    assert!(input.menu(PopupId(9), &windows));
    input.moved_to(at(1800, 1000), &windows);
    assert_eq!(input.under(), None);
    let released = input.released(MOUSE, RIGHT, &windows);
    assert_eq!(released.to, None);
    assert_eq!(released.buttons, [RIGHT]);
    assert!(input.pressing().is_empty());
    assert_eq!(input.menus(), [PopupId(9)]);
    sound(&input, &windows);
}

#[test]
fn a_menu_opened_while_its_button_is_down_hears_the_pointer_and_the_release() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    input.moved_to(at(600, 300), &windows);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(input.grab(), Some(Part::Window(WindowId(1))));
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 50, 50);
    assert!(input.menu(PopupId(9), &windows));
    input.moved_to(at(620, 320), &windows);
    assert_eq!(
        input.under().map(|under| under.part),
        Some(Part::Popup(PopupId(9)))
    );
    sound(&input, &windows);
    assert_eq!(
        input
            .released(MOUSE, LEFT, &windows)
            .to
            .map(|under| under.part),
        Some(Part::Popup(PopupId(9)))
    );
    assert_eq!(input.menus(), [PopupId(9)]);
    sound(&input, &windows);
}

#[test]
fn a_submenu_that_closes_hands_the_keys_back_and_a_window_on_top_dismisses_the_menus() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 10, 10);
    menu_on(&mut windows, 10, Part::Popup(PopupId(9)), 100, 0);
    assert!(input.menu(PopupId(9), &windows));
    assert!(input.menu(PopupId(10), &windows));
    windows.closed(PopupId(10)).unwrap();
    input.follow(&windows);
    assert_eq!(input.menus(), [PopupId(9)]);
    assert_eq!(input.keyed(), Some(Part::Popup(PopupId(9))));
    assert!(input.dismissed().is_empty());
    shows(&mut windows, &mut input, 2, 400, 300);
    assert_eq!(input.dismissed(), [PopupId(9)]);
    assert_eq!(input.keyed(), Some(Part::Window(WindowId(2))));
    sound(&input, &windows);
}

#[test]
fn menus_are_held_only_so_many_deep() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    let mut above = Part::Window(WindowId(1));
    for id in 1..=MENUS as u64 + 1 {
        menu_on(&mut windows, id, above, 1, 1);
        assert_eq!(input.menu(PopupId(id), &windows), id <= MENUS as u64);
        above = Part::Popup(PopupId(id));
    }
    assert_eq!(input.menus().len(), MENUS);
    sound(&input, &windows);
}

#[test]
fn a_pressed_window_that_closes_or_loses_its_screen_lets_the_pointer_go() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    shows(&mut windows, &mut input, 2, 800, 600);
    input.moved_to(at(960, 540), &windows);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(input.grab(), Some(Part::Window(WindowId(2))));
    windows.close(WindowId(2)).unwrap();
    input.follow(&windows);
    assert_eq!(input.grab(), None);
    assert_eq!(input.under().unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.held(), 1);
    let press = input.pressed(MOUSE, RIGHT, &windows).unwrap();
    assert_eq!(press.to.unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.grab(), Some(Part::Window(WindowId(1))));
    assert_eq!(input.released(MOUSE, LEFT, &windows), Released::default());
    assert_eq!(input.grab(), Some(Part::Window(WindowId(1))));
    let to = input.released(MOUSE, RIGHT, &windows).to.unwrap();
    assert_eq!(to.part, Part::Window(WindowId(1)));
    assert_eq!(input.grab(), None);
    input.pressed(MOUSE, RIGHT, &windows).unwrap();
    windows.screens(&[]);
    input.follow(&windows);
    assert_eq!(input.grab(), None);
    assert_eq!(input.under(), None);
    sound(&input, &windows);
}

#[test]
fn a_part_hears_only_the_releases_of_the_buttons_it_heard_pressed() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    input.moved_to(at(10, 10), &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(
        press,
        Press {
            to: None,
            raise: None
        }
    );
    assert_eq!(input.grab(), None);
    input.moved_to(at(960, 540), &windows);
    assert_eq!(input.under().unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.released(MOUSE, LEFT, &windows), Released::default());
    shows(&mut windows, &mut input, 2, 100, 100);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    windows.close(WindowId(2)).unwrap();
    input.follow(&windows);
    assert_eq!(input.gone(MOUSE, &windows), Released::default());
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    windows.close(WindowId(1)).unwrap();
    input.follow(&windows);
    assert_eq!(input.paused(&windows), Released::default());
    sound(&input, &windows);
}

#[test]
fn a_mouse_unplugged_with_a_button_down_lets_it_go() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    input.moved_to(at(960, 540), &windows);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    input.pressed(MOUSE, RIGHT, &windows).unwrap();
    assert_eq!(input.pressed(DeviceId(2), LEFT, &windows), None);
    assert_eq!(input.held(), 3);
    let released = input.gone(MOUSE, &windows);
    assert_eq!(released.buttons, vec![RIGHT]);
    assert_eq!(released.to.unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.grab(), Some(Part::Window(WindowId(1))));
    let released = input.gone(DeviceId(2), &windows);
    assert_eq!(released.buttons, vec![LEFT]);
    assert_eq!(input.grab(), None);
    assert_eq!(input.gone(DeviceId(2), &windows), Released::default());
    sound(&input, &windows);
}

#[test]
fn a_button_two_mice_hold_is_let_go_when_the_last_lets_it_go() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    input.moved_to(at(960, 540), &windows);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(input.pressed(DeviceId(2), LEFT, &windows), None);
    assert_eq!(input.released(MOUSE, LEFT, &windows), Released::default());
    assert_eq!(input.grab(), Some(Part::Window(WindowId(1))));
    let to = input.released(DeviceId(2), LEFT, &windows).to.unwrap();
    assert_eq!(to.part, Part::Window(WindowId(1)));
    assert_eq!(input.grab(), None);
    sound(&input, &windows);
}

#[test]
fn going_to_another_console_lets_every_button_go() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    input.moved_to(at(960, 540), &windows);
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    input.pressed(DeviceId(2), RIGHT, &windows).unwrap();
    assert_eq!(input.pressed(DeviceId(2), LEFT, &windows), None);
    assert_eq!(input.held(), 3);
    let released = input.paused(&windows);
    assert_eq!(released.buttons, vec![LEFT, RIGHT]);
    assert_eq!(input.held(), 0);
    assert_eq!(input.grab(), None);
    sound(&input, &windows);
}

#[test]
fn a_button_pressed_twice_or_beyond_the_bounds_is_not_heard() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    assert!(input.pressed(MOUSE, LEFT, &windows).is_some());
    assert!(input.pressed(MOUSE, LEFT, &windows).is_none());
    for button in 1..u32::try_from(BUTTONS).unwrap() {
        assert!(input.pressed(MOUSE, button, &windows).is_some());
    }
    assert!(input.pressed(MOUSE, 9999, &windows).is_none());
    for device in 2..=u64::try_from(DEVICES).unwrap() {
        let held = input.held();
        assert!(input.pressed(DeviceId(device), 7777, &windows).is_none() || device == 2);
        assert_eq!(input.held(), held + 1);
    }
    let held = input.held();
    assert!(input.pressed(DeviceId(999), 5555, &windows).is_none());
    assert_eq!(input.held(), held);
    assert_eq!(input.held(), BUTTONS + DEVICES - 1);
    assert_eq!(
        input.released(DeviceId(999), LEFT, &windows),
        Released::default()
    );
    assert_eq!(input.released(MOUSE, 9999, &windows), Released::default());
    sound(&input, &windows);
}

#[test]
fn the_farthest_screens_and_moves_break_nothing() {
    let (windows, mut input) = with(&[
        spot(1, i32::MIN, i32::MIN, u32::MAX, u32::MAX),
        spot(2, i32::MAX, i32::MAX, 1, 1),
    ]);
    input.moved(
        Position {
            x: i64::MAX,
            y: i64::MAX,
        },
        &windows,
    );
    sound(&input, &windows);
    input.moved(
        Position {
            x: i64::MIN,
            y: i64::MIN,
        },
        &windows,
    );
    sound(&input, &windows);
    input.moved_to(
        Position {
            x: i64::MIN,
            y: i64::MAX,
        },
        &windows,
    );
    sound(&input, &windows);
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn signed(&mut self, most: i64) -> i64 {
        i64::try_from(self.roll(u64::try_from(2 * most + 1).unwrap())).unwrap() - most
    }

    fn length(&mut self) -> u32 {
        [1, 300, 640, 800, 1080, 1920, 2560, 5000][usize::try_from(self.roll(8)).unwrap()]
    }
}

fn row(dice: &mut Dice) -> Vec<Spot> {
    let mut lit = Vec::new();
    let mut x = 0i32;
    for place in 1..=dice.roll(4) {
        if dice.roll(4) == 0 {
            continue;
        }
        let width = dice.length();
        lit.push(spot(
            place,
            x,
            i32::try_from(dice.signed(500)).unwrap(),
            width,
            dice.length(),
        ));
        x += i32::try_from(width).unwrap();
    }
    lit
}

fn inside(spot: &Spot, point: Position) -> bool {
    let left = i64::from(spot.at.x) * UNIT;
    let top = i64::from(spot.at.y) * UNIT;
    point.x >= left
        && point.y >= top
        && point.x < left + i64::from(spot.size.width) * UNIT
        && point.y < top + i64::from(spot.size.height) * UNIT
}

fn on_drawn(drawn: &Drawn, point: Position) -> bool {
    inside(
        &Spot {
            place: drawn.on,
            at: drawn.at,
            size: drawn.size,
        },
        point,
    )
}

fn agrees(input: &Input, windows: &Windows, context: &str) {
    assert_eq!(input.broken(windows), None, "{context}");
    let lit = windows.lit();
    match input.on() {
        None => assert!(lit.is_empty(), "{context}"),
        Some(on) => {
            let spot = lit.iter().find(|spot| spot.place == on);
            assert!(
                spot.is_some_and(|spot| inside(spot, input.pointer())),
                "{context}"
            );
        }
    }
    let drawn = windows.drawn();
    let top = drawn.iter().rev().find_map(|drawn| match drawn.part {
        Part::Window(id) => Some(id),
        Part::Popup(_) | Part::Panel(_) => None,
    });
    assert_eq!(input.focus(), top, "{context}");
    if let Some(focus) = input.focus() {
        assert!(
            drawn.iter().any(|drawn| drawn.part == Part::Window(focus)),
            "{context}"
        );
    }
    if let Some(under) = input.under() {
        let part = drawn.iter().find(|drawn| drawn.part == under.part);
        let part = part.unwrap_or_else(|| panic!("a part not drawn hears the pointer: {context}"));
        assert_eq!(
            under.at,
            Position {
                x: input.pointer().x - i64::from(part.at.x) * UNIT,
                y: input.pointer().y - i64::from(part.at.y) * UNIT,
            },
            "{context}"
        );
    }
    assert_eq!(
        input.grab().is_some() != input.is_carrying(),
        !input.pressing().is_empty(),
        "{context}"
    );
    let owner_of = |part: Part| match part {
        Part::Window(id) => Some(Owner::Window(id)),
        Part::Popup(id) => windows
            .popups()
            .iter()
            .find(|popup| popup.id == id)
            .map(|popup| popup.owner),
        Part::Panel(id) => Some(Owner::Panel(id)),
    };
    assert!(input.menus().len() <= MENUS, "{context}");
    for (index, menu) in input.menus().iter().enumerate() {
        let popup = windows.popups().iter().find(|popup| popup.id == *menu);
        let popup = popup.unwrap_or_else(|| panic!("a menu held that is not open: {context}"));
        assert_eq!(
            Some(popup.owner),
            input.focus().map(Owner::Window),
            "{context}"
        );
        let below = index.checked_sub(1).map(|below| input.menus()[below]);
        match below {
            None => assert!(matches!(popup.above, Part::Window(_)), "{context}"),
            Some(below) => assert_eq!(popup.above, Part::Popup(below), "{context}"),
        }
    }
    match input.menus().last() {
        Some(menu) => assert_eq!(input.keyed(), Some(Part::Popup(*menu)), "{context}"),
        None => assert_eq!(input.keyed(), input.focus().map(Part::Window), "{context}"),
    }
    if let Some(first) = input.menus().first()
        && !input.is_carrying()
    {
        let family = owner_of(Part::Popup(*first));
        let top = drawn
            .iter()
            .rev()
            .filter(|drawn| owner_of(drawn.part) == family)
            .find(|drawn| on_drawn(drawn, input.pointer()))
            .map(|drawn| drawn.part)
            .filter(|_| input.on().is_some());
        assert_eq!(input.under().map(|under| under.part), top, "{context}");
        assert_eq!(input.kept(), None, "{context}");
        return;
    }
    if let Some(kept) = input.kept() {
        assert!(input.menus().is_empty(), "{context}");
        assert!(!input.is_carrying(), "{context}");
        assert_eq!(
            owner_of(kept),
            input.focus().map(Owner::Window),
            "{context}"
        );
        let there = drawn.iter().find(|drawn| drawn.part == kept).unwrap();
        assert!(on_drawn(there, input.pointer()), "{context}");
        assert_eq!(input.under().map(|under| under.part), Some(kept));
        assert!(input.grab().is_none_or(|grab| grab == kept), "{context}");
        return;
    }
    match input.grab() {
        Some(grab) => {
            assert!(input.held() >= input.pressing().len(), "{context}");
            assert_eq!(
                input.under().map(|under| under.part),
                Some(grab),
                "{context}"
            );
        }
        None if input.on().is_some() => {
            let top = drawn
                .iter()
                .rev()
                .find(|drawn| on_drawn(drawn, input.pointer()))
                .map(|drawn| drawn.part);
            assert_eq!(input.under().map(|under| under.part), top, "{context}");
        }
        None => assert_eq!(input.under(), None, "{context}"),
    }
}

#[test]
fn whatever_screens_windows_and_hands_do_input_keeps_to_the_rules() {
    let mut crossed = 0u32;
    let mut stranded = 0u32;
    let mut grabs_ended = 0u32;
    let mut raised = 0u32;
    let mut focus_lost = 0u32;
    let mut unplugged = 0u32;
    let mut held_menus = 0u32;
    let mut menus_closed = 0u32;
    let mut clicked_away = 0u32;
    let mut carried = 0u32;
    let mut dropped = 0u32;
    let mut cancelled = 0u32;
    let mut kept = 0u32;
    let mut lost = 0u32;
    let mut brought = 0u32;
    for seed in 1..=1000u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut windows = Windows::new();
        let mut input = Input::new();
        let mut next = 0u64;
        let mut next_popup = 0u64;
        let mut down: BTreeSet<(DeviceId, u32)> = BTreeSet::new();
        let mut by: BTreeSet<(DeviceId, u32)> = BTreeSet::new();
        for step in 0..150 {
            let before = input.clone();
            let known: Vec<WindowId> = windows.stack().iter().map(|window| window.id).collect();
            let what = dice.roll(31);
            let context = format!("seed {seed} step {step} op {what}: {before:?} {windows:?}");
            match what {
                0 | 1 => {
                    windows.screens(&row(&mut dice));
                    input.follow(&windows);
                    if before.on().is_some()
                        && input.on().is_some()
                        && !windows
                            .lit()
                            .iter()
                            .any(|spot| Some(spot.place) == before.on())
                    {
                        stranded += 1;
                    }
                }
                2 | 3 => {
                    next += 1;
                    windows.open(WindowId(next)).unwrap();
                    let _ = windows.sized(
                        WindowId(next),
                        Some(Size {
                            width: dice.length(),
                            height: dice.length(),
                        }),
                    );
                    input.follow(&windows);
                }
                4 if !known.is_empty() => {
                    let id = known[usize::try_from(dice.roll(known.len() as u64)).unwrap()];
                    windows.close(id).unwrap();
                    input.follow(&windows);
                    if before.focus() == Some(id) {
                        focus_lost += 1;
                    }
                    if before.grab() == Some(Part::Window(id)) {
                        grabs_ended += 1;
                    }
                }
                5 if !known.is_empty() => {
                    let id = known[usize::try_from(dice.roll(known.len() as u64)).unwrap()];
                    windows.raise(id);
                    input.follow(&windows);
                }
                6 if !known.is_empty() => {
                    let id = known[usize::try_from(dice.roll(known.len() as u64)).unwrap()];
                    next_popup += 1;
                    let _ = windows.pop(
                        PopupId(next_popup),
                        Part::Window(id),
                        Rect {
                            at: Point {
                                x: i32::try_from(dice.signed(400)).unwrap(),
                                y: i32::try_from(dice.signed(400)).unwrap(),
                            },
                            size: Size {
                                width: dice.length(),
                                height: dice.length(),
                            },
                        },
                    );
                    input.follow(&windows);
                }
                7..=9 => {
                    let by = Position {
                        x: dice.signed(3000 * UNIT),
                        y: dice.signed(3000 * UNIT),
                    };
                    input.moved(by, &windows);
                    if before.on().is_some() && before.on() != input.on() {
                        crossed += 1;
                    }
                }
                10 => {
                    let to = Position {
                        x: dice.signed(8000 * UNIT),
                        y: dice.signed(3000 * UNIT),
                    };
                    input.moved_to(to, &windows);
                }
                11 | 12 => {
                    let device = DeviceId(dice.roll(3));
                    let button = u32::try_from(dice.roll(3)).unwrap();
                    let press = input.pressed(device, button, &windows);
                    if input.held() == before.held() {
                        assert_eq!(press, None, "{context}");
                        assert_eq!(input, before, "{context}");
                    } else {
                        assert_eq!(input.held(), before.held() + 1, "{context}");
                        down.insert((device, button));
                    }
                    if let Some(press) = press
                        && before.is_carrying()
                    {
                        assert_eq!((press.to, press.raise), (None, None), "{context}");
                        assert_eq!(input.pressing(), before.pressing(), "{context}");
                    } else if let Some(press) = press {
                        assert_eq!(press.to, before.under(), "{context}");
                        if before.grab().is_some() {
                            assert_eq!(press.raise, None, "{context}");
                            assert_eq!(input.grab(), before.grab(), "{context}");
                        } else {
                            assert_eq!(
                                input.grab(),
                                before.under().map(|under| under.part),
                                "{context}"
                            );
                        }
                        if let Some(window) = press.raise {
                            windows.raise(window);
                            input.follow(&windows);
                            assert_eq!(input.focus(), Some(window), "{context}");
                            raised += 1;
                        }
                    } else {
                        assert_eq!(input.grab(), before.grab(), "{context}");
                    }
                }
                13 | 14 => {
                    let device = DeviceId(dice.roll(3));
                    let button = u32::try_from(dice.roll(3)).unwrap();
                    let released = input.released(device, button, &windows);
                    let to = released.to;
                    if input.held() == before.held() {
                        assert_eq!(released, Released::default(), "{context}");
                    } else {
                        assert_eq!(input.held() + 1, before.held(), "{context}");
                        down.remove(&(device, button));
                        let last = by.remove(&(device, button)) && by.is_empty();
                        assert!(to.is_none() || to == before.under(), "{context}");
                        let forwarded = before.pressing().contains(&button)
                            && !input.pressing().contains(&button);
                        assert_eq!(released.buttons == [button], forwarded, "{context}");
                        assert!(to.is_none() || forwarded, "{context}");
                        let ends = before.is_carrying() && last;
                        assert_eq!(
                            released.carried == Some(Carried::Dropped),
                            ends,
                            "{context}"
                        );
                        assert_eq!(input.is_carrying(), before.is_carrying() && !ends);
                        dropped += u32::from(ends);
                    }
                }
                15 => {
                    let device = (dice.roll(3) != 0).then(|| DeviceId(dice.roll(3)));
                    let released = match device {
                        Some(device) => input.gone(device, &windows),
                        None => input.paused(&windows),
                    };
                    let goes = |of: DeviceId| device.is_none_or(|device| device == of);
                    down.retain(|(of, _)| !goes(*of));
                    let ends = before.is_carrying() && by.iter().any(|(of, _)| goes(*of));
                    assert!(
                        ends || input.held() + released.buttons.len() <= before.held(),
                        "{context}"
                    );
                    assert!(
                        released
                            .buttons
                            .iter()
                            .all(|button| before.pressing().contains(button)
                                && !input.pressing().contains(button)),
                        "{context}"
                    );
                    assert!(
                        released.buttons.windows(2).all(|pair| pair[0] < pair[1]),
                        "{context}"
                    );
                    if released.buttons.is_empty() {
                        assert_eq!(released.to, None, "{context}");
                    } else {
                        assert_eq!(released.to, before.under(), "{context}");
                        unplugged += 1;
                    }
                    assert_eq!(
                        released.carried == Some(Carried::Cancelled),
                        ends,
                        "{context}"
                    );
                    assert_eq!(input.is_carrying(), before.is_carrying() && !ends);
                    cancelled += u32::from(ends);
                }
                16 if !windows.popups().is_empty() => {
                    let popups = windows.popups();
                    let above = popups[usize::try_from(dice.roll(popups.len() as u64)).unwrap()].id;
                    next_popup += 1;
                    let _ = windows.pop(
                        PopupId(next_popup),
                        Part::Popup(above),
                        Rect {
                            at: Point {
                                x: i32::try_from(dice.signed(400)).unwrap(),
                                y: i32::try_from(dice.signed(400)).unwrap(),
                            },
                            size: Size {
                                width: dice.length(),
                                height: dice.length(),
                            },
                        },
                    );
                    input.follow(&windows);
                }
                17 if !windows.popups().is_empty() => {
                    let popups = windows.popups();
                    let id = popups[usize::try_from(dice.roll(popups.len() as u64)).unwrap()].id;
                    windows.closed(id).unwrap();
                    input.follow(&windows);
                    if before.menus().contains(&id) {
                        menus_closed += 1;
                    }
                }
                18 | 19 if !windows.popups().is_empty() => {
                    let popups = windows.popups();
                    let popup = popups[usize::try_from(dice.roll(popups.len() as u64)).unwrap()];
                    let mut settled = before.clone();
                    settled.follow(&windows);
                    let follows = match popup.above {
                        Part::Window(_) => settled.menus().is_empty(),
                        Part::Popup(above) => settled.menus().last() == Some(&above),
                        Part::Panel(_) => false,
                    };
                    let may = follows
                        && Some(popup.owner) == settled.focus().map(Owner::Window)
                        && !settled.menus().contains(&popup.id)
                        && settled.menus().len() < MENUS;
                    assert_eq!(input.menu(popup.id, &windows), may, "{context}");
                    if may {
                        assert_eq!(input.menus().last(), Some(&popup.id), "{context}");
                        assert_eq!(
                            &input.menus()[..input.menus().len() - 1],
                            settled.menus(),
                            "{context}"
                        );
                        held_menus += 1;
                    }
                }
                20..=22 => {
                    let may = !before.is_carrying() && !before.pressing().is_empty();
                    assert_eq!(input.carry(&windows), may, "{context}");
                    if may {
                        assert_eq!(input.pressing(), before.pressing(), "{context}");
                        by.clone_from(&down);
                        by.retain(|(_, button)| input.pressing().contains(button));
                        carried += 1;
                    }
                }
                24..=26 => {
                    let how = if dice.roll(2) == 0 {
                        Keep::Still
                    } else {
                        Keep::Inside
                    };
                    let part = before.under().map(|under| under.part);
                    let its_own = |part: Part| windows.owner(part);
                    let top = windows
                        .drawn()
                        .into_iter()
                        .rfind(|drawn| {
                            on_drawn(drawn, before.pointer())
                                && part.is_some_and(|part| its_own(drawn.part) == its_own(part))
                        })
                        .map(|drawn| drawn.part);
                    let there = part.is_some_and(|part| {
                        let drawn = windows.drawn();
                        let drawn = drawn.iter().find(|drawn| drawn.part == part).unwrap();
                        on_drawn(drawn, before.pointer())
                    });
                    let may = there
                        && before.menus().is_empty()
                        && !before.is_carrying()
                        && part.and_then(its_own) == before.focus().map(Owner::Window)
                        && (how == Keep::Still || top == part || before.grab == part);
                    assert_eq!(input.keep(how, &windows), may, "{context}");
                    assert_eq!(input.kept(), part.filter(|_| may), "{context}");
                    kept += u32::from(may);
                }
                27 => {
                    let part = |x: i64, y: i64| Rect {
                        at: Point {
                            x: i32::try_from(before.pointer().x / UNIT + x).unwrap(),
                            y: i32::try_from(before.pointer().y / UNIT + y).unwrap(),
                        },
                        size: Size {
                            width: 100,
                            height: 60,
                        },
                    };
                    let areas = [part(-50, -30), part(50, -30), part(150, 60)];
                    let target = Position {
                        x: before.pointer().x + dice.signed(400 * UNIT),
                        y: before.pointer().y + dice.signed(200 * UNIT),
                    };
                    input.moved_within(&areas, target, &windows);
                    let into = |area: &Rect| {
                        let on = |at: i32, size: u32, point: i64| {
                            (low(at)..=high(at, size)).contains(&point)
                        };
                        on(area.at.x, area.size.width, input.pointer().x)
                            && on(area.at.y, area.size.height, input.pointer().y)
                    };
                    if input.on().is_some() {
                        assert!(areas[..2].iter().any(into), "{context}");
                    }
                }
                28 if dice.roll(2) == 0 => {
                    input.keeps_no_more(&windows);
                    assert_eq!(input.kept(), None, "{context}");
                }
                23 if dice.roll(4) == 0 => {
                    let released = input.carries_no_more(&windows);
                    if before.is_carrying() {
                        let buttons: Vec<u32> = before.pressing().iter().copied().collect();
                        assert_eq!(released.buttons, buttons, "{context}");
                        assert_eq!(released.carried, Some(Carried::Cancelled), "{context}");
                        assert!(input.pressing().is_empty(), "{context}");
                        cancelled += 1;
                    } else {
                        assert_eq!(released, Released::default(), "{context}");
                    }
                }
                29 | 30 if !known.is_empty() => {
                    let id = known[usize::try_from(dice.roll(known.len() as u64)).unwrap()];
                    let place = PlaceId(dice.roll(4));
                    let goal = if what == 29 {
                        Goal::Window(id)
                    } else {
                        Goal::Screen(place)
                    };
                    if input.brought(goal, &windows) {
                        assert_eq!(before.held(), 0, "{context}");
                        assert_eq!(before.kept(), None, "{context}");
                        assert!(before.menus().is_empty(), "{context}");
                        match goal {
                            Goal::Window(id) => {
                                assert_ne!(before.over(&windows), Some(id), "{context}");
                                assert_eq!(input.over(&windows), Some(id), "{context}");
                            }
                            Goal::Screen(place) => {
                                assert_ne!(before.on(), Some(place), "{context}");
                                assert_eq!(input.on(), Some(place), "{context}");
                            }
                        }
                        brought += 1;
                    } else {
                        assert_eq!(input, before, "{context}");
                    }
                }
                _ => input.follow(&windows),
            }
            assert_eq!(input.held(), down.len(), "{context}");
            if before.kept().is_some() && input.kept().is_none() && what != 28 {
                lost += 1;
            }
            if input.is_carrying() {
                let buttons: BTreeSet<u32> = by.iter().map(|(_, button)| *button).collect();
                assert_eq!(input.pressing(), &buttons, "{context}");
            } else {
                by.clear();
            }
            let dismissed = input.dismissed();
            if !dismissed.is_empty() {
                assert!(input.menus().is_empty(), "{context}");
                let mut held = before.menus().to_vec();
                held.reverse();
                assert!(held.ends_with(&dismissed), "{context}");
                if what == 11 || what == 12 {
                    assert_eq!(before.under(), None, "{context}");
                    assert!(!before.is_carrying(), "{context}");
                    clicked_away += 1;
                }
            }
            assert!(
                input.menus().len() <= before.menus().len() + usize::from(matches!(what, 18 | 19)),
                "{context}"
            );
            agrees(&input, &windows, &context);
        }
    }
    for (count, what) in [
        (crossed, "crossed"),
        (stranded, "stranded"),
        (grabs_ended, "grabs ended"),
        (raised, "raised"),
        (focus_lost, "focus lost"),
        (unplugged, "unplugged"),
        (held_menus, "menus held"),
        (menus_closed, "menus closed"),
        (clicked_away, "clicked away"),
        (carried, "carried"),
        (dropped, "dropped"),
        (cancelled, "cancelled"),
        (kept, "kept"),
        (lost, "lost"),
        (brought, "brought"),
    ] {
        assert!(count > 20, "{what}: {count}");
    }
}

#[test]
fn while_the_pointer_is_away_no_window_hears_it_and_a_held_button_is_let_go_for_its_window() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    input.moved_to(at(960, 540), &windows);
    assert!(input.under().is_some());
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert!(press.to.is_some());
    let let_go = input.away(true, &windows);
    assert_eq!(let_go.buttons, [LEFT]);
    assert!(let_go.to.is_some());
    assert!(input.is_away());
    assert_eq!(input.under(), None);
    assert!(input.pressing().is_empty());
    sound(&input, &windows);
    input.moved(at(10, 10), &windows);
    assert_eq!(input.under(), None);
    assert_eq!(input.released(MOUSE, LEFT, &windows), Released::default());
    let press = input.pressed(MOUSE, RIGHT, &windows).unwrap();
    assert_eq!(press.to, None);
    assert!(input.pressing().is_empty());
    sound(&input, &windows);
    assert_eq!(input.away(true, &windows), Released::default());
    assert_eq!(input.released(MOUSE, RIGHT, &windows), Released::default());
    assert_eq!(input.away(false, &windows), Released::default());
    assert!(input.under().is_some());
    sound(&input, &windows);
}

#[test]
fn a_press_while_the_pointer_is_away_dismisses_no_menu() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 10, 10);
    assert!(input.menu(PopupId(9), &windows));
    input.away(true, &windows);
    input.moved_to(at(10, 10), &windows);
    let press = input.pressed(MOUSE, RIGHT, &windows).unwrap();
    assert_eq!(press.to, None);
    assert!(input.dismissed().is_empty());
    assert_eq!(input.menus(), [PopupId(9)]);
    assert_eq!(input.released(MOUSE, RIGHT, &windows), Released::default());
    input.away(false, &windows);
    assert_eq!(input.menus(), [PopupId(9)]);
    sound(&input, &windows);
}

#[test]
fn going_away_with_no_button_held_lets_go_of_nothing() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, &mut input, 1, 800, 600);
    assert_eq!(input.away(true, &windows), Released::default());
    sound(&input, &windows);
}

fn two_side_by_side() -> (Windows, Input) {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    shows(&mut windows, &mut input, 2, 400, 300);
    windows.onward(WindowId(1)).unwrap();
    input.follow(&windows);
    input.moved_to(at(500, 400), &windows);
    assert_eq!(input.over(&windows), Some(WindowId(2)));
    (windows, input)
}

#[test]
fn what_is_carried_is_over_whatever_is_under_the_pointer_and_falls_with_the_last_button() {
    let (windows, mut input) = two_side_by_side();
    assert!(!input.carry(&windows));
    input.pressed(DeviceId(1), 1, &windows);
    input.pressed(DeviceId(2), 2, &windows);
    assert!(input.carry(&windows));
    assert!(!input.carry(&windows));
    input.moved_to(at(1500, 400), &windows);
    assert_eq!(input.under().unwrap().part, Part::Window(WindowId(1)));
    let press = input.pressed(DeviceId(1), 3, &windows).unwrap();
    assert_eq!((press.to, press.raise), (None, None));
    assert_eq!(
        input.released(DeviceId(1), 3, &windows),
        Released::default()
    );
    let released = input.released(DeviceId(1), 1, &windows);
    assert_eq!((released.buttons, released.carried), (vec![1], None));
    let released = input.released(DeviceId(2), 2, &windows);
    assert_eq!(released.to.unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(released.carried, Some(Carried::Dropped));
    assert!(!input.is_carrying());
    sound(&input, &windows);
}

#[test]
fn what_is_carried_outlives_the_window_it_came_from() {
    let (mut windows, mut input) = two_side_by_side();
    input.pressed(DeviceId(1), 1, &windows);
    assert!(input.carry(&windows));
    windows.close(WindowId(2)).unwrap();
    input.follow(&windows);
    assert!(input.is_carrying());
    assert_eq!(input.pressing().len(), 1);
    sound(&input, &windows);
}

#[test]
fn a_mouse_unplugged_a_console_switch_or_a_window_manager_s_drag_cancels_what_is_carried() {
    let ends: [fn(&mut Input, &Windows) -> Released; 4] = [
        |input, windows| input.gone(DeviceId(1), windows),
        |input, windows| input.paused(windows),
        |input, windows| input.away(true, windows),
        |input, windows| input.carries_no_more(windows),
    ];
    for end in ends {
        let (windows, mut input) = two_side_by_side();
        input.pressed(DeviceId(1), 1, &windows);
        assert!(input.carry(&windows));
        let released = end(&mut input, &windows);
        assert_eq!(released.buttons, [1]);
        assert_eq!(released.carried, Some(Carried::Cancelled));
        assert!(!input.is_carrying());
        assert_eq!(
            input.released(DeviceId(1), 1, &windows),
            Released::default()
        );
        sound(&input, &windows);
    }
}

#[test]
fn a_button_that_went_down_later_on_another_mouse_neither_holds_nor_drops_what_is_carried() {
    let (windows, mut input) = two_side_by_side();
    input.pressed(DeviceId(1), 1, &windows);
    assert!(input.carry(&windows));
    assert_eq!(input.pressed(DeviceId(2), 1, &windows), None);
    let mut other = input.clone();
    assert_eq!(
        other.released(DeviceId(2), 1, &windows),
        Released::default()
    );
    assert!(other.is_carrying());
    sound(&other, &windows);
    let released = input.released(DeviceId(1), 1, &windows);
    assert_eq!(released.buttons, [1]);
    assert_eq!(released.carried, Some(Carried::Dropped));
    assert_eq!(
        input.released(DeviceId(2), 1, &windows),
        Released::default()
    );
    sound(&input, &windows);
}

#[test]
fn unplugging_one_of_the_mice_that_carry_cancels_it_and_unplugging_another_does_nothing() {
    let (windows, mut input) = two_side_by_side();
    input.pressed(DeviceId(1), 1, &windows);
    input.pressed(DeviceId(2), 2, &windows);
    assert!(input.carry(&windows));
    input.pressed(DeviceId(3), 3, &windows);
    assert_eq!(input.gone(DeviceId(3), &windows), Released::default());
    assert!(input.is_carrying());
    let released = input.gone(DeviceId(1), &windows);
    assert_eq!(released.buttons, [1, 2]);
    assert_eq!(released.carried, Some(Carried::Cancelled));
    assert_eq!(input.held(), 1);
    assert_eq!(
        input.released(DeviceId(2), 2, &windows),
        Released::default()
    );
    sound(&input, &windows);
}

#[test]
fn the_window_manager_sees_the_pointer_stay_on_the_window_something_is_carried_out_of() {
    let (mut windows, mut input) = two_side_by_side();
    input.pressed(DeviceId(1), 1, &windows);
    assert!(input.carry(&windows));
    input.moved_to(at(1500, 400), &windows);
    assert_eq!(input.over(&windows), Some(WindowId(2)));
    assert_eq!(input.beneath(&windows), Some(WindowId(1)));
    let mut away = input.clone();
    away.away(true, &windows);
    assert_eq!(away.beneath(&windows), None);
    let mut dropped = input.clone();
    dropped.released(DeviceId(1), 1, &windows);
    assert_eq!(dropped.over(&windows), Some(WindowId(1)));
    windows.close(WindowId(2)).unwrap();
    input.follow(&windows);
    assert_eq!(input.over(&windows), None);
    sound(&input, &windows);
}

#[test]
fn a_menu_stays_open_and_keeps_nothing_from_what_is_carried_out_of_it() {
    let (mut windows, mut input) = two_side_by_side();
    menu_on(&mut windows, 1, Part::Window(WindowId(2)), 0, 0);
    assert!(input.menu(PopupId(1), &windows));
    input.moved_to(at(500, 400), &windows);
    input.pressed(DeviceId(1), 1, &windows);
    assert!(input.carry(&windows));
    input.moved_to(at(1500, 400), &windows);
    assert_eq!(input.under().unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.over(&windows), Some(WindowId(2)));
    assert_eq!(input.menus(), [PopupId(1)]);
    let released = input.released(DeviceId(1), 1, &windows);
    assert_eq!(released.to.unwrap().part, Part::Window(WindowId(1)));
    assert_eq!(input.dismissed(), []);
    assert_eq!(input.under(), None);
    sound(&input, &windows);
}

fn one_over_another() -> (Windows, Input) {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, &mut input, 1, 600, 400);
    input.moved_to(at(500, 400), &windows);
    (windows, input)
}

fn heard(input: &Input) -> Option<Part> {
    input.under().map(|under| under.part)
}

#[test]
fn only_the_window_with_the_keyboard_may_keep_the_pointer_and_only_while_it_is_there() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)]);
    shows(&mut windows, &mut input, 1, 400, 300);
    shows(&mut windows, &mut input, 2, 400, 300);
    windows.onward(WindowId(1)).unwrap();
    windows.raise(WindowId(1));
    input.follow(&windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    input.moved_to(at(500, 400), &windows);
    assert_eq!(heard(&input), Some(Part::Window(WindowId(2))));
    assert!(!input.keep(Keep::Still, &windows));
    input.moved_to(at(10, 10), &windows);
    assert_eq!(heard(&input), None);
    assert!(!input.keep(Keep::Still, &windows));
    input.moved_to(at(1500, 400), &windows);
    assert!(input.keep(Keep::Still, &windows));
    sound(&input, &windows);
    windows.raise(WindowId(2));
    input.follow(&windows);
    assert_eq!(input.kept(), None);
    windows.raise(WindowId(1));
    input.follow(&windows);
    assert_eq!(input.kept(), None);
    assert!(input.keep(Keep::Still, &windows));
    windows.close(WindowId(1)).unwrap();
    input.follow(&windows);
    assert_eq!(input.kept(), None);
    sound(&input, &windows);
}

#[test]
fn a_menu_what_is_carried_and_a_pointer_that_is_away_end_the_keeping() {
    let ends = |act: fn(&mut Windows, &mut Input)| {
        let (mut windows, mut input) = one_over_another();
        assert!(input.keep(Keep::Still, &windows));
        act(&mut windows, &mut input);
        assert_eq!(input.kept(), None);
        assert!(!input.keep(Keep::Still, &windows));
        sound(&input, &windows);
    };
    ends(|windows, input| {
        menu_on(windows, 9, Part::Window(WindowId(1)), 10, 10);
        assert!(input.menu(PopupId(9), windows));
    });
    ends(|windows, input| {
        input.pressed(MOUSE, LEFT, windows).unwrap();
        assert!(input.carry(windows));
    });
    ends(|windows, input| {
        input.away(true, windows);
    });
    ends(|windows, input| {
        input.moved_to(at(5, 5), windows);
    });
}

#[test]
fn an_own_popup_under_the_pointer_ends_the_keeping_inside_a_window_and_not_the_standing_still() {
    for (how, goes_on) in [(Keep::Still, true), (Keep::Inside, false)] {
        let (mut windows, mut input) = one_over_another();
        assert!(input.keep(how, &windows));
        menu_on(&mut windows, 9, Part::Window(WindowId(1)), 250, 150);
        input.follow(&windows);
        assert_eq!(input.kept().is_some(), goes_on);
        let hears = if goes_on {
            Part::Window(WindowId(1))
        } else {
            Part::Popup(PopupId(9))
        };
        assert_eq!(heard(&input), Some(hears));
        sound(&input, &windows);
    }
}

#[test]
fn an_own_popup_ends_the_keeping_inside_a_window_only_once_the_button_held_there_is_let_go() {
    let (mut windows, mut input) = one_over_another();
    assert!(input.keep(Keep::Inside, &windows));
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 250, 150);
    input.follow(&windows);
    assert_eq!(input.kept(), Some(Part::Window(WindowId(1))));
    sound(&input, &windows);
    input.released(MOUSE, LEFT, &windows);
    assert_eq!(input.kept(), None);
    assert_eq!(heard(&input), Some(Part::Popup(PopupId(9))));
    sound(&input, &windows);
}

#[test]
fn a_press_while_the_pointer_is_kept_goes_to_the_window_that_keeps_it() {
    let (windows, mut input) = one_over_another();
    let one = Part::Window(WindowId(1));
    input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert!(input.keep(Keep::Still, &windows));
    input.released(MOUSE, LEFT, &windows);
    assert_eq!(input.kept(), Some(one));
    let press = input.pressed(MOUSE, RIGHT, &windows).unwrap();
    assert_eq!(press.to.map(|under| under.part), Some(one));
    assert_eq!(input.kept(), Some(one));
    sound(&input, &windows);
}

#[test]
fn a_kept_pointer_goes_as_far_as_the_area_lets_it_and_never_over_a_gap() {
    const CELL: i32 = 40;
    let (windows, mut input) = with(&[spot(1, 0, 0, 1000, 800)]);
    let mut dice = Dice(77);
    let (mut stopped, mut arrived, mut turned) = (0, 0, 0);
    for round in 0..4000 {
        let cells: BTreeSet<(i32, i32)> = (0..25)
            .filter(|_| dice.roll(5) < 3)
            .map(|cell| (cell % 5, cell / 5))
            .collect();
        let Some(start) = cells.first().copied() else {
            continue;
        };
        let areas: Vec<Rect> = cells
            .iter()
            .map(|(x, y)| Rect {
                at: Point {
                    x: 400 + x * CELL,
                    y: 300 + y * CELL,
                },
                size: Size {
                    width: 40,
                    height: 40,
                },
            })
            .collect();
        let mut near: BTreeSet<(i32, i32)> = BTreeSet::from([start]);
        while let Some(more) = near
            .iter()
            .flat_map(|(x, y)| [(x + 1, *y), (x - 1, *y), (*x, y + 1), (*x, y - 1)])
            .find(|cell| cells.contains(cell) && !near.contains(cell))
        {
            near.insert(more);
        }
        let cell_of = |point: Position| {
            let cell = |at: i64, from: i64| {
                i32::try_from((at.div_euclid(UNIT) - from).div_euclid(i64::from(CELL))).unwrap()
            };
            (cell(point.x, 400), cell(point.y, 300))
        };
        let from = at(
            i64::from(400 + start.0 * CELL + 20),
            i64::from(300 + start.1 * CELL + 20),
        );
        let target = Position {
            x: 350 * UNIT + i64::try_from(dice.roll(300 * 256)).unwrap(),
            y: 250 * UNIT + i64::try_from(dice.roll(300 * 256)).unwrap(),
        };
        input.moved_to(from, &windows);
        input.moved_within(&areas, target, &windows);
        let end = input.pointer();
        let context = format!("round {round}: {cells:?} {from:?} {target:?} {end:?}");
        assert!(near.contains(&cell_of(end)), "{context}");
        let nearest = near.iter().map(|(x, y)| {
            let most = i64::from(CELL) * UNIT - 1;
            let cell = at(i64::from(400 + x * CELL), i64::from(300 + y * CELL));
            let spot = Position {
                x: target.x.clamp(cell.x, cell.x + most),
                y: target.y.clamp(cell.y, cell.y + most),
            };
            distance(spot, target)
        });
        assert_eq!(Some(distance(end, target)), nearest.min(), "{context}");
        let wanted = cell_of(target);
        let line = (start.0.min(wanted.0)..=start.0.max(wanted.0)).map(|x| (x, start.1));
        if wanted.1 == start.1 && line.into_iter().all(|cell| cells.contains(&cell)) {
            assert_eq!(end, target, "{context}");
        }
        if !cells.contains(&wanted) {
            assert_ne!(end, target, "{context}");
            stopped += 1;
        } else if end == target {
            arrived += 1;
            turned += u32::from(wanted.0 != start.0 && wanted.1 != start.1);
        }
    }
    assert!(stopped > 500 && arrived > 200 && turned > 100);
    let nowhere = input.pointer();
    input.moved_within(&[], at(10, 10), &windows);
    assert_eq!(input.pointer(), nowhere);
}

#[test]
fn a_long_movement_inside_an_area_arrives_where_many_short_ones_would() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1000, 800)]);
    let area = |x: i32, y: i32, width: u32, height: u32| Rect {
        at: Point { x, y },
        size: Size { width, height },
    };
    let narrow = [area(0, 0, 10, 20), area(10, 0, 10, 10), area(20, 0, 10, 20)];
    let (from, to) = (at(1, 1), at(29, 11));
    input.moved_to(from, &windows);
    input.moved_within(&narrow, to, &windows);
    assert_eq!(input.pointer(), to);
    input.moved_within(&narrow, from, &windows);
    assert_eq!(input.pointer(), from);
    let corners = [area(0, 0, 10, 10), area(10, 10, 10, 10)];
    input.moved_within(&corners, at(15, 15), &windows);
    let last = 10 * UNIT - 1;
    assert_eq!(input.pointer(), Position { x: last, y: last });
}

#[test]
fn the_pointer_lands_only_on_a_lit_screen() {
    let (windows, mut input) = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 500, 400)]);
    input.moved_to(at(500, 400), &windows);
    let past = Position {
        x: 1000 * UNIT,
        y: 400 * UNIT,
    };
    for off in [at(-1, 5), past, at(1500, 5), at(5, 800)] {
        assert!(!input.lands(off, &windows));
        assert_eq!(input.pointer(), at(500, 400));
    }
    let edge = Position {
        x: 1000 * UNIT,
        y: 400 * UNIT - 1,
    };
    assert!(input.lands(edge, &windows));
    assert_eq!((input.pointer(), input.on()), (edge, Some(PlaceId(2))));
    assert!(input.lands(at(0, 799), &windows));
    assert_eq!(input.on(), Some(PlaceId(1)));
    let (dark, mut nowhere) = with(&[]);
    assert!(!nowhere.lands(at(0, 0), &dark));
}

fn laid_out(places: &[(u64, Rect)], screens: &[Spot]) -> (Windows, Input) {
    let (mut windows, mut input) = with(screens);
    for (id, rect) in places {
        shows(
            &mut windows,
            &mut input,
            *id,
            rect.size.width,
            rect.size.height,
        );
    }
    let mut laid = windows.standing();
    for (id, rect) in places {
        laid.at.insert(WindowId(*id), rect.at);
        laid.size.insert(WindowId(*id), rect.size);
    }
    laid.stack = places.iter().map(|(id, _)| WindowId(*id)).collect();
    windows.lay(laid);
    input.follow(&windows);
    (windows, input)
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        at: Point { x, y },
        size: Size { width, height },
    }
}

const TWO_SCREENS: [Spot; 2] = [
    Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 1000,
            height: 800,
        },
    },
    Spot {
        place: PlaceId(2),
        at: Point { x: 1000, y: 0 },
        size: Size {
            width: 1000,
            height: 800,
        },
    },
];

fn whole_units(input: &Input) -> (i64, i64) {
    (input.pointer().x / UNIT, input.pointer().y / UNIT)
}

#[test]
fn the_pointer_brought_onto_a_window_stands_in_its_middle_and_stays_when_it_is_there_already() {
    let sides = [(1, rect(0, 0, 500, 800)), (2, rect(1000, 0, 1000, 800))];
    let (windows, mut input) = laid_out(&sides, &TWO_SCREENS);
    input.moved_to(at(10, 20), &windows);
    assert!(!input.brought(Goal::Window(WindowId(1)), &windows));
    assert_eq!(input.pointer(), at(10, 20));
    assert!(input.brought(Goal::Window(WindowId(2)), &windows));
    assert_eq!(whole_units(&input), (1499, 399));
    assert_eq!(heard(&input), Some(Part::Window(WindowId(2))));
    assert_eq!(input.on(), Some(PlaceId(2)));
    assert!(!input.brought(Goal::Window(WindowId(3)), &windows));
    sound(&input, &windows);
}

#[test]
fn the_pointer_brought_onto_a_window_that_is_covered_in_part_stands_where_nothing_covers_it() {
    let over = [
        (1, rect(0, 0, 1000, 800)),
        (2, rect(300, 200, 600, 500)),
        (3, rect(1200, 0, 600, 800)),
    ];
    let (windows, mut input) = laid_out(&over, &TWO_SCREENS);
    input.moved_to(at(1500, 400), &windows);
    assert!(input.brought(Goal::Window(WindowId(1)), &windows));
    assert_eq!(whole_units(&input), (149, 399));
    assert_eq!(heard(&input), Some(Part::Window(WindowId(1))));
    let hidden = [(1, rect(100, 100, 300, 300)), (2, rect(0, 0, 1000, 800))];
    let (windows, mut input) = laid_out(&hidden, &TWO_SCREENS);
    input.moved_to(at(1500, 400), &windows);
    assert!(!input.brought(Goal::Window(WindowId(1)), &windows));
    assert_eq!(input.pointer(), at(1500, 400));
}

#[test]
fn the_pointer_brought_onto_a_window_that_hangs_over_an_edge_stands_on_a_screen() {
    let hangs = [(1, rect(-300, 600, 400, 400))];
    let (windows, mut input) = laid_out(&hangs, &TWO_SCREENS);
    assert!(input.brought(Goal::Window(WindowId(1)), &windows));
    assert_eq!(whole_units(&input), (49, 699));
    sound(&input, &windows);
}

#[test]
fn the_pointer_brought_onto_a_screen_stands_in_its_middle_unless_it_is_there() {
    let (windows, mut input) = laid_out(&[], &TWO_SCREENS);
    input.moved_to(at(10, 20), &windows);
    assert!(!input.brought(Goal::Screen(PlaceId(1)), &windows));
    assert_eq!(input.pointer(), at(10, 20));
    assert!(!input.brought(Goal::Screen(PlaceId(3)), &windows));
    assert!(input.brought(Goal::Screen(PlaceId(2)), &windows));
    assert_eq!(input.pointer(), at(1500, 400));
}

#[test]
fn a_pointer_that_is_held_kept_or_away_is_not_brought_anywhere() {
    let sides = [(1, rect(0, 0, 500, 800)), (2, rect(1000, 0, 1000, 800))];
    let (mut windows, mut free) = laid_out(&sides, &TWO_SCREENS);
    let mut laid = windows.standing();
    laid.keyboard = Some(WindowId(1));
    windows.lay(laid);
    free.moved_to(at(10, 20), &windows);
    let mut held = free.clone();
    held.pressed(MOUSE, LEFT, &windows);
    let mut held_beside = free.clone();
    held_beside.moved_to(at(700, 20), &windows);
    held_beside.pressed(MOUSE, LEFT, &windows);
    let mut kept = free.clone();
    assert!(kept.keep(Keep::Still, &windows));
    let mut away = free.clone();
    away.away(true, &windows);
    let mut carrying = held.clone();
    assert!(carrying.carry(&windows));
    for goal in [Goal::Window(WindowId(2)), Goal::Screen(PlaceId(2))] {
        for taken in [&held, &held_beside, &kept, &away, &carrying] {
            let mut input = taken.clone();
            assert!(!input.brought(goal, &windows), "{taken:?}");
            assert_eq!(input, *taken);
        }
        assert!(free.clone().brought(goal, &windows));
    }
    menu_on(&mut windows, 9, Part::Window(WindowId(1)), 10, 10);
    assert!(free.menu(PopupId(9), &windows));
    assert!(!free.brought(Goal::Window(WindowId(2)), &windows));
}

#[test]
fn a_window_under_very_many_others_gets_the_pointer_or_leaves_it_where_it_is() {
    let mut places = vec![(1, rect(0, 0, 1000, 800))];
    for n in 0..200 {
        let (x, y) = ((n % 20) * 50, (n / 20) * 80);
        places.push((u64::try_from(n).unwrap() + 2, rect(x, y, 30, 50)));
    }
    let (windows, mut input) = laid_out(&places, &TWO_SCREENS);
    input.moved_to(at(1500, 400), &windows);
    if input.brought(Goal::Window(WindowId(1)), &windows) {
        assert_eq!(heard(&input), Some(Part::Window(WindowId(1))));
    } else {
        assert_eq!(input.pointer(), at(1500, 400));
    }
    sound(&input, &windows);
}

#[test]
fn a_press_while_an_app_holds_the_pointer_sees_what_lies_over_that_app() {
    let sides = [(1, rect(0, 0, 500, 800)), (2, rect(0, 0, 500, 800))];
    let (mut windows, mut input) = laid_out(&sides[..1], &TWO_SCREENS);
    input.moved_to(at(10, 20), &windows);
    assert!(input.keep(Keep::Still, &windows));
    windows.open(WindowId(2)).unwrap();
    windows.sized(WindowId(2), Some(sides[1].1.size)).unwrap();
    let mut laid = windows.standing();
    laid.at.insert(WindowId(2), sides[1].1.at);
    laid.size.insert(WindowId(2), sides[1].1.size);
    laid.stack = vec![WindowId(1), WindowId(2)];
    laid.keyboard = Some(WindowId(1));
    windows.lay(laid);
    input.follow(&windows);
    assert_eq!(input.kept(), Some(Part::Window(WindowId(1))));
    assert_eq!(input.beneath(&windows), Some(WindowId(1)));
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(
        press.to.map(|under| under.part),
        Some(Part::Window(WindowId(1)))
    );
    assert_eq!(input.beneath(&windows), Some(WindowId(2)));
    sound(&input, &windows);
}

#[test]
fn a_window_that_covers_nothing_of_another_changes_nothing_about_where_the_pointer_is_brought() {
    let mut places = vec![(1, rect(0, 0, 1000, 400)), (2, rect(480, 0, 120, 400))];
    for _ in 0..2 {
        let (windows, mut input) = laid_out(&places, &TWO_SCREENS);
        input.moved_to(at(1500, 400), &windows);
        assert!(input.brought(Goal::Window(WindowId(1)), &windows));
        assert_eq!(whole_units(&input), (239, 199));
        places.push((3, rect(200, 500, 100, 100)));
    }
}

#[test]
fn the_pointer_is_not_brought_onto_a_screen_whose_monitor_went_away() {
    let across = [(1, rect(600, 0, 1400, 800))];
    let (mut windows, mut input) = laid_out(&across, &TWO_SCREENS);
    input.moved_to(at(10, 20), &windows);
    windows.dark(&[PlaceId(2)]);
    assert!(!input.brought(Goal::Screen(PlaceId(2)), &windows));
    assert!(input.brought(Goal::Window(WindowId(1)), &windows));
    assert_eq!(whole_units(&input), (799, 399));
}

#[test]
fn the_largest_piece_that_nothing_covers_is_found_as_by_looking_at_every_one() {
    const WIDE: i64 = 9;
    let piece = |left: i64, top: i64, right: i64, bottom: i64| Field {
        from: Position { x: left, y: top },
        to: Position {
            x: right,
            y: bottom,
        },
    };
    let mut dice = Dice(7);
    for _ in 0..300 {
        let mut at = || i64::try_from(dice.roll(WIDE as u64 + 4)).unwrap() - 2;
        let covers: Vec<Field> = (0..5)
            .map(|_| {
                let (a, b, c, d) = (at(), at(), at(), at());
                piece(a.min(b), c.min(d), a.max(b).min(a.min(b) + 3), c.max(d))
            })
            .collect();
        let whole = piece(0, 0, WIDE - 1, WIDE - 1);
        let bare = covers.iter().fold(vec![whole], cut);
        let mut most = 0;
        for left in 0..WIDE {
            for right in left..WIDE {
                for top in 0..WIDE {
                    for bottom in top..WIDE {
                        let one = piece(left, top, right, bottom);
                        if covers.iter().all(|cover| cover.shared(&one).is_none()) {
                            most = most.max(one.extent());
                        }
                    }
                }
            }
        }
        assert_eq!(bare.first().map_or(0, Field::extent), most, "{covers:?}");
        for one in bare {
            assert!(covers.iter().all(|cover| cover.shared(&one).is_none()));
        }
    }
}

#[test]
fn while_a_screen_shows_its_overview_no_window_hears_the_pointer_there_or_any_key() {
    let rect = |x, width| Rect {
        at: Point { x, y: 0 },
        size: Size { width, height: 400 },
    };
    let (mut windows, mut input) =
        laid_out(&[(1, rect(0, 1100)), (2, rect(1100, 300))], &TWO_SCREENS);
    let mut laid = windows.standing();
    laid.keyboard = Some(WindowId(1));
    windows.lay(laid.clone());
    input.moved_to(at(10, 10), &windows);
    assert_eq!(input.focus(), Some(WindowId(1)));
    assert_eq!(heard(&input), Some(Part::Window(WindowId(1))));
    input.pressed(MOUSE, LEFT, &windows);
    laid.overviews.insert(PlaceId(1), Overview::Open);
    windows.lay(laid.clone());
    input.follow(&windows);
    sound(&input, &windows);
    assert_eq!((input.focus(), heard(&input)), (None, None));
    assert_eq!((input.grab(), windows.active()), (None, None));
    assert_eq!(windows.looked_at(), Some(WindowId(1)));
    input.released(MOUSE, LEFT, &windows);
    input.moved_to(at(1050, 10), &windows);
    assert_eq!(heard(&input), None);
    input.moved_to(at(1200, 10), &windows);
    assert_eq!(heard(&input), Some(Part::Window(WindowId(2))));
    let pace = crate::motion::Pace::Spring { ms: 9, bounce: 0 };
    let closes = Overview::Runs {
        open: false,
        speed: 0,
        pace,
    };
    laid.overviews.insert(PlaceId(1), closes);
    windows.lay(laid);
    input.moved_to(at(1050, 10), &windows);
    assert_eq!(heard(&input), Some(Part::Window(WindowId(1))));
    assert_eq!(input.focus(), Some(WindowId(1)));
    sound(&input, &windows);
}

#[test]
fn the_pointer_starts_on_the_main_screen_and_goes_there_when_its_own_is_gone() {
    let (left, right, far) = (
        spot(1, 0, 0, 1000, 800),
        spot(2, 1000, 0, 1000, 800),
        spot(3, 2000, 0, 1000, 800),
    );
    let mut windows = Windows::new();
    windows.main_is(Some(PlaceId(2)));
    windows.screens(&[left, right, far]);
    let mut input = Input::new();
    input.follow(&windows);
    assert_eq!(input.pointer(), at(1500, 400));

    input.moved_to(at(2100, 10), &windows);
    windows.main_is(Some(PlaceId(1)));
    input.follow(&windows);
    assert_eq!(input.pointer(), at(2100, 10));
    windows.main_is(Some(PlaceId(2)));
    windows.screens(&[left, right]);
    input.follow(&windows);
    assert_eq!(input.pointer(), at(1500, 400));

    windows.main_is(Some(PlaceId(3)));
    windows.screens(&[left]);
    input.follow(&windows);
    assert_eq!(input.on(), Some(PlaceId(1)));
    sound(&input, &windows);
}

#[test]
fn a_beginning_puts_the_pointer_into_the_middle_of_the_main_screen_unless_something_holds_it() {
    let (mut windows, mut input) = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)]);
    input.moved_to(at(10, 10), &windows);
    assert!(input.starts(&windows));
    assert_eq!(input.pointer(), at(500, 400));
    windows.main_is(Some(PlaceId(2)));
    input.pressed(MOUSE, LEFT, &windows);
    assert!(!input.starts(&windows));
    assert_eq!(input.pointer(), at(500, 400));
    input.released(MOUSE, LEFT, &windows);
    assert!(input.starts(&windows));
    assert_eq!(input.pointer(), at(1500, 400));
    windows.screens(&[]);
    assert!(!input.starts(&windows));
    sound(&input, &windows);
}
