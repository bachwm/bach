use super::*;
use crate::input::{DeviceId, Goal, Input, Keep};
use crate::windows::{Laid, Owner, PopupId, Told, WindowId, Windows};

const MOUSE: DeviceId = DeviceId(1);
const LEFT: u32 = 0x110;

fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        at: Point { x, y },
        size: size(width, height),
    }
}

fn spot(place: u64, x: i32, y: i32, width: u32, height: u32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y },
        size: size(width, height),
    }
}

const BIG: u64 = 1;
const SIDE: u64 = 2;

fn two_screens() -> Windows {
    let mut windows = Windows::new();
    windows.screens(&[spot(BIG, 0, 0, 1000, 800), spot(SIDE, 1000, 100, 600, 400)]);
    windows
}

fn edges(names: &str) -> Edges {
    Edges {
        top: names.contains('t'),
        bottom: names.contains('b'),
        left: names.contains('l'),
        right: names.contains('r'),
    }
}

fn bar(names: &str, high: u32) -> PanelWish {
    PanelWish {
        size: size(0, high),
        edges: edges(names),
        zone: Zone::Takes(high),
        layer: Layer::Top,
        ..PanelWish::default()
    }
}

fn launcher() -> PanelWish {
    PanelWish {
        size: size(300, 200),
        layer: Layer::Top,
        typing: Typing::Always,
        ..PanelWish::default()
    }
}

fn opens(windows: &mut Windows, id: u64, on: u64, wish: PanelWish) -> Told {
    windows
        .open_panel(PanelId(id), Some(PlaceId(on)), None)
        .unwrap();
    windows.panel_committed(PanelId(id), wish, None).unwrap();
    draws(windows, id, wish)
}

fn draws(windows: &mut Windows, id: u64, wish: PanelWish) -> Told {
    let told = panel(windows, id).told;
    let told = windows.panel_committed(PanelId(id), wish, told).unwrap();
    assert_eq!(windows.broken(), None);
    told
}

fn panel(windows: &Windows, id: u64) -> Panel {
    let mut panels = windows.panels().iter();
    panels
        .find(|panel| panel.id == PanelId(id))
        .unwrap()
        .clone()
}

fn stands_at(windows: &Windows, id: u64) -> Rect {
    let panel = panel(windows, id);
    Rect {
        at: panel.at,
        size: panel.told.unwrap(),
    }
}

fn free(windows: &Windows, place: u64) -> Rect {
    windows.free(PlaceId(place)).unwrap()
}

fn shows(windows: &mut Windows, id: u64, width: u32, height: u32) -> Told {
    windows.open(WindowId(id)).unwrap();
    windows
        .sized(WindowId(id), Some(size(width, height)))
        .unwrap()
}

fn order(windows: &Windows) -> Vec<Part> {
    windows.drawn().iter().map(|drawn| drawn.part).collect()
}

fn w(id: u64) -> Part {
    Part::Window(WindowId(id))
}

fn p(id: u64) -> Part {
    Part::Panel(PanelId(id))
}

fn laid(stack: &[(u64, i32, i32)], keyboard: Option<u64>) -> Laid {
    Laid {
        stack: stack.iter().map(|(id, _, _)| WindowId(*id)).collect(),
        at: stack
            .iter()
            .map(|(id, x, y)| (WindowId(*id), Point { x: *x, y: *y }))
            .collect(),
        keyboard: keyboard.map(WindowId),
        ..Laid::default()
    }
}

fn at(x: i64, y: i64) -> Position {
    Position {
        x: x * UNIT,
        y: y * UNIT,
    }
}

#[test]
fn bars_take_room_from_their_edges_one_after_the_other() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    opens(&mut windows, 2, BIG, bar("tlr", 20));
    opens(&mut windows, 3, BIG, bar("blr", 40));
    let dock = PanelWish {
        size: size(50, 0),
        edges: edges("tbl"),
        zone: Zone::Takes(50),
        ..bar("", 0)
    };
    opens(&mut windows, 4, BIG, dock);
    assert_eq!(stands_at(&windows, 1), rect(0, 0, 1000, 30));
    assert_eq!(stands_at(&windows, 2), rect(0, 30, 1000, 20));
    assert_eq!(stands_at(&windows, 3), rect(0, 760, 1000, 40));
    assert_eq!(stands_at(&windows, 4), rect(0, 50, 50, 710));
    assert_eq!(free(&windows, BIG), rect(50, 50, 950, 710));
    assert_eq!(free(&windows, SIDE), rect(0, 0, 600, 400));
}

#[test]
fn a_higher_layer_takes_its_edge_first_and_margins_count() {
    let mut windows = two_screens();
    let mut wish = bar("tlr", 30);
    wish.margin = Margin {
        top: 5,
        bottom: 99,
        left: 10,
        right: 20,
    };
    opens(&mut windows, 1, BIG, wish);
    let mut over = bar("tlr", 20);
    over.layer = Layer::Overlay;
    opens(&mut windows, 2, BIG, over);
    assert_eq!(stands_at(&windows, 2), rect(0, 0, 1000, 20));
    assert_eq!(stands_at(&windows, 1), rect(10, 25, 970, 30));
    assert_eq!(free(&windows, BIG), rect(0, 55, 1000, 745));
}

#[test]
fn what_takes_no_room_stands_in_what_is_left_or_ignores_it() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, launcher());
    let note = PanelWish {
        size: size(200, 80),
        edges: edges("tr"),
        margin: Margin {
            top: 10,
            right: 15,
            ..Margin::default()
        },
        layer: Layer::Top,
        ..PanelWish::default()
    };
    opens(&mut windows, 2, BIG, note);
    let wallpaper = PanelWish {
        edges: edges("tblr"),
        zone: Zone::Ignores,
        ..PanelWish::default()
    };
    opens(&mut windows, 3, BIG, wallpaper);
    let widget = PanelWish {
        size: size(100, 60),
        edges: edges("bl"),
        zone: Zone::Avoids,
        ..PanelWish::default()
    };
    opens(&mut windows, 4, BIG, widget);
    opens(&mut windows, 5, BIG, bar("tlr", 30));
    opens(&mut windows, 6, BIG, bar("blr", 50));
    assert_eq!(free(&windows, BIG), rect(0, 30, 1000, 720));
    assert_eq!(stands_at(&windows, 1), rect(350, 290, 300, 200));
    assert_eq!(stands_at(&windows, 2), rect(785, 40, 200, 80));
    assert_eq!(stands_at(&windows, 3), rect(0, 0, 1000, 800));
    assert_eq!(stands_at(&windows, 4), rect(0, 690, 100, 60));
}

#[test]
fn a_panel_held_by_both_edges_with_a_size_of_its_own_stands_in_the_middle() {
    let mut windows = two_screens();
    let mut wish = bar("tlr", 30);
    wish.size = size(400, 30);
    wish.margin.left = 70;
    opens(&mut windows, 1, BIG, wish);
    assert_eq!(stands_at(&windows, 1), rect(300, 0, 400, 30));
    assert_eq!(free(&windows, BIG), rect(0, 30, 1000, 770));
}

#[test]
fn room_is_taken_only_while_the_bar_is_drawn() {
    let mut windows = two_screens();
    windows
        .open_panel(PanelId(1), Some(PlaceId(BIG)), None)
        .unwrap();
    let wish = bar("blr", 30);
    windows.panel_committed(PanelId(1), wish, None).unwrap();
    assert_eq!(stands_at(&windows, 1), rect(0, 770, 1000, 30));
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 800));
    assert_eq!(windows.drawn(), []);
    draws(&mut windows, 1, wish);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 770));
    windows
        .panel_committed(PanelId(1), PanelWish::default(), None)
        .unwrap();
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 800));
    draws(&mut windows, 1, wish);
    windows.close_panels(&[PanelId(1)]);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 800));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_panel_in_a_corner_takes_room_only_from_the_side_it_names() {
    let mut windows = two_screens();
    let mut wish = bar("tl", 30);
    wish.size = size(100, 30);
    opens(&mut windows, 1, BIG, wish);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 800));
    wish.side = Some(Side::Left);
    draws(&mut windows, 1, wish);
    assert_eq!(free(&windows, BIG), rect(30, 0, 970, 800));
    wish.side = Some(Side::Right);
    draws(&mut windows, 1, wish);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 800));
    wish.edges = edges("tblr");
    wish.side = None;
    draws(&mut windows, 1, wish);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 800));
}

