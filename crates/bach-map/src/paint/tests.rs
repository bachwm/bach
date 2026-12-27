use super::*;
use crate::map::Tile;

const COLOURS: Colours = Colours {
    text: [1.0, 1.0, 1.0, 1.0],
    focus: GREEN_TO_VIOLET,
};

fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

fn map(tiles: Vec<Tile>) -> Map {
    Map {
        workspace: 1,
        width: 112.0,
        height: 34.0,
        view: area(0.0, 0.0, 112.0, 34.0),
        tiles,
    }
}

fn tile(id: u64, area: Area, look: Look, over: bool) -> Tile {
    Tile {
        id,
        area,
        look,
        over,
    }
}

fn at(picture: &Picture, x: usize, y: usize) -> [u8; 4] {
    let from = (y * picture.width as usize + x) * 4;
    picture.blue_first[from..from + 4].try_into().unwrap()
}

fn drawn(map: &Map, shift: f64, room: (u32, u32), scale: u32) -> Picture {
    picture([(map, shift)].into_iter(), room, scale, COLOURS).unwrap()
}

#[test]
fn the_frame_and_the_tiles_stand_in_the_middle_of_the_bar() {
    let map = map(vec![
        tile(1, area(4.0, 4.0, 50.0, 26.0), Look::Focused, false),
        tile(2, area(58.0, 4.0, 50.0, 26.0), Look::Plain, false),
    ]);
    let seen = drawn(&map, 0.0, (132, 46), 1);
    assert_eq!((seen.width, seen.height), (132, 46));
    assert_eq!(at(&seen, 5, 23), [0; 4]);
    assert_eq!(at(&seen, 60, 6), [255; 4]);
    assert_eq!(at(&seen, 60, 40 - 1), [255; 4]);
    let [blue, green, red, solid] = at(&seen, 16, 12);
    assert!(blue < 0xb8 && green > 0xe0 && red < 0x40 && solid == 255);
    let [blue, green, red, _] = at(&seen, 61, 34);
    assert!(blue > 0xf0 && green < 0x98 && red > 0x88);
    let [.., plain] = at(&seen, 90, 23);
    assert!((94..100).contains(&plain), "{plain}");
    let big = drawn(&map, 0.0, (132, 46), 2);
    assert_eq!((big.width, big.height), (264, 92));
    assert_eq!(at(&big, 120, 13), [255; 4]);
}

#[test]
fn a_window_over_another_hides_it_with_a_gap_around() {
    let below = tile(1, area(4.0, 4.0, 104.0, 26.0), Look::Focused, false);
    let over = tile(2, area(40.0, 10.0, 30.0, 12.0), Look::Plain, true);
    let seen = drawn(&map(vec![below, over]), 0.0, (112, 34), 1);
    let [.., middle] = at(&seen, 55, 16);
    assert!((155..162).contains(&middle), "{middle}");
    assert_eq!(at(&seen, 55, 9), [0; 4]);
    assert_eq!(at(&seen, 55, 7)[3], 255);
}

#[test]
fn a_window_that_asks_for_attention_stands_out() {
    let asks = tile(1, area(4.0, 4.0, 104.0, 26.0), Look::Urgent, false);
    let seen = drawn(&map(vec![asks]), 0.0, (112, 34), 1);
    assert_eq!(at(&seen, 55, 16), [0x2e, 0xb0, 0xff, 0xff]);
}

#[test]
fn a_map_that_passes_leaves_the_whole_bar() {
    let map = map(vec![tile(
        1,
        area(4.0, 4.0, 104.0, 26.0),
        Look::Focused,
        false,
    )]);
    let seen = drawn(&map, -34.0, (112, 60), 1);
    assert!(seen.blue_first.iter().all(|byte| *byte == 0));
}

#[test]
fn no_picture_is_made_without_room_or_for_too_much() {
    let none = |room, scale| picture(std::iter::empty(), room, scale, COLOURS).is_none();
    assert!(none((0, 46), 1) && none((132, 0), 1));
    assert!(none((9000, 46), 1) && none((u32::MAX, 2), 2));
    assert!(!none((132, 46), 0));
}

fn chips(label: Label, own: Own) -> (Picture, Vec<Written>) {
    shaped(label, own, Shape::default())
}

fn shaped(label: Label, own: Own, shape: Shape) -> (Picture, Vec<Written>) {
    high(label, own, (shape, 30.0))
}

fn high(label: Label, own: Own, (shape, height): (Shape, f64)) -> (Picture, Vec<Written>) {
    let row = Row {
        shape,
        height,
        labels: vec![label],
    };
    let palette = Palette {
        colours: COLOURS,
        own,
    };
    labels(&row, (200, 38), 1, &palette).unwrap()
}

fn icon(x: f64, app: &str, focused: bool) -> row::Tile {
    row::Tile {
        id: Some(1),
        x,
        width: 22.0,
        sign: crate::testing::sign_of(app, ""),
        sign_at: 11.0,
        filled: false,
        focused,
        urgent: false,
    }
}

