use super::profiles::{gone_for_good, using, using_kept};
use super::*;
use bach_model::{DrawingArea, Point, Rect};

use crate::control::tablets::{Area, Asked};
use crate::kept::{DrawsOn, Tablet};

fn part(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        at: Point { x, y },
        size: Size { width, height },
    }
}

fn asks(bench: &mut Bench, asked: Asked) -> Result<Done, (Code, Option<usize>)> {
    tries(bench, Tried::Tablet(asked))
}

fn covers(bench: &Bench) -> Option<(u64, Option<Rect>)> {
    let (place, area) = bench.driver.draws_on()?;
    Some((place.0, area.map(|area| area.rect())))
}

fn told(monitor: Option<u64>, name: &str, part: Option<Rect>) -> Option<Area> {
    Some(Area {
        monitor,
        name: name.to_string(),
        part,
    })
}

#[test]
fn a_drawing_area_counts_at_once_and_is_written_down_only_when_it_is_kept() {
    let mut bench = using(vec![], vec![], &BOTH);
    let second = told_number(&bench, 2);
    let small = part(320, 180, 640, 400);
    let settled = Ok(Done::Settled);
    assert_eq!(
        (covers(&bench), bench.driver.area_told()),
        (None, (None, true))
    );

    assert_eq!(asks(&mut bench, Asked::Area(second, Some(small))), settled);
    assert_eq!(covers(&bench), Some((2, Some(small))));
    let area = told(Some(second), EIGHT, Some(small));
    assert_eq!(bench.driver.area_told(), (area.clone(), false));
    assert!(bench.fake.kept_all.is_empty());
    assert_eq!(asks(&mut bench, Asked::Revert), settled);
    assert_eq!(
        (covers(&bench), bench.driver.area_told()),
        (None, (None, true))
    );

    assert_eq!(asks(&mut bench, Asked::Area(second, Some(small))), settled);
    assert_eq!(asks(&mut bench, Asked::Keep), settled);
    assert_eq!(bench.driver.area_told(), (area, true));
    assert_eq!(asks(&mut bench, Asked::Area(second, None)), settled);
    assert_eq!(covers(&bench), Some((2, None)));
    assert_eq!(asks(&mut bench, Asked::Active), settled);
    assert_eq!(covers(&bench), None);
    assert_eq!(asks(&mut bench, Asked::Revert), settled);
    assert_eq!(covers(&bench), Some((2, Some(small))));
    let [kept] = bench.fake.kept_all.as_slice() else {
        panic!("written once");
    };

    let again = using_kept(vec![], vec![], kept.clone(), &BOTH);
    assert_eq!(covers(&again), Some((2, Some(small))));
    assert!(again.driver.area_told().1);
}

#[test]
fn a_drawing_area_waits_for_its_monitor_and_keeps_its_part_of_it() {
    let small = part(320, 180, 640, 360);
    let of = Size {
        width: 1280,
        height: 720,
    };
    let draws_on = Some(DrawsOn {
        monitor: EIGHT.to_string(),
        area: DrawingArea::new(small, of),
    });
    let kept = Kept {
        tablet: Tablet {
            draws_on,
            ..Tablet::default()
        },
        ..Kept::default()
    };
    let mut bench = using_kept(vec![], vec![], kept, &PANEL_ALONE);
    assert_eq!(covers(&bench), None);
    let away = told(None, EIGHT, Some(small));
    assert_eq!(bench.driver.area_told(), (away.clone(), true));

    rescan(&mut bench, 100, &BOTH);
    assert_eq!(covers(&bench), Some((2, Some(small))));
    let second = told_number(&bench, 2);
    let doubled = [sets(second, Setting::Scale(Scale::new(240).unwrap()))];
    assert!(changes(&mut bench, None, &doubled).is_ok());
    let half = told(Some(second), EIGHT, Some(part(160, 90, 320, 180)));
    assert_eq!(bench.driver.area_told(), (half, true));

    gone_for_good(&mut bench, &PANEL_ALONE);
    assert_eq!(
        (covers(&bench), bench.driver.area_told()),
        (None, (away, true))
    );
}