#[test]
fn bars_leave_at_least_half_of_the_screen() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 400));
    assert_eq!(free(&windows, BIG), rect(0, 400, 1000, 400));
    opens(&mut windows, 2, BIG, bar("blr", 1));
    assert_eq!(free(&windows, BIG), rect(0, 400, 1000, 400));
    let mut huge = bar("lt", u32::MAX);
    huge.margin.top = i32::MAX;
    huge.side = Some(Side::Top);
    opens(&mut windows, 3, SIDE, huge);
    assert_eq!(free(&windows, SIDE), rect(0, 0, 600, 400));
    huge.margin.top = i32::MIN;
    huge.zone = Zone::Takes(10);
    draws(&mut windows, 3, huge);
    assert_eq!(free(&windows, SIDE), rect(0, 0, 600, 400));
}

#[test]
fn margins_wider_than_the_screen_leave_one_unit() {
    let mut windows = two_screens();
    let mut wish = bar("tlr", 30);
    wish.margin.left = 700;
    wish.margin.right = 700;
    opens(&mut windows, 1, BIG, wish);
    assert_eq!(stands_at(&windows, 1), rect(700, 0, 1, 30));
}

#[test]
fn layers_stand_under_and_over_the_windows() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    let layered = |layer| PanelWish {
        size: size(50, 50),
        layer,
        ..PanelWish::default()
    };
    opens(&mut windows, 1, BIG, layered(Layer::Overlay));
    opens(&mut windows, 2, BIG, layered(Layer::Top));
    opens(&mut windows, 3, BIG, layered(Layer::Bottom));
    opens(&mut windows, 4, BIG, layered(Layer::Background));
    opens(&mut windows, 5, SIDE, layered(Layer::Top));
    let popup = PopupId(1);
    windows.pop(popup, w(1), rect(5, 5, 20, 20)).unwrap();
    assert_eq!(
        order(&windows),
        [p(4), p(3), w(1), Part::Popup(popup), p(2), p(5), p(1)]
    );
}

#[test]
fn a_window_over_the_whole_screen_hides_the_bars_of_that_screen_only() {
    let mut windows = two_screens();
    for (id, on) in [(1, BIG), (2, SIDE)] {
        opens(&mut windows, id, on, bar("tlr", 30));
    }
    let mut note = launcher();
    note.typing = Typing::Never;
    note.layer = Layer::Overlay;
    opens(&mut windows, 3, BIG, note);
    shows(&mut windows, 1, 300, 300);
    shows(&mut windows, 2, 1000, 800);
    shows(&mut windows, 3, 100, 100);
    windows.lay(laid(&[(1, 10, 40), (2, 0, 0), (3, 50, 50)], None));
    assert_eq!(order(&windows), [w(1), p(1), w(2), w(3), p(2), p(3)]);
    windows.lay(laid(&[(1, 10, 40), (2, 0, 1), (3, 50, 50)], None));
    assert_eq!(order(&windows), [w(1), w(2), w(3), p(1), p(2), p(3)]);
}

#[test]
fn a_window_kept_on_its_screen_hides_no_bar_of_the_screen_it_lies_over() {
    let mut windows = two_screens();
    opens(&mut windows, 1, SIDE, bar("tlr", 30));
    shows(&mut windows, 1, 1000, 800);
    let mut said = laid(&[(1, 1000, 0)], None);
    windows.lay(said.clone());
    assert_eq!(order(&windows), [p(1), w(1)]);
    said.only_on.insert(WindowId(1), PlaceId(BIG));
    windows.lay(said);
    assert_eq!(order(&windows), [w(1), p(1)]);
}

#[test]
fn a_launcher_with_the_keyboard_is_never_hidden_by_a_window() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 1000, 800);
    windows.lay(laid(&[(1, 0, 0)], Some(1)));
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    opens(&mut windows, 2, BIG, launcher());
    assert_eq!(windows.typed(), Some(PanelId(2)));
    assert_eq!(order(&windows), [p(1), w(1), p(2)]);
}

#[test]
fn a_new_bar_moves_the_windows_of_safe_mode_out_of_its_way() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 1000, 100);
    shows(&mut windows, 2, 200, 800);
    let told = opens(&mut windows, 1, BIG, bar("tlr", 30));
    let asked: Vec<(WindowId, Size)> = told.asks.iter().map(|ask| (ask.window, ask.size)).collect();
    assert_eq!(asked, [(WindowId(2), size(200, 770))]);
    let place = |windows: &Windows, id| windows.get(WindowId(id)).unwrap().place;
    assert_eq!(
        place(&windows, 2),
        Some((PlaceId(BIG), Point { x: 400, y: 30 }))
    );
    assert_eq!(
        place(&windows, 1),
        Some((PlaceId(BIG), Point { x: 0, y: 350 }))
    );
    assert_eq!(windows.room(WindowId(1)), Some(size(1000, 770)));
    opens(&mut windows, 2, BIG, bar("tlr", 330));
    assert_eq!(
        place(&windows, 1),
        Some((PlaceId(BIG), Point { x: 0, y: 530 }))
    );
}

#[test]
fn a_bar_moves_no_window_that_a_window_manager_placed() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 1000, 800);
    windows.lay(laid(&[(1, 0, 0)], Some(1)));
    let told = opens(&mut windows, 1, BIG, bar("tlr", 30));
    assert_eq!(told, Told::default());
    assert_eq!(windows.drawn()[1].at, Point { x: 0, y: 0 });
    assert_eq!(windows.room(WindowId(1)), Some(size(1000, 770)));
}

#[test]
fn a_menu_keeps_clear_of_the_bars_unless_its_window_covers_them() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    shows(&mut windows, 1, 200, 100);
    assert_eq!(windows.within(w(1)), Some(rect(-400, -335, 1000, 770)));
    shows(&mut windows, 2, 1000, 800);
    windows.lay(laid(&[(2, 0, 0)], Some(2)));
    assert_eq!(windows.within(w(2)), Some(rect(0, 0, 1000, 800)));
}

#[test]
fn a_launcher_has_the_keyboard_while_it_is_drawn() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    assert_eq!(windows.active(), Some(WindowId(1)));
    opens(&mut windows, 1, BIG, launcher());
    assert_eq!(
        (windows.typed(), windows.active()),
        (Some(PanelId(1)), None)
    );
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    shows(&mut windows, 2, 100, 100);
    assert_eq!(windows.typed(), Some(PanelId(1)));
    opens(&mut windows, 2, SIDE, launcher());
    assert_eq!(windows.typed(), Some(PanelId(2)));
    let mut over = launcher();
    over.layer = Layer::Overlay;
    draws(&mut windows, 1, over);
    assert_eq!(windows.typed(), Some(PanelId(1)));
    windows.screens(&[spot(SIDE, 0, 0, 600, 400)]);
    assert_eq!(windows.typed(), Some(PanelId(2)));
    windows.close_panels(&[PanelId(2)]);
    assert_eq!(windows.typed(), None);
    assert_eq!(windows.active(), Some(WindowId(2)));
}

#[test]
fn a_panel_under_the_windows_gets_the_keyboard_only_by_a_click() {
    let mut windows = two_screens();
    let mut wish = launcher();
    wish.layer = Layer::Bottom;
    opens(&mut windows, 1, BIG, wish);
    assert_eq!(windows.typed(), None);
    windows.clicked(Some(p(1)));
    assert_eq!(windows.typed(), Some(PanelId(1)));
}

