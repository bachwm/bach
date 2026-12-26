use super::*;

const SCREEN_AREA: Area = area(100.0, 0.0, 1080.0, 640.0);
const FREE: Area = area(100.0, 40.0, 1080.0, 600.0);
const ROOM: Room = Room {
    corner: (100.0, 0.0),
    widest: 420.0,
    tall: 46.0,
};

const fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

fn window(id: u64, x: f64, width: f64) -> Window {
    Window {
        id,
        workspace: 1,
        area: area(x, 40.0, width, 600.0),
        focused: false,
        urgent: false,
        floating: false,
        covers: false,
        stack: id,
    }
}

fn told(windows: Vec<Window>) -> Told {
    let beside = Monitor {
        index: 0,
        area: area(1180.0, 0.0, 800.0, 600.0),
        free: area(1180.0, 0.0, 800.0, 600.0),
        workspace: 2,
    };
    let here = Monitor {
        index: 1,
        area: SCREEN_AREA,
        free: FREE,
        workspace: 1,
    };
    Told {
        windows,
        monitors: vec![beside, here],
        ..Told::default()
    }
}

fn spots(map: &Map) -> Vec<(u64, f64, f64)> {
    let tiles = map.tiles.iter();
    tiles
        .map(|tile| (tile.id, tile.area.x.round(), tile.area.width.round()))
        .collect()
}

#[test]
fn tiles_lie_in_the_frame_as_the_windows_lie_on_the_screen() {
    let mut elsewhere = window(3, 1180.0, 800.0);
    elsewhere.workspace = 2;
    let told = told(vec![
        window(1, 100.0, 540.0),
        window(2, 640.0, 540.0),
        elsewhere,
    ]);
    let map = Map::of(&told, ROOM).unwrap();
    assert_eq!((map.width, map.height), (112.0, 34.0));
    assert_eq!(map.view, area(0.0, 0.0, 112.0, 34.0));
    assert_eq!(spots(&map), [(1, 3.0, 53.0), (2, 57.0, 53.0)]);
    assert_eq!(map.tiles[0].area, area(2.5, 4.5, 53.0, 25.0));
}

#[test]
fn a_strip_is_longer_than_the_frame_that_stands_on_what_the_screen_shows() {
    let strip = |by: f64| {
        let columns = (0..4).map(|n| window(n, 100.0 + 540.0 * n as f64 - by, 540.0));
        Map::of(&told(columns.collect()), ROOM).unwrap()
    };
    for (by, view) in [
        (0.0, 0.0),
        (270.0, 27.0),
        (1080.0, 108.0),
        (-60.0, 0.0),
        (1200.0, 108.0),
    ] {
        let map = strip(by);
        assert_eq!(map.width, 220.0, "{by}");
        assert_eq!(map.view, area(view, 0.0, 112.0, 34.0), "{by}");
        assert_eq!(spots(&map)[3], (3, 165.0, 53.0), "{by}");
    }
}

#[test]
fn a_long_strip_gets_smaller_instead_of_wider_than_it_may() {
    let columns = (0..40).map(|n| window(n, 100.0 + 540.0 * n as f64, 540.0));
    let map = Map::of(&told(columns.collect()), ROOM).unwrap();
    assert!((map.width - 420.0).abs() < 0.01);
    assert!(map.tiles.iter().all(|tile| tile.area.width >= THINNEST));
    assert!(map.view.width < 30.0);
}

#[test]
fn a_window_over_the_others_is_drawn_last_and_hit_first() {
    let mut floats = window(5, 300.0, 200.0);
    floats.floating = true;
    floats.focused = true;
    floats.area.y = 200.0;
    floats.area.height = 200.0;
    let mut asks = window(1, 100.0, 540.0);
    asks.urgent = true;
    let map = Map::of(&told(vec![floats, asks, window(2, 640.0, 540.0)]), ROOM).unwrap();
    let looks: Vec<(u64, Look, bool)> = map
        .tiles
        .iter()
        .map(|tile| (tile.id, tile.look, tile.over))
        .collect();
    let wanted = [
        (1, Look::Urgent, false),
        (2, Look::Plain, false),
        (5, Look::Focused, true),
    ];
    assert_eq!(looks, wanted);
    let hit = [
        (30.0, 17.0),
        (10.0, 17.0),
        (30.0, 6.0),
        (80.0, 17.0),
        (300.0, 17.0),
    ];
    let hit = hit.map(|spot| map.at(spot));
    assert_eq!(hit, [Some(5), Some(1), Some(1), Some(2), None]);
}