#[test]
fn a_tablet_is_turned_with_its_drawing_area_and_both_are_kept_together() {
    let mut bench = using(vec![], vec![], &BOTH);
    let second = told_number(&bench, 2);
    let lies = |bench: &Bench| (bench.driver.tablet_turned(), covers(bench));
    let wide = Some((2, Some(part(320, 180, 640, 400))));
    let high = Some((2, Some(part(440, 60, 400, 640))));
    let area = Asked::Area(second, Some(part(320, 180, 640, 400)));
    assert!(asks(&mut bench, area).is_ok());
    for (turned, on) in [
        (Turn::Right, high),
        (Turn::Right, high),
        (Turn::UpsideDown, wide),
        (Turn::Upright, wide),
        (Turn::Left, high),
    ] {
        let settled = Ok(Done::Settled);
        assert_eq!(asks(&mut bench, Asked::Turned(turned)), settled);
        assert_eq!(lies(&bench), (turned, on));
    }
    assert!(asks(&mut bench, Asked::Keep).is_ok());
    assert!(asks(&mut bench, Asked::Active).is_ok());
    assert!(asks(&mut bench, Asked::Turned(Turn::Upright)).is_ok());
    assert_eq!(lies(&bench), (Turn::Upright, None));
    assert!(!bench.driver.area_told().1);
    assert!(asks(&mut bench, Asked::Revert).is_ok());
    assert_eq!(lies(&bench), (Turn::Left, high));
    assert!(bench.driver.area_told().1);
    let [kept] = bench.fake.kept_all.as_slice() else {
        panic!("written once");
    };
    let again = using_kept(vec![], vec![], kept.clone(), &BOTH);
    assert_eq!(lies(&again), (Turn::Left, high));
}

#[test]
fn a_drawing_area_is_turned_as_it_stands_on_its_monitor_now() {
    let mut bench = using(vec![], vec![], &BOTH);
    let second = told_number(&bench, 2);
    let area = Asked::Area(second, Some(part(320, 180, 640, 360)));
    assert!(asks(&mut bench, area).is_ok());
    let monitor = [sets(second, Setting::Turn(Turn::Right))];
    assert!(changes(&mut bench, None, &monitor).is_ok());
    for (turned, on) in [
        (Turn::Upright, part(180, 320, 360, 640)),
        (Turn::Right, part(40, 460, 640, 360)),
        (Turn::UpsideDown, part(180, 320, 360, 640)),
    ] {
        assert!(asks(&mut bench, Asked::Turned(turned)).is_ok());
        let on = told(Some(second), EIGHT, Some(on));
        assert_eq!(bench.driver.area_told().0, on);
    }
}

#[test]
fn a_drawing_area_that_is_not_on_its_monitor_is_refused_and_leaves_the_one_before() {
    let mut bench = using(vec![], vec![], &BOTH);
    let second = told_number(&bench, 2);
    assert!(asks(&mut bench, Asked::Area(second, None)).is_ok());
    for (monitor, part, code) in [
        (99, None, Code::Monitor),
        (second, Some(part(0, 0, 0, 0)), Code::Setting),
        (second, Some(part(-1, 0, 100, 100)), Code::Setting),
        (second, Some(part(0, 1, 1280, 720)), Code::Setting),
    ] {
        let refused = asks(&mut bench, Asked::Area(monitor, part));
        assert_eq!(refused, Err((code, None)), "{part:?}");
        assert_eq!(covers(&bench), Some((2, None)));
    }
}

#[test]
fn a_drawing_area_waits_while_two_monitors_have_its_name() {
    let mut alike = Bench::new();
    alike.edids.insert(7, super::super::super::edid(77));
    alike.edids.insert(8, super::super::super::edid(77));
    alike.settle();
    let request = alike.last_look();
    alike.answer(&request, &PANEL_ALONE);
    alike.settle();
    let first = told_number(&alike, 1);
    let asked = Asked::Area(first, None);
    assert_eq!(asks(&mut alike, asked), Ok(Done::Settled));
    assert_eq!(covers(&alike), Some((1, None)));

    rescan(&mut alike, 100, &BOTH);
    assert_eq!(covers(&alike), None);
    assert_eq!(asks(&mut alike, asked), Err((Code::Ambiguous, None)));
    gone_for_good(&mut alike, &PANEL_ALONE);
    assert_eq!(covers(&alike), Some((1, None)));
}