#[test]
fn a_clicked_panel_has_the_keyboard_until_the_person_goes_elsewhere() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    shows(&mut windows, 2, 200, 200);
    windows.lay(laid(&[(1, 0, 0), (2, 300, 0)], Some(1)));
    let mut wish = launcher();
    wish.typing = Typing::WhenClicked;
    opens(&mut windows, 1, BIG, wish);
    opens(&mut windows, 2, BIG, bar("tlr", 30));
    assert_eq!(windows.typed(), None);
    let click = |windows: &mut Windows, part| {
        windows.clicked(part);
        windows.typed()
    };
    assert_eq!(click(&mut windows, Some(p(1))), Some(PanelId(1)));
    assert_eq!(click(&mut windows, Some(p(2))), Some(PanelId(1)));
    windows.lay(laid(&[(2, 300, 0), (1, 0, 0)], Some(1)));
    windows.lay_keyboard(Some(WindowId(1)));
    assert_eq!(windows.typed(), Some(PanelId(1)));
    windows.lay_keyboard(Some(WindowId(2)));
    assert_eq!(windows.typed(), None);
    assert_eq!(click(&mut windows, Some(p(1))), Some(PanelId(1)));
    windows.lay(laid(&[(2, 300, 0), (1, 0, 0)], Some(1)));
    assert_eq!(windows.typed(), None);
    assert_eq!(click(&mut windows, Some(p(1))), Some(PanelId(1)));
    assert_eq!(click(&mut windows, Some(w(1))), None);
    assert_eq!(click(&mut windows, Some(p(1))), Some(PanelId(1)));
    assert_eq!(click(&mut windows, None), None);
    assert_eq!(click(&mut windows, Some(p(1))), Some(PanelId(1)));
    wish.typing = Typing::Never;
    draws(&mut windows, 1, wish);
    assert_eq!(windows.typed(), None);
    wish.typing = Typing::WhenClicked;
    draws(&mut windows, 1, wish);
    assert_eq!(windows.typed(), None);
}

#[test]
fn in_safe_mode_a_window_that_comes_up_takes_the_keyboard_from_a_clicked_panel() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    shows(&mut windows, 2, 200, 200);
    let mut wish = launcher();
    wish.typing = Typing::WhenClicked;
    opens(&mut windows, 1, BIG, wish);
    for how in 0..4 {
        windows.clicked(Some(p(1)));
        assert_eq!(windows.typed(), Some(PanelId(1)));
        match how {
            0 => assert!(windows.raise(WindowId(1))),
            1 => assert!(windows.bring_up(WindowId(2))),
            2 => assert!(windows.next_up().is_some()),
            _ => assert_eq!(shows(&mut windows, 3, 50, 50), Told::default()),
        }
        assert_eq!(windows.typed(), None, "{how}");
    }
    windows.clicked(Some(p(1)));
    assert!(windows.raise(WindowId(3)));
    windows.close(WindowId(1)).unwrap();
    assert_eq!(windows.typed(), Some(PanelId(1)));
}

#[test]
fn a_launcher_that_lets_go_of_the_keyboard_keeps_it_until_a_click_elsewhere() {
    let mut windows = two_screens();
    let mut wish = launcher();
    opens(&mut windows, 1, BIG, wish);
    wish.typing = Typing::WhenClicked;
    draws(&mut windows, 1, wish);
    assert_eq!(windows.typed(), Some(PanelId(1)));
    windows.clicked(None);
    assert_eq!(windows.typed(), None);
}

#[test]
fn a_panel_that_names_no_screen_opens_where_the_person_is() {
    let mut windows = two_screens();
    let on = |windows: &Windows, id| panel(windows, id).on;
    windows
        .open_panel(PanelId(1), None, Some(PlaceId(SIDE)))
        .unwrap();
    assert_eq!(on(&windows, 1), Some(PlaceId(SIDE)));
    windows
        .open_panel(PanelId(2), None, Some(PlaceId(7)))
        .unwrap();
    assert_eq!(on(&windows, 2), Some(PlaceId(BIG)));
    shows(&mut windows, 1, 200, 200);
    windows.lay(laid(&[(1, 1100, 150)], Some(1)));
    windows
        .open_panel(PanelId(3), None, Some(PlaceId(BIG)))
        .unwrap();
    assert_eq!(on(&windows, 3), Some(PlaceId(SIDE)));
}

#[test]
fn a_panel_that_names_no_screen_opens_on_the_first_when_nothing_says_where_the_person_is() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    windows.lay(laid(&[(1, 1100, 150)], None));
    windows.open_panel(PanelId(1), None, None).unwrap();
    assert_eq!(panel(&windows, 1).on, Some(PlaceId(BIG)));
}

#[test]
fn a_panel_opens_beside_the_one_that_has_the_keyboard_and_not_beside_the_window_behind() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    let mut wish = launcher();
    wish.typing = Typing::WhenClicked;
    opens(&mut windows, 1, SIDE, wish);
    windows.clicked(Some(p(1)));
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    for (id, near) in [(2, SIDE), (3, BIG)] {
        windows
            .open_panel(PanelId(id), None, Some(PlaceId(near)))
            .unwrap();
        assert_eq!(panel(&windows, id).on, Some(PlaceId(SIDE)));
    }
    windows.close_panels(&[PanelId(1)]);
    windows
        .open_panel(PanelId(4), None, Some(PlaceId(SIDE)))
        .unwrap();
    assert_eq!(panel(&windows, 4).on, Some(PlaceId(BIG)));
}

#[test]
fn a_panel_left_on_a_dark_screen_by_mistake_is_found() {
    let lit = [spot(BIG, 0, 0, 1000, 800)];
    let mut panels = Panels::default();
    for (id, named) in [(1, true), (2, false)] {
        panels
            .open(PanelId(id), Some(PlaceId(SIDE)), named)
            .unwrap();
    }
    panels.arrange(&lit, Some(PlaceId(BIG)));
    assert!(!panels.broken(&lit));
    panels.list[1].on = Some(PlaceId(SIDE));
    assert!(panels.broken(&lit));
    panels.arrange(&[], None);
    assert!(!panels.broken(&[]));
}

#[test]
fn a_clicked_panel_lets_go_when_a_placed_window_draws_its_first_picture() {
    let mut windows = two_screens();
    let mut wish = launcher();
    wish.typing = Typing::WhenClicked;
    opens(&mut windows, 1, BIG, wish);
    windows.clicked(Some(p(1)));
    windows.open(WindowId(1)).unwrap();
    windows.lay(laid(&[(1, 10, 10)], Some(1)));
    assert_eq!(windows.typed(), Some(PanelId(1)));
    windows.sized(WindowId(1), Some(size(200, 100))).unwrap();
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    assert_eq!(windows.typed(), None);
    windows.clicked(Some(p(1)));
    windows.sized(WindowId(1), Some(size(210, 100))).unwrap();
    assert_eq!(windows.typed(), Some(PanelId(1)));
}

#[test]
fn a_launcher_has_the_keyboard_only_while_some_of_it_is_on_its_screen() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 300, 200);
    let mut wish = launcher();
    wish.edges = edges("tl");
    opens(&mut windows, 1, BIG, wish);
    for (left, top, typed) in [
        (0, 799, true),
        (0, 800, false),
        (999, 0, true),
        (1000, 0, false),
        (-299, 0, true),
        (-300, 0, false),
        (0, -199, true),
        (0, -200, false),
        (0, 0, true),
    ] {
        wish.margin.left = left;
        wish.margin.top = top;
        draws(&mut windows, 1, wish);
        draws(&mut windows, 1, wish);
        assert_eq!(windows.typed(), typed.then_some(PanelId(1)), "{left} {top}");
        assert_eq!(
            windows.active(),
            (!typed).then_some(WindowId(1)),
            "{left} {top}"
        );
    }
    wish.typing = Typing::WhenClicked;
    draws(&mut windows, 1, wish);
    windows.clicked(Some(p(1)));
    assert_eq!(windows.typed(), Some(PanelId(1)));
    wish.margin.top = 800;
    draws(&mut windows, 1, wish);
    assert_eq!(windows.typed(), None);
}