#[test]
fn a_window_that_covers_an_end_of_the_strip_leaves_the_map_as_long_as_it_was() {
    for (covering, by, view) in [(0, 0.0, 0.0), (3, 1080.0, 108.0)] {
        for area in [SCREEN_AREA, FREE] {
            let columns = (0..4).map(|n| window(n, 540.0f64.mul_add(n as f64, 100.0) - by, 540.0));
            let mut columns: Vec<Window> = columns.collect();
            let covers = &mut columns[covering];
            (covers.covers, covers.area, covers.stack) = (true, area, 10);
            let map = Map::of(&told(columns), ROOM).unwrap();
            assert_eq!((map.width, map.view.x), (220.0, view), "{covering}");
            let last = map.tiles.last().unwrap();
            assert_eq!((last.id, last.over), (covering as u64, true));
            let filled = Area {
                x: view + 2.5,
                ..area_of_the_frame()
            };
            assert_eq!(last.area, filled, "{covering}");
            let hit = [view + 5.0, view + 80.0, view + 107.0].map(|x| map.at((x, 17.0)));
            assert_eq!(hit, [Some(covering as u64); 3]);
        }
    }
}

fn area_of_the_frame() -> Area {
    area(0.0, 4.5, 107.0, 25.0)
}

#[test]
fn what_lies_over_what_is_told_and_not_guessed() {
    let mut editor = window(1, 100.0, 1080.0);
    editor.covers = true;
    editor.stack = 0;
    let floats = |id, x, stack| Window {
        floating: true,
        area: area(x, 200.0, 400.0, 200.0),
        stack,
        ..window(id, 0.0, 0.0)
    };
    let raised = floats(2, 300.0, 2);
    let below = floats(3, 500.0, 1);
    let map = Map::of(&told(vec![editor, raised, below]), ROOM).unwrap();
    let ids: Vec<u64> = map.tiles.iter().map(|tile| tile.id).collect();
    assert_eq!(ids, [1, 3, 2]);
    let hit = [(10.0, 16.0), (50.0, 16.0), (75.0, 16.0), (50.0, 28.0)].map(|spot| map.at(spot));
    assert_eq!(hit, [Some(1), Some(2), Some(3), Some(1)]);
}

#[test]
fn a_thin_bar_gets_a_thin_map_and_no_monitor_none() {
    let thin = |tall| {
        Map::of(&told(vec![]), Room { tall, ..ROOM })
            .unwrap()
            .height
    };
    assert_eq!(
        [thin(24.0), thin(1.0), thin(900.0)],
        [24.0, SMALLEST, TALLEST]
    );
    assert_eq!(Map::of(&Told::default(), ROOM), None);
    let mut flat = told(vec![]);
    flat.monitors[1].free.width = 0.0;
    assert_eq!(Map::of(&flat, ROOM), None);
}

#[test]
fn the_monitor_whose_corner_is_nearest_is_the_one_of_the_bar() {
    let of = |corner| {
        Map::of(&told(vec![]), Room { corner, ..ROOM })
            .unwrap()
            .workspace
    };
    assert_eq!(
        [of((100.0, 0.0)), of((1180.0, 0.0)), of((1181.0, 1.0))],
        [1, 2, 2]
    );
}

#[test]
fn the_map_shows_the_bare_part_beside_a_column_in_the_middle_of_the_screen() {
    let row = |x: f64, count: u32| {
        let columns = (0..count).map(|at| window(u64::from(at), x + f64::from(at) * 540.0, 540.0));
        Map::of(&told(columns.collect()), ROOM).unwrap()
    };
    let first = row(370.0, 3);
    assert_eq!((first.width, first.view.x), (193.0, 0.0));
    assert_eq!(first.view.width, 112.0);
    assert_eq!(first.tiles[0].area.x, 29.5);
    let last = row(-710.0, 3);
    assert_eq!((last.width, last.view.x), (193.0, 81.0));
    assert_eq!(last.tiles[2].area.x, 110.5);
    let alone = row(370.0, 1);
    assert_eq!((alone.width, alone.tiles[0].area.x), (112.0, 29.5));
    let pair = row(640.0, 2);
    assert_eq!((pair.width, pair.view.x), (166.0, 0.0));
    assert_eq!(row(110.0, 3).width, row(100.0, 3).width);
    for by in [-150.0, -30.0, 30.0, 150.0] {
        assert_eq!(row(100.0 + by, 2).width, 112.0, "{by}");
    }
}
