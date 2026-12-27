use super::*;
use crate::testing::icons;
use crate::told::Monitor;
use bach_signs::Signs;

const PANEL: u64 = 0;
const DESK: u64 = 2;
const FREE: Area = area(100.0, 40.0, 1000.0, 600.0);
const CORNER: (f64, f64) = (100.0, 0.0);

const fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

fn tenant(id: u64, workspace: u64, x: f64, width: f64) -> Tenant {
    Tenant {
        id,
        workspace,
        app: "kitty".to_string(),
        title: String::new(),
        process: None,
        runs: Vec::new(),
        sign: Sign::default(),
        spot: area(x, 40.0, width, 600.0),
        focused: false,
        urgent: false,
        floating: false,
    }
}

fn space(number: u64, monitor: u64) -> Workspace {
    Workspace {
        number,
        name: None,
        monitor: Some(monitor),
        shown: false,
        focused: false,
        urgent: false,
        scrolls: false,
    }
}

fn told(shown: u64, mut workspaces: Vec<Workspace>, tenants: Vec<Tenant>) -> Told {
    let monitor = |index: u64, free: Area, workspace: u64| Monitor {
        index,
        area: area(free.x, 0.0, free.width, 640.0),
        free,
        workspace,
    };
    for space in &mut workspaces {
        space.shown |= space.number == shown;
        space.focused |= space.number == shown;
    }
    Told {
        windows: Vec::new(),
        tenants,
        workspaces,
        monitors: vec![
            monitor(PANEL, area(1100.0, 0.0, 800.0, 600.0), 9),
            monitor(DESK, FREE, shown),
        ],
    }
}

fn signed(told: &Told) -> Told {
    let mut told = told.clone();
    let icons = icons();
    for tenant in &mut told.tenants {
        tenant.sign = Signs::default().of(tenant.known(), &icons);
    }
    told
}

fn row(told: &Told) -> Row {
    let wide = |text: &str| text.chars().count() as f64 * 8.0;
    Row::of(&signed(told), Shape::default(), (CORNER, 38.0), wide).unwrap()
}

fn scrolling(number: u64) -> Workspace {
    Workspace {
        scrolls: true,
        ..space(number, DESK)
    }
}

fn ids(label: &Label) -> Vec<Option<u64>> {
    label.tiles.iter().map(|tile| tile.id).collect()
}

#[test]
fn each_workspace_of_the_monitor_is_one_label_with_an_icon_for_each_window() {
    let spaces = vec![
        space(12, DESK),
        space(9, PANEL),
        space(3, DESK),
        Workspace {
            name: Some("mail\n".to_string()),
            ..space(1, DESK)
        },
    ];
    let mut floating = tenant(1, 3, 100.0, 50.0);
    floating.floating = true;
    let mut below = tenant(2, 3, 600.0, 500.0);
    below.spot.y = 340.0;
    let tenants = vec![
        floating,
        below,
        tenant(3, 3, 600.0, 500.0),
        tenant(4, 3, 100.0, 500.0),
        tenant(5, 9, 1100.0, 800.0),
    ];
    let row = row(&told(3, spaces, tenants));
    let texts: Vec<&str> = row.labels.iter().map(|label| label.text.as_str()).collect();
    assert_eq!(texts, ["mail", "3", "12"]);
    assert_eq!(row.height, 30.0);
    let [mail, three, twelve] = row.labels.as_slice() else {
        panic!()
    };
    assert_eq!((mail.x, mail.width), (0.0, 50.0));
    assert_eq!((three.x, three.width), (56.0, 123.0));
    assert_eq!((twelve.x, twelve.width), (185.0, 34.0));
    assert_eq!(row.width(), 219.0);
    assert_eq!(ids(three), [Some(4), Some(3), Some(2), Some(1)]);
    assert_eq!((three.tiles[0].x, three.tiles[1].x), (24.0, 48.0));
    assert!(three.tiles.iter().all(|tile| !tile.filled));
    assert_eq!(
        (three.stands, twelve.stands),
        (Stands::Focused, Stands::Hidden)
    );
    assert_eq!(three.view, None);
}