#[test]
fn a_panel_in_a_corner_that_asks_for_room_gets_none_and_keeps_clear_of_the_bars() {
    let mut corner = bar("tl", 30);
    corner.size = size(100, 30);
    for corner_first in [true, false] {
        let mut windows = two_screens();
        if corner_first {
            opens(&mut windows, 1, BIG, corner);
            opens(&mut windows, 2, BIG, bar("tlr", 30));
        } else {
            opens(&mut windows, 2, BIG, bar("tlr", 30));
            opens(&mut windows, 1, BIG, corner);
        }
        assert_eq!(stands_at(&windows, 2), rect(0, 0, 1000, 30));
        assert_eq!(stands_at(&windows, 1), rect(0, 30, 100, 30));
        assert_eq!(free(&windows, BIG), rect(0, 30, 1000, 770));
    }
}

#[test]
fn the_window_manager_chooses_the_screen_of_a_panel_that_names_none() {
    let mut windows = two_screens();
    let on = |windows: &Windows, id| panel(windows, id).on;
    shows(&mut windows, 1, 200, 200);
    windows.lay(laid(&[(1, 1100, 150)], Some(1)));
    windows.lay_panels_on(Some(PlaceId(BIG)));
    windows
        .open_panel(PanelId(1), None, Some(PlaceId(SIDE)))
        .unwrap();
    assert_eq!(on(&windows, 1), Some(PlaceId(BIG)));
    windows
        .open_panel(PanelId(2), Some(PlaceId(SIDE)), None)
        .unwrap();
    assert_eq!(on(&windows, 2), Some(PlaceId(SIDE)));
    let mut again = laid(&[(1, 1100, 150)], None);
    again.panels_on = Some(PlaceId(SIDE));
    windows.lay(again);
    windows
        .open_panel(PanelId(3), None, Some(PlaceId(BIG)))
        .unwrap();
    assert_eq!(on(&windows, 3), Some(PlaceId(SIDE)));
    windows.lay_panels_on(Some(PlaceId(7)));
    windows
        .open_panel(PanelId(4), None, Some(PlaceId(SIDE)))
        .unwrap();
    assert_eq!(on(&windows, 4), Some(PlaceId(SIDE)));
    windows.lay_panels_on(Some(PlaceId(BIG)));
    windows.unlay();
    windows
        .open_panel(PanelId(5), None, Some(PlaceId(SIDE)))
        .unwrap();
    assert_eq!(on(&windows, 5), Some(PlaceId(SIDE)));
}