fn with(tiles: Vec<row::Tile>, stands: Stands) -> Label {
    Label {
        number: 3,
        text: "3".to_string(),
        stands,
        urgent: false,
        x: 0.0,
        width: 120.0,
        inside: (20.0, 20.0),
        view: None,
        tiles,
    }
}

#[test]
fn a_label_is_one_chip_with_its_icons_and_the_focused_one_is_cut_out_of_a_light_tile() {
    let tiles = vec![icon(24.0, "btop", false), icon(48.0, "btop", true)];
    let (picture, written) = chips(with(tiles, Stands::Focused), Own::default());
    assert_eq!(at(&picture, 60, 2), [0; 4]);
    assert_eq!(at(&picture, 90, 18)[3], 41);
    assert_eq!(at(&picture, 130, 18), [0; 4]);
    assert!(at(&picture, 60, 4)[3] > 200);
    assert_eq!(at(&picture, 59, 28)[3], 255);
    let line = |x: usize| (10..28).map(|y| at(&picture, x, y)[3]).collect::<Vec<u8>>();
    assert!(line(29).iter().any(|alpha| *alpha > 200));
    assert!(line(53).iter().any(|alpha| *alpha < 60));
    let number = Written {
        text: "3".to_string(),
        at: (row::BEFORE, 19.0),
        room: None,
        ink: Ink::Of([1.0; 4]),
    };
    assert_eq!(written, [number]);
}

#[test]
fn the_colours_of_the_bar_s_own_style_come_first() {
    let red = Some([1.0, 0.0, 0.0, 1.0]);
    let own = Own {
        workspace: red,
        text: Some([0.0, 1.0, 0.0, 1.0]),
        focused_icon: red,
        ..Own::default()
    };
    let tiles = vec![icon(24.0, "wobble", true)];
    let (picture, written) = chips(with(tiles, Stands::Hidden), own);
    assert_eq!(at(&picture, 100, 19), [0, 0, 255, 255]);
    assert_eq!(at(&picture, 26, 19), [255; 4]);
    assert_eq!(written[0].ink, Ink::Of([0.0, 1.0, 0.0, 1.0]));
    assert_eq!(written[1].text, "W");
    assert_eq!(
        (written[1].at, written[1].room),
        ((35.0, 19.0), Some(area(24.0, 9.0, 22.0, 20.0)))
    );
    assert_eq!(written[1].ink, Ink::Of([1.0, 0.0, 0.0, 1.0]));
}

const LIGHT: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const DARK: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const QUIET: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

fn inverted() -> Own {
    let clear = Some([0.0; 4]);
    Own {
        active: Some(LIGHT),
        active_text: Some(DARK),
        active_icon: Some(DARK),
        workspace: Some([0.0, 0.0, 0.0, 1.0]),
        text: Some(QUIET),
        icon: Some(QUIET),
        window: clear,
        focused: clear,
        focused_icon: Some([1.0; 4]),
        ..Own::default()
    }
}

#[test]
fn a_colour_of_its_own_fills_the_box_in_focus_and_no_other() {
    let of = |stands| {
        let tiles = vec![icon(24.0, "wobble", false), icon(48.0, "wobble", true)];
        let (picture, written) = chips(with(tiles, stands), inverted());
        let inks: Vec<Ink> = written.iter().map(|one| one.ink).collect();
        (at(&picture, 100, 19), at(&picture, 60, 4), inks)
    };
    let (box_, line, inks) = of(Stands::Focused);
    assert_eq!((box_, line), ([0, 0, 255, 255], [0, 0, 255, 255]));
    assert_eq!(inks, [Ink::Of(DARK), Ink::Of(DARK), Ink::Of([1.0; 4])]);
    let (box_, line, inks) = of(Stands::Shown);
    assert_eq!(box_, [0, 0, 0, 255]);
    assert_ne!(line, box_);
    assert_eq!(inks[..2], [Ink::Of(QUIET), Ink::Of(QUIET)]);
}

#[test]
fn in_a_row_that_colour_fills_what_is_on_the_screen() {
    let mut tiles = vec![icon(22.0, "wobble", false), icon(60.0, "wobble", false)];
    for tile in &mut tiles {
        tile.filled = true;
    }
    tiles.push(icon(88.0, "wobble", false));
    let mut label = with(tiles, Stands::Focused);
    label.inside = (20.0, 88.0);
    label.view = Some((50.0, 60.0));
    let (picture, written) = chips(label, inverted());
    assert_eq!(at(&picture, 47, 19), [0, 0, 0, 255]);
    assert_eq!(at(&picture, 75, 5), [0, 0, 255, 255]);
    assert_eq!(at(&picture, 75, 19), [0, 0, 255, 255]);
    assert_eq!(at(&picture, 105, 19), [0, 0, 0, 255]);
    let inks: Vec<Ink> = written.iter().map(|one| one.ink).collect();
    let quiet = Ink::Of(QUIET);
    assert_eq!(inks, [quiet, quiet, Ink::Of(DARK), quiet]);
}

