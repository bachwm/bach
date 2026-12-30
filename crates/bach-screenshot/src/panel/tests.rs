use bach_theme::BUILT_IN;

use super::*;

fn panel(name: &str, ratio: f64, leftwards: bool) -> Panel {
    let words = Words {
        name: name.to_owned(),
        active: "Active monitor".to_owned(),
        save: "Save".to_owned(),
        hint: "Drag to select an area, or click a window".to_owned(),
    };
    Panel::new(&Faces::built_in().unwrap(), words, ratio, leftwards)
}

fn found(panel: &Panel, wanted: Press) -> (i32, i32) {
    let across = (0..panel.wide as i32).filter(|x| {
        let is_there = |y: i32| panel.at((f64::from(*x), f64::from(y))) == Some(wanted);
        (0..HIGH as i32).any(is_there)
    });
    let across: Vec<_> = across.collect();
    (*across.first().unwrap(), *across.last().unwrap())
}

#[test]
fn the_buttons_stand_beside_the_tablet_and_change_sides_with_the_language() {
    let [rightwards, leftwards] = [false, true].map(|way| panel("Tablet", RATIO, way));
    let ends = |panel: &Panel| [Press::Active, Press::Save].map(|press| found(panel, press));
    let [active, save] = ends(&rightwards);
    assert!(rightwards.feels[0] < active.0 as f32 && active.1 < save.0);
    assert!((save.1 as f32) < rightwards.wide - PAD + 1.0);
    let [active, save] = ends(&leftwards);
    assert!(save.1 < active.0 && (active.1 as f32) < leftwards.feels[0]);
    assert_eq!(rightwards.wide, leftwards.wide);
    for panel in [rightwards, leftwards] {
        assert_eq!(panel.at((1.0, 1.0)), None);
        assert!(panel.holds((1.0, 1.0)) && !panel.holds((1.0, 200.0)));
        assert!(!panel.holds((-1.0, 1.0)));
    }
}

const RATIO: f64 = 1.6;

#[test]
fn a_long_name_is_cut_and_does_not_widen_the_bar() {
    let long = panel(&"Tablet ".repeat(30), RATIO, false);
    assert_eq!(long.wide, panel("Tablet", RATIO, false).wide);
    assert!(long.words.name.ends_with('…'), "{}", long.words.name);
    assert_eq!(panel("Tablet", RATIO, false).words.name, "Tablet");
    assert_eq!(panel("", RATIO, false).words.name, "");
}

#[test]
fn the_picture_of_the_tablet_has_its_proportions_and_a_place_for_the_pen() {
    for ratio in [0.6, 1.0, RATIO, 2.4] {
        let panel = panel("Tablet", ratio, false);
        let [x, y, wide, high] = panel.feels;
        assert!((f64::from(wide / high) - ratio).abs() < 0.01);
        assert!(wide <= FEELS.0 && high <= FEELS.1);
        let (at_x, at_y) = panel.on_the_tablet((0.5, 1.0));
        assert!((at_x - f64::from(x + wide / 2.0)).abs() < 0.01);
        assert!((at_y - f64::from(y + high)).abs() < 0.01);
    }
}

#[test]
fn the_bar_gives_way_to_an_area_at_the_bottom_unless_it_covers_the_top_as_well() {
    let panel = panel("Tablet", RATIO, false);
    let area = |x, y, width, height| Area {
        x,
        y,
        width,
        height,
    };
    let corner = |taken| panel.corner((1920.0, 1080.0), taken);
    let below = corner(None);
    assert_eq!(below.1, 1080.0 - f64::from(HIGH) - OFF);
    assert!((below.0 - (1920.0 - f64::from(panel.wide)) / 2.0).abs() < 0.01);
    let above = (below.0, OFF);
    assert_eq!(corner(Some(area(100.0, 100.0, 800.0, 500.0))), below);
    assert_eq!(corner(Some(area(0.0, 900.0, 288.0, 180.0))), below);
    assert_eq!(corner(Some(area(600.0, 500.0, 800.0, 500.0))), above);
    assert_eq!(corner(Some(area(0.0, 0.0, 1920.0, 1080.0))), below);
}

#[test]
fn the_bar_is_painted_again_only_when_it_looks_different() {
    let look = Look::new(BUILT_IN.dark).unwrap();
    let mut panel = panel("Tablet", RATIO, false);
    let stands = Stands {
        active: false,
        under: None,
        unit: 1.0,
    };
    let first = panel.paint(&look, stands).unwrap();
    assert!(Rc::ptr_eq(&first, &panel.paint(&look, stands).unwrap()));
    for other in [
        Stands {
            active: true,
            ..stands
        },
        Stands {
            under: Some(Press::Active),
            ..stands
        },
        Stands {
            unit: 1.5,
            ..stands
        },
    ] {
        assert_ne!(first, panel.paint(&look, other).unwrap());
    }
    let sides = (first.width() as f32, first.height() as f32);
    assert_eq!(sides.0, (panel.wide + 2.0 * AROUND).round());
    assert_eq!(sides.1, HIGH + 2.0 * AROUND);
}