#[test]
fn a_panel_opens_beside_the_keyboard_when_the_window_manager_chose_a_dark_screen() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 200, 200);
    shows(&mut windows, 2, 200, 200);
    windows.lay(laid(&[(1, 100, 100), (2, 1100, 150)], Some(2)));
    windows.lay_panels_on(Some(PlaceId(7)));
    windows.open_panel(PanelId(1), None, None).unwrap();
    assert_eq!(panel(&windows, 1).on, Some(PlaceId(SIDE)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_launcher_never_opens_on_a_dark_screen_that_keeps_its_spot_while_another_is_lit() {
    let mut windows = two_screens();
    let on = |windows: &Windows, id| panel(windows, id).on;
    shows(&mut windows, 1, 200, 200);
    windows.lay(laid(&[(1, 1100, 150)], Some(1)));
    windows.lay_panels_on(Some(PlaceId(SIDE)));
    windows.dark(&[PlaceId(SIDE)]);
    windows.open_panel(PanelId(1), None, None).unwrap();
    assert_eq!(on(&windows, 1), Some(PlaceId(BIG)));
    windows.dark(&[PlaceId(BIG)]);
    windows.lay_panels_on(None);
    windows.lay_keyboard(None);
    windows
        .open_panel(PanelId(2), None, Some(PlaceId(BIG)))
        .unwrap();
    assert_eq!(on(&windows, 2), Some(PlaceId(SIDE)));
    windows
        .open_panel(PanelId(3), Some(PlaceId(BIG)), None)
        .unwrap();
    assert_eq!(on(&windows, 3), Some(PlaceId(BIG)));
    windows.dark(&[PlaceId(BIG), PlaceId(SIDE)]);
    windows.open_panel(PanelId(4), None, None).unwrap();
    assert_eq!(on(&windows, 4), Some(PlaceId(BIG)));
    windows.dark(&[]);
    windows.lay_panels_on(Some(PlaceId(SIDE)));
    windows.open_panel(PanelId(5), None, None).unwrap();
    assert_eq!(on(&windows, 5), Some(PlaceId(SIDE)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn when_its_screen_goes_a_panel_that_named_it_waits_and_another_moves() {
    let mut windows = two_screens();
    opens(&mut windows, 1, SIDE, bar("tlr", 30));
    windows
        .open_panel(PanelId(2), None, Some(PlaceId(SIDE)))
        .unwrap();
    draws(&mut windows, 2, launcher());
    draws(&mut windows, 2, launcher());
    let both = windows.lit().to_vec();
    windows.screens(&both[..1]);
    assert_eq!(order(&windows), [p(2)]);
    assert_eq!(stands_at(&windows, 2), rect(350, 300, 300, 200));
    assert_eq!(panel(&windows, 1).on, Some(PlaceId(SIDE)));
    windows.screens(&[]);
    assert_eq!(windows.drawn(), []);
    assert_eq!((windows.typed(), windows.broken()), (None, None));
    windows.screens(&both);
    assert_eq!(order(&windows), [p(1), p(2)]);
    assert_eq!(free(&windows, SIDE), rect(0, 30, 600, 370));
}

#[test]
fn panels_that_go_together_make_no_window_smaller_on_the_way() {
    let mut windows = Windows::new();
    windows.screens(&[spot(BIG, 0, 0, 1000, 600)]);
    shows(&mut windows, 1, 800, 500);
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    opens(&mut windows, 2, BIG, bar("blr", 300));
    assert_eq!(free(&windows, BIG), rect(0, 30, 1000, 570));
    let mut one = windows.clone();
    assert_eq!(one.close_panels(&[PanelId(1)]).asks.len(), 1);
    let told = windows.close_panels(&[PanelId(1), PanelId(2)]);
    assert_eq!(told.asks, []);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 600));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_panel_that_goes_with_its_screen_takes_no_room_on_the_new_one() {
    let mut windows = Windows::new();
    windows.screens(&[spot(BIG, 0, 0, 1280, 720)]);
    shows(&mut windows, 1, 800, 590);
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    let smaller = [spot(BIG, 0, 0, 1000, 600)];
    let mut kept = windows.clone();
    assert_eq!(kept.screens(&smaller).asks.len(), 1);
    let told = windows.screens_without(&smaller, &[PanelId(1), PanelId(9)]);
    assert_eq!(told.asks, []);
    assert_eq!(windows.panels(), []);
    assert_eq!(free(&windows, BIG), rect(0, 0, 1000, 600));
    assert_eq!(windows.broken(), None);
}

#[test]
fn with_no_screen_a_panel_waits_for_the_first_one() {
    let mut windows = Windows::new();
    windows.open_panel(PanelId(1), None, None).unwrap();
    windows
        .panel_committed(PanelId(1), launcher(), None)
        .unwrap();
    assert_eq!(
        (panel(&windows, 1).on, panel(&windows, 1).told),
        (None, None)
    );
    windows.screens(&[spot(3, 0, 0, 500, 500)]);
    assert_eq!(stands_at(&windows, 1), rect(100, 150, 300, 200));
    assert_eq!(windows.broken(), None);
}

#[test]
fn what_cannot_be_is_refused() {
    let mut windows = two_screens();
    windows.open_panel(PanelId(1), None, None).unwrap();
    assert_eq!(
        windows.open_panel(PanelId(1), None, None),
        Err(Refused::Known)
    );
    assert_eq!(windows.close_panels(&[PanelId(2)]), Told::default());
    assert_eq!(windows.panels().len(), 1);
    let commit =
        |windows: &mut Windows, id, size| windows.panel_committed(PanelId(id), launcher(), size);
    assert_eq!(commit(&mut windows, 2, None), Err(Refused::Unknown));
    let nothing = Some(size(0, 5));
    assert_eq!(commit(&mut windows, 1, nothing), Err(Refused::Empty));
    for id in 2..=PANELS as u64 {
        windows.open_panel(PanelId(id), None, None).unwrap();
    }
    assert_eq!(
        windows.open_panel(PanelId(1000), None, None),
        Err(Refused::Full)
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn the_pointer_reaches_a_panel_only_where_it_listens() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 1000, 800);
    windows.lay(laid(&[(1, 0, 1)], Some(1)));
    let wish = launcher();
    opens(&mut windows, 1, BIG, wish);
    let mut input = Input::new();
    input.moved_to(at(500, 400), &windows);
    let under = |input: &Input| input.under().map(|under| under.part);
    assert_eq!(under(&input), Some(p(1)));
    assert_eq!(input.under().unwrap().at, at(150, 100));
    assert_eq!(input.keyed(), Some(p(1)));
    let child = |at: Point, parts| Listens {
        area: Rect {
            at,
            size: size(20, 20),
        },
        parts,
    };
    let (over, beside) = (Point { x: 140, y: 90 }, Point { x: 200, y: 90 });
    let hole = vec![(true, rect(0, 0, 20, 20)), (false, rect(5, 5, 10, 10))];
    for (listens, heard) in [
        (vec![], false),
        (vec![child(over, None)], true),
        (vec![child(beside, None)], false),
        (vec![child(over, Some(vec![]))], false),
        (vec![child(over, Some(hole.clone()))], false),
        (
            vec![child(over, None), child(over, Some(hole.clone()))],
            true,
        ),
        (vec![child(over, Some(hole)), child(over, None)], true),
        (
            vec![child(over, Some(vec![(true, rect(-140, -90, 300, 200))]))],
            true,
        ),
        (
            vec![child(beside, Some(vec![(true, rect(-200, -90, 300, 200))]))],
            false,
        ),
    ] {
        windows.panel_listens(PanelId(1), listens);
        input.follow(&windows);
        assert_eq!(under(&input), Some(if heard { p(1) } else { w(1) }));
        assert_eq!(input.broken(&windows), None);
    }
    let out = |x, y| vec![child(Point { x, y }, None)];
    windows.panel_listens(PanelId(1), [out(-10, 190), out(640, 0)].concat());
    for (to, heard, local) in [
        (at(345, 505), true, at(-5, 205)),
        (at(345, 485), false, at(345, 484)),
        (at(365, 505), false, at(365, 504)),
        (at(995, 305), true, at(645, 5)),
        (at(1005, 305), false, at(0, 0)),
    ] {
        input.moved_to(to, &windows);
        let found = input.under().map(|under| (under.part, under.at));
        let wanted = match (heard, to.x < at(1000, 0).x) {
            (true, _) => Some((p(1), local)),
            (false, true) => Some((w(1), local)),
            (false, false) => None,
        };
        assert_eq!(found, wanted);
        assert_eq!(input.broken(&windows), None);
    }
    input.moved_to(at(500, 400), &windows);
    for (parts, heard) in [
        (vec![], false),
        (vec![(true, rect(0, 0, 151, 101))], true),
        (vec![(true, rect(0, 0, 150, 101))], false),
        (vec![(true, rect(0, 0, 151, 100))], false),
        (vec![(true, rect(151, 0, 10, 200))], false),
        (
            vec![
                (true, rect(0, 0, 300, 200)),
                (false, rect(100, 50, 100, 100)),
            ],
            false,
        ),
    ] {
        let area = rect(0, 0, 300, 200);
        let parts = Some(parts);
        windows.panel_listens(PanelId(1), vec![Listens { area, parts }]);
        input.follow(&windows);
        assert_eq!(under(&input), Some(if heard { p(1) } else { w(1) }));
        assert_eq!(input.broken(&windows), None);
    }
}

#[test]
fn a_panel_that_hangs_over_its_screen_is_not_heard_on_the_next() {
    let mut windows = two_screens();
    let mut wish = launcher();
    wish.size = size(300, 200);
    wish.edges = edges("r");
    wish.margin.right = -100;
    opens(&mut windows, 1, BIG, wish);
    let mut input = Input::new();
    input.moved_to(at(990, 400), &windows);
    assert_eq!(input.under().map(|under| under.part), Some(p(1)));
    assert!(input.keep(Keep::Still, &windows));
    assert!(input.stands_still());
    input.moved_to(at(1010, 400), &windows);
    assert_eq!(input.under(), None);
    assert_eq!(input.kept(), None);
    assert!(!input.stands_still());
    assert_eq!(input.broken(&windows), None);
}

#[test]
fn who_keeps_the_pointer_hears_it_also_where_a_panel_lies_over_it() {
    for how in [Keep::Still, Keep::Inside] {
        let mut windows = two_screens();
        shows(&mut windows, 1, 600, 400);
        let mut input = Input::new();
        input.moved_to(at(500, 400), &windows);
        assert!(input.keep(how, &windows));
        let mut note = launcher();
        note.typing = Typing::WhenClicked;
        opens(&mut windows, 1, BIG, note);
        input.moved(at(20, 30), &windows);
        assert_eq!(input.kept(), Some(w(1)));
        assert_eq!(input.under().map(|under| under.part), Some(w(1)));
        assert_eq!(input.pointer(), at(520, 430));
        assert_eq!(input.broken(&windows), None);
        input.keeps_no_more(&windows);
        assert_eq!(input.under().map(|under| under.part), Some(p(1)));
        assert!(!input.keep(how, &windows));
        windows.clicked(Some(p(1)));
        assert!(input.keep(how, &windows));
        assert_eq!(input.kept(), Some(p(1)));
        assert_eq!(input.broken(&windows), None);
        windows.clicked(Some(w(1)));
        input.follow(&windows);
        assert_eq!(input.kept(), None);
        assert_eq!(input.broken(&windows), None);
    }
}

#[test]
fn a_launcher_closes_the_menus_and_none_opens_under_it() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 400, 300);
    windows.pop(PopupId(1), w(1), rect(5, 5, 50, 50)).unwrap();
    let mut input = Input::new();
    assert!(input.menu(PopupId(1), &windows));
    opens(&mut windows, 1, BIG, launcher());
    input.follow(&windows);
    assert_eq!(input.menus(), []);
    assert_eq!(input.dismissed(), [PopupId(1)]);
    assert!(!input.menu(PopupId(1), &windows));
    windows.close_panels(&[PanelId(1)]);
    assert!(input.menu(PopupId(1), &windows));
    assert_eq!(input.broken(&windows), None);
}

#[test]
fn a_menu_is_heard_with_its_window_and_not_with_the_bar_above_it() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    shows(&mut windows, 1, 400, 300);
    windows.lay(laid(&[(1, 0, 10)], Some(1)));
    windows.pop(PopupId(1), w(1), rect(5, 5, 50, 50)).unwrap();
    let mut input = Input::new();
    assert!(input.menu(PopupId(1), &windows));
    input.moved_to(at(300, 20), &windows);
    assert_eq!(input.under().map(|under| under.part), Some(w(1)));
    assert_eq!(input.broken(&windows), None);
}

#[test]
fn a_press_on_a_panel_raises_no_window_and_holds_the_pointer() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 300, 200);
    let mut wish = launcher();
    wish.typing = Typing::WhenClicked;
    opens(&mut windows, 1, BIG, wish);
    let mut input = Input::new();
    input.moved_to(at(500, 400), &windows);
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!(press.raise, None);
    assert_eq!(press.to.map(|under| under.part), Some(p(1)));
    input.moved_to(at(10, 10), &windows);
    assert_eq!(input.under().map(|under| under.part), Some(p(1)));
    windows.close_panels(&[PanelId(1)]);
    input.follow(&windows);
    assert_eq!(input.grab(), None);
    assert_eq!(input.broken(&windows), None);
}

fn popup(id: u64) -> Part {
    Part::Popup(PopupId(id))
}

fn drawn_at(windows: &Windows, part: Part) -> Option<(PlaceId, Rect)> {
    let drawn = windows.drawn();
    let drawn = drawn.iter().find(|drawn| drawn.part == part)?;
    let (at, size) = (drawn.at, drawn.size);
    Some((drawn.on, Rect { at, size }))
}

