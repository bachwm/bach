use super::*;
use crate::map::{Look, Tile};
use crate::row::{self, Label, Stands};
use crate::shape::Shape;
use bach_signs::Sign;

fn map(workspace: u64, xs: &[(u64, f64)], view: f64) -> Map {
    let area = |x, width| Area {
        x,
        y: 0.0,
        width,
        height: 34.0,
    };
    let tile = |(id, x): &(u64, f64)| Tile {
        id: *id,
        area: area(*x, 50.0),
        look: Look::Plain,
        over: false,
    };
    Map {
        workspace,
        width: 200.0,
        height: 34.0,
        view: area(view, 100.0),
        tiles: xs.iter().map(tile).collect(),
    }
}

fn seen(glide: &Glide) -> Vec<(u64, f64)> {
    glide
        .seen()
        .map(|(map, shift)| (map.workspace, shift))
        .collect()
}

#[test]
fn the_first_map_is_there_at_once_and_rests() {
    let mut glide = Glide::default();
    assert!(!glide.moves());
    glide.aims(Some(map(1, &[(1, 0.0)], 0.0)));
    assert!(!glide.moves());
    assert_eq!(seen(&glide), [(1, 0.0)]);
}

#[test]
fn tiles_and_frame_glide_to_their_new_place_and_stop_there() {
    let mut glide = Glide::default();
    glide.aims(Some(map(1, &[(1, 0.0), (2, 60.0)], 0.0)));
    let aim = map(1, &[(2, 0.0), (1, 60.0), (3, 120.0)], 100.0);
    glide.aims(Some(aim.clone()));
    let xs = |glide: &Glide| -> Vec<f64> {
        let (map, _) = glide.seen().next().unwrap();
        let tiles = map.tiles.iter().map(|tile| tile.area.x);
        tiles.chain([map.view.x]).collect()
    };
    assert_eq!(xs(&glide), [60.0, 0.0, 120.0, 0.0]);
    glide.passes(0.06);
    let on_the_way = xs(&glide);
    assert!((on_the_way[0] - 60.0 / std::f64::consts::E).abs() < 0.01);
    assert!((63.0..64.0).contains(&on_the_way[3]));
    for _ in 0..10 {
        glide.passes(0.06);
    }
    assert!(!glide.moves());
    assert_eq!(glide.seen().next(), Some((&aim, 0.0)));
}

#[test]
fn a_higher_workspace_comes_from_below_and_a_lower_one_from_above() {
    for (from, to, down) in [(1, 2, 1.0), (5, 2, -1.0)] {
        let mut glide = Glide::default();
        glide.aims(Some(map(from, &[(1, 0.0)], 0.0)));
        glide.aims(Some(map(to, &[], 0.0)));
        assert_eq!(seen(&glide), [(from, 0.0), (to, 34.0 * down)]);
        glide.passes(0.06);
        let [(_, leaves), (_, comes)] = seen(&glide)[..] else {
            panic!("{glide:?}")
        };
        assert!((comes - leaves - 34.0 * down).abs() < 1e-9);
        assert!(leaves * down < 0.0 && comes * down > 0.0);
        for _ in 0..10 {
            glide.passes(0.06);
        }
        assert_eq!(seen(&glide), [(to, 0.0)]);
    }
}

#[test]
fn a_click_goes_to_the_window_that_is_seen_there() {
    const ROOM: (f64, f64) = (240.0, 34.0);
    let mut glide = Glide::default();
    glide.aims(Some(map(1, &[(1, 0.0), (2, 60.0)], 0.0)));
    assert_eq!(glide.at((25.0, 10.0), ROOM), Some(1));
    assert_eq!(glide.at((15.0, 10.0), ROOM), None);
    glide.aims(Some(map(1, &[(2, 0.0), (1, 60.0)], 0.0)));
    assert_eq!(glide.at((25.0, 10.0), ROOM), Some(1));
    for _ in 0..10 {
        glide.passes(0.06);
    }
    assert_eq!(glide.at((25.0, 10.0), ROOM), Some(2));
    glide.aims(Some(map(2, &[(3, 0.0)], 0.0)));
    assert_eq!(glide.at((25.0, 33.0), ROOM), Some(2));
    glide.passes(0.06);
    assert_eq!(glide.at((25.0, 5.0), ROOM), Some(2));
    assert_eq!(glide.at((25.0, 20.0), ROOM), Some(3));
    let taller = (240.0, 68.0);
    assert_eq!(glide.at((25.0, 5.0), taller), Some(2));
    assert_eq!(glide.at((25.0, 20.0), taller), None);
    assert_eq!(glide.at((25.0, 45.0), taller), Some(3));
}