#[test]
fn a_separator_stands_after_the_number_where_icons_follow() {
    let shape = Shape {
        separator: Some(':'),
        ..Shape::default()
    };
    let spaces = vec![space(1, DESK), space(3, DESK)];
    let told = signed(&told(3, spaces, vec![tenant(1, 3, 100.0, 500.0)]));
    let wide = |text: &str| text.len() as f64 * 8.0;
    let row = Row::of(&told, shape, (CORNER, 38.0), wide).unwrap();
    let texts: Vec<&str> = row.labels.iter().map(|label| label.text.as_str()).collect();
    assert_eq!(texts, ["1", "3:"]);
    assert_eq!(row.labels[1].tiles[0].x, 32.0);
}

#[test]
fn the_space_between_boxes_and_the_size_of_the_icons_can_be_chosen() {
    let row = |shape| {
        let spaces = vec![space(1, DESK), scrolling(3)];
        let tenants = vec![
            tenant(1, 1, 100.0, 500.0),
            tenant(2, 1, 600.0, 500.0),
            tenant(3, 3, 100.0, 500.0),
            tenant(4, 3, 600.0, 500.0),
        ];
        let told = signed(&told(3, spaces, tenants));
        Row::of(&told, shape, (CORNER, 38.0), |_| 8.0).unwrap()
    };
    let usual = row(Shape::default());
    let own = row(Shape {
        spacing: 1.0,
        icon: 32.0,
        ..Shape::default()
    });
    let sizes = |row: &Row| {
        let tile = &row.labels[0].tiles[1];
        (row.labels[1].x - row.labels[0].width, tile.width, tile.x)
    };
    assert_eq!(sizes(&usual), (6.0, 22.0, 48.0));
    assert_eq!(sizes(&own), (1.0, 38.0, 64.0));
    let view = |row: &Row| row.labels[1].view.unwrap().1;
    assert_eq!((view(&usual), view(&own)), (112.0, 220.0));
}

#[test]
fn a_workspace_that_is_seen_but_has_no_focus_is_only_shown() {
    let mut told = told(3, vec![space(3, DESK)], Vec::new());
    told.workspaces[0].focused = false;
    assert_eq!(row(&told).labels[0].stands, Stands::Shown);
    told.monitors.clear();
    assert!(Row::of(&told, Shape::default(), (CORNER, 38.0), |_| 8.0).is_none());
}

#[test]
fn a_scrolling_workspace_in_view_shows_its_row_and_the_frame_of_the_screen() {
    let tenants = vec![
        tenant(1, 2, -400.0, 500.0),
        tenant(2, 2, 100.0, 500.0),
        tenant(3, 2, 600.0, 500.0),
        tenant(4, 2, 1100.0, 500.0),
    ];
    let row = row(&told(2, vec![scrolling(2)], tenants));
    let label = &row.labels[0];
    assert_eq!(label.inside, (23.0, 23.0 + 220.0));
    assert_eq!(label.view, Some((23.0 + 54.0, 112.0)));
    let tiles: Vec<(f64, f64)> = label.tiles.iter().map(|one| (one.x, one.width)).collect();
    assert_eq!(
        tiles,
        [(25.5, 53.0), (79.5, 53.0), (133.5, 53.0), (187.5, 53.0)]
    );
    assert!(
        label
            .tiles
            .iter()
            .all(|tile| tile.filled && tile.shows(label.inside, Shape::default().icon))
    );
    assert_eq!(label.width, 23.0 + 220.0 + 4.0);
}

#[test]
fn a_long_row_is_cut_around_the_frame() {
    let tenants = |from: f64| {
        let each = (0..12).map(|id| tenant(id, 2, 500.0f64.mul_add(id as f64, from), 500.0));
        each.collect::<Vec<Tenant>>()
    };
    let label = |from: f64| row(&told(2, vec![scrolling(2)], tenants(from))).labels[0].clone();
    let start = label(100.0);
    assert_eq!(
        (start.inside, start.view),
        ((23.0, 275.0), Some((23.0, 112.0)))
    );
    let middle = label(-1900.0);
    assert_eq!(middle.view, Some((93.0, 112.0)));
    let end = label(-4900.0);
    assert_eq!(end.view, Some((163.0, 112.0)));
    for label in [start, middle, end] {
        assert_eq!(label.width, 279.0);
        let seen = label
            .tiles
            .iter()
            .filter(|tile| tile.shows(label.inside, Shape::default().icon));
        assert!((5..=6).contains(&seen.count()));
    }
}