#[test]
fn a_popup_of_a_bar_stands_over_every_window_and_panel() {
    let mut windows = two_screens();
    let mut low = bar("tlr", 30);
    low.layer = Layer::Bottom;
    opens(&mut windows, 1, SIDE, low);
    let mut over = launcher();
    over.typing = Typing::Never;
    opens(&mut windows, 2, SIDE, over);
    shows(&mut windows, 1, 500, 300);
    windows.pop(PopupId(1), p(1), rect(10, 30, 60, 80)).unwrap();
    windows
        .pop(PopupId(2), popup(1), rect(60, 5, 20, 20))
        .unwrap();
    assert_eq!(order(&windows), [p(1), w(1), p(2), popup(1), popup(2)]);
    let corner = drawn_at(&windows, p(1)).unwrap().1.at;
    let place = PlaceId(SIDE);
    let first = rect(corner.x + 10, corner.y + 30, 60, 80);
    assert_eq!(drawn_at(&windows, popup(1)), Some((place, first)));
    let second = rect(corner.x + 70, corner.y + 35, 20, 20);
    assert_eq!(drawn_at(&windows, popup(2)), Some((place, second)));
    assert!(
        windows
            .drawn()
            .iter()
            .all(|drawn| drawn.confined
                == matches!(windows.owner(drawn.part), Some(Owner::Panel(_))))
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_popup_of_a_bar_may_use_the_whole_screen_of_the_bar() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    opens(&mut windows, 2, BIG, bar("blr", 40));
    let big = windows.lit()[0].size;
    let up = i32::try_from(big.height).unwrap() - 40;
    assert_eq!(
        windows.within(p(1)),
        Some(rect(0, 0, big.width, big.height))
    );
    assert_eq!(
        windows.within(p(2)),
        Some(rect(0, -up, big.width, big.height))
    );
    windows
        .pop(PopupId(1), p(2), rect(20, -100, 50, 100))
        .unwrap();
    assert_eq!(
        windows.within(popup(1)),
        Some(rect(-20, 100 - up, big.width, big.height))
    );
}

#[test]
fn a_popup_needs_a_panel_that_is_drawn() {
    let mut windows = two_screens();
    let at = rect(0, 0, 10, 10);
    assert_eq!(windows.pop(PopupId(1), p(1), at), Err(Refused::Unknown));
    windows
        .open_panel(PanelId(1), Some(PlaceId(BIG)), None)
        .unwrap();
    assert_eq!(windows.within(p(1)), None);
    assert_eq!(windows.pop(PopupId(1), p(1), at), Err(Refused::Unseen));
    draws(&mut windows, 1, bar("tlr", 30));
    assert_eq!(windows.pop(PopupId(1), p(1), at), Ok(()));
}

#[test]
fn a_popup_goes_when_its_panel_moves_or_goes_and_stays_otherwise() {
    let ways: [fn(&mut Windows) -> Told; 4] = [
        |windows| windows.close_panels(&[PanelId(1)]),
        |windows| {
            let wish = bar("tlr", 30);
            windows.panel_committed(PanelId(1), wish, None).unwrap()
        },
        |windows| draws(windows, 1, bar("blr", 30)),
        |windows| windows.screens(&[]),
    ];
    for way in ways {
        let mut windows = two_screens();
        opens(&mut windows, 1, BIG, bar("tlr", 30));
        windows.pop(PopupId(1), p(1), rect(0, 30, 50, 50)).unwrap();
        windows
            .pop(PopupId(2), popup(1), rect(50, 0, 50, 50))
            .unwrap();
        shows(&mut windows, 1, 300, 200);
        assert!(draws(&mut windows, 1, bar("tlr", 40)).dismissed.is_empty());
        assert_eq!(windows.popups().len(), 2);
        assert_eq!(way(&mut windows).dismissed, [PopupId(1), PopupId(2)]);
        assert_eq!(windows.popups(), []);
        assert_eq!(windows.broken(), None);
    }
}

#[test]
fn a_menu_of_a_bar_has_the_keyboard_and_gives_it_back_to_the_window() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    shows(&mut windows, 1, 300, 200);
    windows.pop(PopupId(1), p(1), rect(10, 30, 60, 80)).unwrap();
    windows
        .pop(PopupId(2), popup(1), rect(60, 0, 60, 80))
        .unwrap();
    let mut input = Input::new();
    assert!(!input.menu(PopupId(2), &windows));
    assert!(input.menu(PopupId(1), &windows));
    assert!(input.menu(PopupId(2), &windows));
    assert_eq!(input.keyed(), Some(popup(2)));
    assert_eq!(input.focus(), Some(WindowId(1)));
    assert_eq!(input.typing(&windows), None);
    let window = drawn_at(&windows, w(1)).unwrap().1.at;
    let inside = at(i64::from(window.x) + 5, i64::from(window.y) + 5);
    for (to, under) in [
        (at(15, 35), Some(popup(1))),
        (at(80, 35), Some(popup(2))),
        (at(300, 10), Some(p(1))),
        (inside, None),
    ] {
        input.moved_to(to, &windows);
        assert_eq!(input.under().map(|under| under.part), under);
        assert_eq!(input.over(&windows), None);
    }
    let press = input.pressed(MOUSE, LEFT, &windows).unwrap();
    assert_eq!((press.to, press.raise), (None, None));
    assert_eq!(input.dismissed(), [PopupId(2), PopupId(1)]);
    assert_eq!(input.keyed(), Some(w(1)));
    assert_eq!(input.typing(&windows), Some(WindowId(1)));
    assert_eq!(input.broken(&windows), None);
}

#[test]
fn a_menu_of_a_bar_closes_when_the_keyboard_goes_to_another_window_or_a_launcher() {
    let ways: [fn(&mut Windows); 2] = [
        |windows| {
            shows(windows, 2, 100, 100);
        },
        |windows| {
            opens(windows, 2, SIDE, launcher());
        },
    ];
    for way in ways {
        let mut windows = two_screens();
        opens(&mut windows, 1, BIG, bar("tlr", 30));
        shows(&mut windows, 1, 300, 200);
        windows.pop(PopupId(1), p(1), rect(10, 30, 60, 80)).unwrap();
        let mut input = Input::new();
        assert!(input.menu(PopupId(1), &windows));
        way(&mut windows);
        input.follow(&windows);
        assert_eq!(input.dismissed(), [PopupId(1)]);
        assert_ne!(input.keyed(), Some(popup(1)));
        assert_eq!(input.broken(&windows), None);
    }
}

#[test]
fn a_menu_of_a_panel_stays_until_a_window_gets_the_keyboard() {
    for wish in [launcher(), bar("tlr", 30)] {
        let mut windows = two_screens();
        opens(&mut windows, 1, BIG, wish);
        shows(&mut windows, 1, 300, 200);
        windows.pop(PopupId(1), p(1), rect(10, 10, 60, 80)).unwrap();
        let mut input = Input::new();
        assert!(input.menu(PopupId(1), &windows));
        windows.close(WindowId(1)).unwrap();
        input.follow(&windows);
        assert_eq!(input.dismissed(), []);
        assert_eq!(input.focus(), None);
        assert_eq!(input.keyed(), Some(popup(1)));
        assert_eq!(input.broken(&windows), None);
        shows(&mut windows, 2, 300, 200);
        input.follow(&windows);
        let gone = usize::from(windows.typed().is_none());
        assert_eq!(input.dismissed().len(), gone);
    }
}

#[test]
fn a_launcher_with_the_keyboard_opens_its_own_menu_and_a_bar_none() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    opens(&mut windows, 2, BIG, launcher());
    windows.pop(PopupId(1), p(1), rect(10, 30, 60, 80)).unwrap();
    windows.pop(PopupId(2), p(2), rect(10, 10, 20, 20)).unwrap();
    let mut input = Input::new();
    assert!(!input.menu(PopupId(1), &windows));
    assert!(input.menu(PopupId(2), &windows));
    assert_eq!(input.keyed(), Some(popup(2)));
    assert_eq!(input.broken(&windows), None);
}