#[test]
fn the_corners_the_edge_and_the_icons_have_the_size_that_was_chosen() {
    let of = |shape| {
        let tiles = vec![icon(24.0, "btop", false)];
        let mut label = with(tiles, Stands::Focused);
        label.inside = (20.0, 100.0);
        label.view = Some((22.0, 60.0));
        shaped(label, Own::default(), shape).0
    };
    let usual = of(Shape::default());
    let square = of(Shape {
        radius: 0.0,
        ..Shape::default()
    });
    assert_eq!(at(&usual, 0, 4)[3], 0);
    assert_eq!(at(&square, 0, 4)[3], 255);
    let thick = of(Shape {
        edge: 4.0,
        ..Shape::default()
    });
    assert!(at(&usual, 100, 7)[3] < 60);
    assert_eq!(at(&thick, 100, 7)[3], 255);
    let bare = of(Shape {
        edge: 0.0,
        ..Shape::default()
    });
    assert_eq!(at(&bare, 100, 4)[3], 41);
    assert!((4..34).any(|y| at(&bare, 50, y)[3] > 100));
    let large = of(Shape {
        icon: 24.0,
        ..Shape::default()
    });
    let solid = |picture: &Picture| {
        let spots = (24..46).flat_map(|x| (8..30).map(move |y| (x, y)));
        spots.filter(|(x, y)| at(picture, *x, *y)[3] > 200).count()
    };
    assert!(solid(&large) > solid(&usual));
}

#[test]
fn a_low_box_with_the_thickest_edge_still_shows_its_frame_and_what_is_in_it() {
    let mut label = with(vec![icon(24.0, "btop", false)], Stands::Focused);
    label.inside = (20.0, 100.0);
    label.view = Some((22.0, 60.0));
    let own = Own {
        edge: Some([0.0, 0.0, 1.0, 1.0]),
        view: Some([1.0, 0.0, 0.0, 1.0]),
        ..Own::default()
    };
    let shape = Shape {
        edge: 8.0,
        ..Shape::default()
    };
    let (picture, _) = high(label, own, (shape, 16.0));
    let red = |y| at(&picture, 60, y)[2] > 200 && at(&picture, 60, y)[0] < 60;
    assert!(red(15) && red(22), "{:?}", at(&picture, 60, 15));
    assert_eq!(at(&picture, 60, 19)[3], 41);
    assert!((26..44).any(|x| at(&picture, x, 19)[3] > 100));
}

#[test]
fn a_row_ends_where_its_place_ends() {
    let mut tile = icon(10.0, "wobble", true);
    tile.width = 90.0;
    tile.filled = true;
    let mut label = with(vec![tile], Stands::Hidden);
    label.inside = (30.0, 80.0);
    label.view = Some((40.0, 100.0));
    let (picture, _) = chips(label, Own::default());
    assert_eq!(at(&picture, 25, 19)[3], 41);
    assert_eq!(at(&picture, 35, 19)[3], 255);
    assert_eq!(at(&picture, 85, 19)[3], 41);
}

#[test]
fn long_letters_get_small_enough_for_their_tile() {
    let written = |room| Written {
        text: "WWWW".to_string(),
        at: (35.0, 19.0),
        room,
        ink: Ink::CutOut,
    };
    let tile = written(Some(area(24.0, 9.0, 22.0, 20.0)));
    assert_eq!(tile.stands((60.0, 18.0)), ((25.0, 16.0), 1.0 / 3.0));
    assert_eq!(tile.stands((10.0, 18.0)), ((30.0, 10.0), 1.0));
    assert_eq!(tile.stands((10.0, 40.0)), ((32.5, 9.0), 0.5));
    assert_eq!(written(None).stands((60.0, 40.0)), ((35.0, -1.0), 1.0));
}

#[test]
fn letters_have_the_room_of_the_part_of_their_tile_that_is_seen_on_a_short_bar_too() {
    let mut tile = icon(0.0, "wobble", true);
    tile.width = 50.0;
    tile.sign_at = 40.0;
    tile.filled = true;
    let mut label = with(vec![tile], Stands::Focused);
    label.x = 5.0;
    label.inside = (20.0, 80.0);
    label.view = Some((20.0, 60.0));
    let row = Row {
        shape: Shape::default(),
        height: 18.0,
        labels: vec![label],
    };
    let palette = Palette {
        colours: COLOURS,
        own: Own::default(),
    };
    let (_, written) = labels(&row, (200, 24), 1, &palette).unwrap();
    assert_eq!(written[1].room, Some(area(25.0, 6.0, 30.0, 12.0)));
    let ((_, y), fits) = written[1].stands((10.0, 16.0));
    assert_eq!((y, fits), (6.0, 0.75));
}