#[test]
fn an_icon_stands_in_the_larger_part_of_a_tile_that_the_frame_cuts() {
    let sign = |x: f64| {
        let tenants = vec![tenant(1, 2, x, 1000.0), tenant(2, 2, x + 1000.0, 1000.0)];
        let row = row(&told(2, vec![scrolling(2)], tenants));
        let label = &row.labels[0];
        let (from, wide) = label.view.unwrap();
        let first = &label.tiles[0];
        (first.x + first.sign_at - from, wide)
    };
    let (at, wide) = sign(-600.0);
    assert!(at < -16.0, "{at}");
    let (at, _) = sign(-200.0);
    assert!(at > 16.0 && at < wide - 16.0, "{at}");
}

#[test]
fn a_scrolling_workspace_out_of_view_shows_only_the_apps_in_its_view() {
    let mut floating = tenant(5, 2, 300.0, 100.0);
    floating.floating = true;
    let tenants = vec![
        tenant(1, 2, -800.0, 800.0),
        tenant(2, 2, 100.0, 500.0),
        tenant(3, 2, 600.0, 500.0),
        tenant(4, 2, 1000.0, 500.0),
        floating,
        tenant(6, 4, -200.0, 500.0),
        tenant(7, 4, 300.0, 3000.0),
    ];
    let row = row(&told(
        1,
        vec![scrolling(2), scrolling(4), space(1, DESK)],
        tenants,
    ));
    assert_eq!(ids(&row.labels[1]), [Some(2), Some(3), Some(5)]);
    assert_eq!(row.labels[1].view, None);
    assert_eq!(ids(&row.labels[2]), [Some(6)]);
}

#[test]
fn many_windows_end_in_a_count_that_tells_their_need() {
    let mut tenants: Vec<Tenant> = (0..14).map(|id| tenant(id, 1, id as f64, 10.0)).collect();
    tenants[12].urgent = true;
    let row = row(&told(1, vec![space(1, DESK)], tenants));
    let tiles = &row.labels[0].tiles;
    assert_eq!(tiles.len(), 10);
    let rest = &tiles[9];
    assert_eq!((rest.id, rest.urgent, rest.focused), (None, true, false));
    assert_eq!(rest.sign, Sign::Letters("+5".to_string()));
}

#[test]
fn a_click_goes_to_the_window_or_else_to_the_workspace() {
    let tenants = vec![
        tenant(1, 2, 100.0, 1000.0),
        tenant(2, 2, 1100.0, 1000.0),
        tenant(3, 2, 2100.0, 1000.0),
        tenant(4, 3, 100.0, 1000.0),
    ];
    let row = row(&told(2, vec![scrolling(2), space(3, DESK)], tenants));
    let at = |x: f64| row.at((x, 19.0), 38.0);
    assert_eq!(at(5.0), None);
    assert_eq!(at(50.0), Some(Hit::Window(1)));
    assert_eq!(at(274.0), Some(Hit::Window(3)));
    assert_eq!(at(277.0), None);
    assert_eq!(at(282.0), None);
    let next = row.labels[1].x;
    assert_eq!(at(next + 5.0), Some(Hit::Workspace(3)));
    assert_eq!(at(next + 30.0), Some(Hit::Window(4)));
    assert_eq!(at(next + 90.0), None);
    let down = |y: f64| row.at((next + 30.0, y), 38.0);
    assert_eq!(down(3.0), None);
    assert_eq!(down(5.0), Some(Hit::Workspace(3)));
    assert_eq!(down(9.5), Some(Hit::Window(4)));
    assert_eq!(down(28.5), Some(Hit::Window(4)));
    assert_eq!(down(33.0), Some(Hit::Workspace(3)));
    assert_eq!(row.at((50.0, 5.0), 38.0), None);
}

#[test]
fn each_bar_shows_the_workspaces_of_its_own_monitor_whatever_the_monitors_are_called() {
    let spaces = vec![
        space(9, PANEL),
        space(8, PANEL),
        space(3, DESK),
        space(4, DESK),
    ];
    let told = told(3, spaces, Vec::new());
    let numbers = |corner: (f64, f64)| {
        let row = Row::of(&told, Shape::default(), (corner, 38.0), |_| 8.0).unwrap();
        row.labels
            .iter()
            .map(|label| label.number)
            .collect::<Vec<u64>>()
    };
    assert_eq!(numbers(CORNER), [3, 4]);
    assert_eq!(numbers((1100.0, 0.0)), [8, 9]);
}