#[test]
fn a_click_in_the_menu_of_a_panel_keeps_the_keyboard_with_the_panel() {
    let mut windows = two_screens();
    let mut wish = launcher();
    wish.typing = Typing::WhenClicked;
    opens(&mut windows, 1, BIG, wish);
    shows(&mut windows, 1, 300, 200);
    windows.clicked(Some(p(1)));
    windows.pop(PopupId(1), p(1), rect(10, 10, 20, 20)).unwrap();
    windows.clicked(Some(popup(1)));
    assert_eq!(windows.typed(), Some(PanelId(1)));
    windows.clicked(Some(w(1)));
    assert_eq!(windows.typed(), None);
}

#[test]
fn a_popup_that_hangs_over_its_screen_is_not_heard_on_the_next() {
    let mut windows = two_screens();
    opens(&mut windows, 1, BIG, bar("tlr", 30));
    let big = windows.lit()[0];
    let wide = i32::try_from(big.size.width).unwrap();
    windows
        .pop(PopupId(1), p(1), rect(wide - 20, 100, 60, 80))
        .unwrap();
    let mut input = Input::new();
    input.moved_to(at(i64::from(wide) - 5, 150), &windows);
    assert_eq!(input.under().map(|under| under.part), Some(popup(1)));
    input.moved_to(at(i64::from(wide) + 5, 150), &windows);
    assert_eq!(input.on(), Some(PlaceId(SIDE)));
    assert_eq!(input.under(), None);
    assert_eq!(input.broken(&windows), None);
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[usize::try_from(self.roll(all.len() as u64)).unwrap()]
    }

    fn wish(&mut self) -> PanelWish {
        let lengths = [0, 1, 30, 200, 600, 5000];
        let margins = [0, 0, 0, 5, -20, 700];
        PanelWish {
            size: size(self.of(&lengths), self.of(&lengths)),
            edges: edges(self.of(&["", "t", "tlr", "blr", "ltb", "tr", "tblr", "r"])),
            margin: Margin {
                top: self.of(&margins),
                bottom: self.of(&margins),
                left: self.of(&margins),
                right: self.of(&margins),
            },
            zone: self.of(&[
                Zone::Avoids,
                Zone::Ignores,
                Zone::Takes(0),
                Zone::Takes(30),
                Zone::Takes(200),
            ]),
            side: self.of(&[None, None, Some(Side::Top), Some(Side::Right)]),
            layer: self.of(&LAYERS_DOWN),
            typing: self.of(&[Typing::Never, Typing::WhenClicked, Typing::Always]),
        }
    }
}

fn room_taken(wish: &PanelWish) -> Option<(char, i64)> {
    let Zone::Takes(zone @ 1..) = wish.zone else {
        return None;
    };
    let held: String = [
        (wish.edges.top, 't'),
        (wish.edges.bottom, 'b'),
        (wish.edges.left, 'l'),
        (wish.edges.right, 'r'),
    ]
    .iter()
    .filter(|(held, _)| *held)
    .map(|(_, name)| *name)
    .collect();
    let named = wish.side.map(|side| match side {
        Side::Top => 't',
        Side::Bottom => 'b',
        Side::Left => 'l',
        Side::Right => 'r',
    });
    let side = match (named, held.as_str()) {
        (Some(named), _) if held.contains(named) => named,
        (_, "t" | "tlr") => 't',
        (_, "b" | "blr") => 'b',
        (_, "l" | "tbl") => 'l',
        (_, "r" | "tbr") => 'r',
        _ => return None,
    };
    let margin = match side {
        't' => wish.margin.top,
        'b' => wish.margin.bottom,
        'l' => wish.margin.left,
        _ => wish.margin.right,
    };
    Some((side, (i64::from(zone) + i64::from(margin)).max(0)))
}

fn left_free(windows: &Windows, spot: &Spot) -> Rect {
    let (wide, high) = (i64::from(spot.size.width), i64::from(spot.size.height));
    let (mut top, mut bottom, mut left, mut right) = (0, 0, 0, 0);
    for layer in [Layer::Overlay, Layer::Top, Layer::Bottom, Layer::Background] {
        for panel in windows.panels() {
            let bar =
                panel.size.is_some() && panel.on == Some(spot.place) && panel.wish.layer == layer;
            let Some((side, room)) = room_taken(&panel.wish).filter(|_| bar) else {
                continue;
            };
            let fits = if "tb".contains(side) {
                (high - top - bottom - room) * 2 >= high
            } else {
                (wide - left - right - room) * 2 >= wide
            };
            match side {
                _ if !fits => {}
                't' => top += room,
                'b' => bottom += room,
                'l' => left += room,
                _ => right += room,
            }
        }
    }
    let int = |length: i64| i32::try_from(length).unwrap();
    let long = |length: i64| u32::try_from(length).unwrap();
    rect(
        int(left),
        int(top),
        long(wide - left - right),
        long(high - top - bottom),
    )
}

fn rules(windows: &Windows, input: &Input, context: &str) {
    assert_eq!(windows.broken(), None, "{context}");
    assert_eq!(input.broken(windows), None, "{context}");
    for spot in windows.lit() {
        let free = windows.free(spot.place).unwrap();
        assert_eq!(free, left_free(windows, spot), "{context}");
        assert!(free.size.width * 2 >= spot.size.width, "{context}");
        assert!(free.size.height * 2 >= spot.size.height, "{context}");
    }
    let drawn = windows.drawn();
    let find = |id: PanelId| {
        let mut drawn = drawn.iter().enumerate();
        drawn.find(|(_, drawn)| drawn.part == Part::Panel(id))
    };
    let mut keyed = None;
    for panel in windows.panels() {
        let lit = windows
            .lit()
            .iter()
            .find(|spot| Some(spot.place) == panel.on);
        if !panel.named {
            assert_eq!(lit.is_some(), !windows.lit().is_empty(), "{context}");
        }
        let found = find(panel.id);
        assert_eq!(found.is_some(), lit.is_some() && panel.size.is_some());
        let Some((at, there)) = found else {
            continue;
        };
        assert_eq!(Some(there.on), panel.on, "{context}");
        let screen = lit.unwrap();
        let in_sight = |start: i32, length: u32, from: i32, most: u32| {
            let (start, from) = (i64::from(start), i64::from(from));
            start < from + i64::from(most) && start + i64::from(length) > from
        };
        let in_sight = in_sight(there.at.x, there.size.width, screen.at.x, screen.size.width)
            && in_sight(
                there.at.y,
                there.size.height,
                screen.at.y,
                screen.size.height,
            );
        let holds =
            in_sight && panel.wish.typing == Typing::Always && panel.wish.layer >= Layer::Top;
        if holds && keyed.is_none_or(|(layer, _)| layer <= panel.wish.layer) {
            keyed = Some((panel.wish.layer, panel.id));
        }
        for (other, window) in drawn.iter().enumerate() {
            if !matches!(window.part, Part::Window(_)) {
                continue;
            }
            let covers = window.at.x <= screen.at.x
                && window.at.y <= screen.at.y
                && window.at.x + window.size.width as i32 >= screen.at.x + screen.size.width as i32
                && window.at.y + window.size.height as i32
                    >= screen.at.y + screen.size.height as i32;
            match panel.wish.layer {
                Layer::Background | Layer::Bottom => assert!(at < other, "{context}"),
                Layer::Overlay => assert!(at > other, "{context}"),
                Layer::Top if windows.typed() == Some(panel.id) => {
                    assert!(at > other, "{context}");
                }
                Layer::Top if covers => assert!(at < other, "{context}"),
                Layer::Top => {}
            }
        }
    }
    if let Some((_, id)) = keyed {
        assert_eq!(windows.typed(), Some(id), "{context}");
        assert_eq!(windows.active(), None, "{context}");
    }
    if let Some(id) = windows.typed() {
        assert!(find(id).is_some(), "{context}");
        match input.menus().last() {
            Some(menu) => {
                let owner = windows.owner(Part::Popup(*menu));
                assert_eq!(owner, Some(Owner::Panel(id)), "{context}");
            }
            None => assert_eq!(input.keyed(), Some(Part::Panel(id)), "{context}"),
        }
    }
    if let Some(menu) = input.menus().last() {
        assert_eq!(input.keyed(), Some(Part::Popup(*menu)), "{context}");
        let owner = windows.owner(Part::Popup(*menu));
        if let Some(under) = input.under() {
            assert_eq!(windows.owner(under.part), owner, "{context}");
        }
        if let Some(Owner::Window(id)) = owner {
            assert_eq!(input.focus(), Some(id), "{context}");
        }
    }
    let first = drawn.iter().position(|drawn| {
        matches!(windows.owner(drawn.part), Some(Owner::Panel(_)))
            && matches!(drawn.part, Part::Popup(_))
    });
    let first = first.unwrap_or(drawn.len());
    let owned = windows.popups().iter();
    let owned = owned.filter(|popup| matches!(popup.owner, Owner::Panel(_)));
    assert_eq!(drawn.len() - first, owned.count(), "{context}");
}