#[test]
fn the_map_stays_wide_enough_for_the_one_that_leaves() {
    let mut glide = Glide::default();
    glide.aims(Some(map(1, &[], 0.0)));
    let narrow = Map {
        width: 112.0,
        ..map(2, &[], 0.0)
    };
    glide.aims(Some(narrow));
    assert_eq!(glide.width(), 200.0);
    for _ in 0..10 {
        glide.passes(0.1);
    }
    assert_eq!(glide.width(), 112.0);
    glide.aims(None);
    assert_eq!(
        (glide.width(), glide.moves(), seen(&glide)),
        (0.0, false, vec![])
    );
}

#[test]
fn a_long_pause_between_two_frames_counts_as_a_short_one() {
    let mut glide = Glide::default();
    glide.aims(Some(map(1, &[(1, 0.0)], 0.0)));
    glide.aims(Some(map(1, &[(1, 100.0)], 0.0)));
    glide.passes(60.0);
    assert!(glide.moves());
    glide.passes(-1.0);
    assert!(glide.moves());
}

fn label(number: u64, x: f64, tiles: &[(u64, f64)]) -> Label {
    let tile = |(id, x): &(u64, f64)| row::Tile {
        id: Some(*id),
        x: *x,
        width: 22.0,
        sign: Sign::Letters("K".to_string()),
        sign_at: 11.0,
        filled: false,
        focused: false,
        urgent: false,
    };
    Label {
        number,
        text: number.to_string(),
        stands: Stands::Hidden,
        urgent: false,
        x,
        width: 70.0,
        inside: (20.0, 20.0),
        view: None,
        tiles: tiles.iter().map(tile).collect(),
    }
}

#[test]
fn labels_and_icons_slide_to_their_new_places_and_new_ones_stand_there_at_once() {
    let row = |labels: Vec<Label>| Row {
        shape: Shape::default(),
        height: 30.0,
        labels,
    };
    let mut slide = Slide::default();
    assert_eq!((slide.moves(), slide.width()), (false, 0.0));
    slide.aims(Some(row(vec![label(2, 0.0, &[(7, 20.0), (8, 44.0)])])));
    assert!(!slide.moves());
    let mut wide = label(2, 66.0, &[(8, 20.0), (9, 44.0)]);
    wide.width = 110.0;
    wide.view = Some((20.0, 112.0));
    slide.aims(Some(row(vec![label(1, 0.0, &[]), wide])));
    assert!(slide.moves());
    assert_eq!(slide.width(), 176.0);
    let seen = slide.seen().unwrap();
    assert_eq!((seen.labels[1].x, seen.labels[1].width), (0.0, 70.0));
    assert_eq!(seen.labels[1].view, Some((20.0, 112.0)));
    let tiles: Vec<f64> = seen.labels[1].tiles.iter().map(|tile| tile.x).collect();
    assert_eq!(tiles, [44.0, 44.0]);
    assert_eq!(seen.at((50.0, 15.0), 30.0), Some(row::Hit::Window(9)));
    slide.passes(0.05);
    let on_the_way = slide.seen().unwrap().labels[1].x;
    assert!(on_the_way > 20.0 && on_the_way < 60.0);
    for _ in 0..40 {
        slide.passes(0.05);
    }
    assert!(!slide.moves());
    assert_eq!(slide.seen(), slide.aim());
    slide.aims(None);
    assert_eq!((slide.moves(), slide.width()), (false, 0.0));
}

#[test]
fn a_new_icon_waits_until_its_box_is_wide_enough() {
    let told = |width: f64, tiles: &[(u64, f64)]| {
        let mut label = label(1, 0.0, tiles);
        label.width = width;
        Some(Row {
            shape: Shape::default(),
            height: 30.0,
            labels: vec![label],
        })
    };
    let mut slide = Slide::default();
    slide.aims(told(26.0, &[]));
    slide.aims(told(51.0, &[(7, 24.0)]));
    let seen = |slide: &Slide| {
        let row = slide.seen().unwrap();
        let label = &row.labels[0];
        (label.holds(&label.tiles[0]), row.at((35.0, 15.0), 30.0))
    };
    assert_eq!(seen(&slide), (false, None));
    let mut last = seen(&slide);
    while slide.moves() {
        slide.passes(0.01);
        let now = seen(&slide);
        assert!(now.0 >= last.0);
        assert!(!now.0 || now.1 == Some(row::Hit::Window(7)));
        last = now;
    }
    assert!(last.0);
}