#[test]
fn whatever_panels_windows_and_screens_do_the_rules_hold() {
    let screens = [
        spot(1, 0, 0, 1000, 800),
        spot(2, 1000, 0, 501, 401),
        spot(3, -800, 200, 800, 600),
    ];
    let (mut typed, mut hidden, mut moved) = (0u32, 0u32, 0u32);
    let (mut menus, mut stayed, mut went) = (0u32, 0u32, 0u32);
    for seed in 1..=450u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut windows = Windows::new();
        windows.screens(&screens);
        let mut input = Input::new();
        let mut next = 1;
        for step in 0..100 {
            let what = dice.roll(16);
            let context = format!("seed {seed} step {step} op {what}: {windows:?}");
            let id = PanelId(dice.roll(5));
            let window = WindowId(dice.roll(4));
            let before = windows.clone();
            match what {
                0 => {
                    let on = dice.of(&[None, Some(PlaceId(1)), Some(PlaceId(2))]);
                    let _ = windows.open_panel(id, on, input.on());
                }
                1..=4 => {
                    let had = windows.panels().iter().find(|panel| panel.id == id);
                    let had = had.cloned();
                    let wish = match &had {
                        Some(panel) if dice.roll(2) == 0 => panel.wish,
                        _ => dice.wish(),
                    };
                    let size = had.and_then(|panel| panel.told);
                    let size = size.filter(|_| dice.roll(5) != 0);
                    let told = windows.panel_committed(id, wish, size);
                    moved += u32::try_from(told.unwrap_or_default().asks.len()).unwrap();
                }
                5 => {
                    windows.close_panels(&[id]);
                }
                6 => {
                    let lit: Vec<Spot> = screens
                        .iter()
                        .filter(|_| dice.roll(4) != 0)
                        .copied()
                        .collect();
                    windows.screens(&lit);
                }
                7 => {
                    let _ = windows.open(window);
                    let size = size(
                        dice.of(&[100, 501, 1000, 2000]),
                        dice.of(&[90, 401, 800, 900]),
                    );
                    let _ = windows.sized(window, Some(size));
                }
                8 => {
                    let _ = windows.close(window);
                }
                9 => {
                    let mut said = laid(&[], Some(dice.roll(4)));
                    for id in 0..4 {
                        said.stack.push(WindowId(id));
                        let at = dice.of(&[(0, 0), (1000, 0), (-800, 200), (40, 40)]);
                        said.at.insert(WindowId(id), Point { x: at.0, y: at.1 });
                    }
                    windows.lay(said);
                }
                10 => {
                    windows.unlay();
                }
                11 => {
                    let to = at(dice.roll(2300) as i64 - 800, dice.roll(800) as i64);
                    input.moved_to(to, &windows);
                }
                12 | 13 => {
                    next += 1;
                    let above = match dice.roll(4) {
                        0 => Part::Window(window),
                        1 => popup(next - 1),
                        _ => Part::Panel(id),
                    };
                    let lengths = [1, 40, 300, 900];
                    let stands = Rect {
                        at: Point {
                            x: dice.of(&[-200, 0, 30, 700]),
                            y: dice.of(&[-200, 0, 30, 700]),
                        },
                        size: size(dice.of(&lengths), dice.of(&lengths)),
                    };
                    let could = before.within(above).is_some();
                    let opened = windows.pop(PopupId(next), above, stands);
                    assert_eq!(opened.is_ok(), could, "{context}");
                    if dice.roll(2) == 0 && input.menu(PopupId(next), &windows) {
                        assert_eq!(input.keyed(), Some(popup(next)), "{context}");
                        menus += 1;
                    }
                }
                _ => {
                    if let Some(press) = input.pressed(MOUSE, LEFT, &windows) {
                        if let Some(raise) = press.raise {
                            windows.raise(raise);
                        }
                        windows.clicked(press.to.map(|under| under.part));
                        let clicked = |panel: &&Panel| {
                            press.to.map(|under| under.part) == Some(Part::Panel(panel.id))
                        };
                        let clicked = windows.panels().iter().find(clicked);
                        if let Some(panel) = clicked
                            && panel.wish.typing != Typing::Never
                        {
                            assert!(windows.typed().is_some(), "{context}");
                        }
                    }
                    input.released(MOUSE, LEFT, &windows);
                }
            }
            input.follow(&windows);
            rules(&windows, &input, &context);
            for old in before.popups() {
                let Owner::Panel(owner) = old.owner else {
                    continue;
                };
                let kept = windows.popups().iter().any(|popup| popup.id == old.id);
                let stood = |windows: &Windows| {
                    drawn_at(windows, Part::Panel(owner)).map(|(on, rect)| (on, rect.at))
                };
                assert_eq!(kept, stood(&before) == stood(&windows), "{context}");
                stayed += u32::from(kept);
                went += u32::from(!kept);
            }
            for menu in input.dismissed() {
                let _ = windows.closed(menu);
            }
            typed += u32::from(windows.typed().is_some());
            let drawn = windows.drawn();
            let last = drawn
                .iter()
                .rposition(|drawn| matches!(drawn.part, Part::Window(_)));
            let bar = |drawn: &Drawn| {
                windows.panels().iter().any(|panel| {
                    drawn.part == Part::Panel(panel.id) && panel.wish.layer == Layer::Top
                })
            };
            hidden += u32::from(last.is_some_and(|last| drawn[..last].iter().any(bar)));
        }
    }
    assert!(
        typed > 1000 && hidden > 300 && moved > 100,
        "{typed} {hidden} {moved}"
    );
    assert!(
        menus > 200 && stayed > 1000 && went > 100,
        "{menus} {stayed} {went}"
    );
}

#[test]
fn the_pointer_is_brought_onto_the_part_of_a_window_where_no_panel_over_it_listens() {
    let mut windows = two_screens();
    shows(&mut windows, 1, 1000, 800);
    windows.lay(laid(&[(1, 0, 0)], Some(1)));
    let over = PanelWish {
        size: size(1000, 800),
        layer: Layer::Overlay,
        ..PanelWish::default()
    };
    opens(&mut windows, 1, BIG, over);
    let area = rect(0, 0, 1000, 800);
    let brought = |windows: &Windows| {
        let mut input = Input::new();
        input.moved_to(at(1300, 300), windows);
        let went = input.brought(Goal::Window(WindowId(1)), windows);
        assert_eq!(input.broken(windows), None);
        went.then(|| (input.pointer().x / UNIT, input.pointer().y / UNIT))
    };
    assert_eq!(brought(&windows), None);
    for (parts, spot) in [
        (vec![(true, rect(400, 300, 300, 200))], (199, 399)),
        (
            vec![
                (true, rect(0, 0, 1000, 800)),
                (false, rect(20, 30, 100, 40)),
                (false, rect(500, 600, 200, 100)),
            ],
            (599, 649),
        ),
        (vec![], (499, 399)),
    ] {
        let parts = Some(parts);
        windows.panel_listens(PanelId(1), vec![Listens { area, parts }]);
        assert_eq!(brought(&windows), Some(spot));
    }
}
