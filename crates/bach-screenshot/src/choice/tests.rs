use super::*;

const fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

const LARGE: Area = area(0.0, 0.0, 1920.0, 1080.0);
const SMALL: Area = area(1920.0, 40.0, 1000.0, 600.0);
const NOTES: Area = area(600.0, 300.0, 400.0, 300.0);
const TERMINAL: Area = area(1930.0, 50.0, 980.0, 590.0);
const RATIO: f64 = 1.6;

fn choosing(chosen: Chosen) -> Choice {
    let window = |area| Window {
        area,
        active: area == NOTES,
    };
    let windows = vec![window(NOTES), window(TERMINAL)];
    Choice::new(vec![LARGE, SMALL], windows, RATIO, chosen)
}

const fn part(screen: usize, area: Area) -> Chosen {
    Chosen::Part(Mark { screen, area })
}

fn dragged(before: Chosen, from: (usize, (f64, f64)), to: (f64, f64)) -> Chosen {
    let mut choice = choosing(before);
    choice.presses(from.0, from.1);
    choice.moves(from.0, to);
    assert!(choice.is_dragged());
    assert!(choice.lets_go());
    assert!(!choice.is_dragged());
    choice.chosen()
}

#[test]
fn a_drag_chooses_an_area_of_the_tablets_proportions_whichever_way_it_goes() {
    let drags = [
        ((500.0, 900.0), area(100.0, 100.0, 400.0, 250.0)),
        ((900.0, 300.0), area(100.0, 100.0, 320.0, 200.0)),
    ];
    for (to, chosen) in drags {
        assert_eq!(
            dragged(Chosen::Active, (0, (100.0, 100.0)), to),
            part(0, chosen)
        );
    }
    let back = dragged(Chosen::Active, (0, (800.0, 800.0)), (400.0, 700.0));
    assert_eq!(back, part(0, area(640.0, 700.0, 160.0, 100.0)));
    let on_the_other = dragged(Chosen::Active, (1, (10.0, 20.0)), (330.0, 520.0));
    assert_eq!(on_the_other, part(1, area(1930.0, 60.0, 320.0, 200.0)));
}

#[test]
fn a_drag_ends_at_the_edges_of_the_monitor_it_began_on() {
    let beyond = dragged(Chosen::Active, (0, (1600.0, 500.0)), (2400.0, 2000.0));
    assert_eq!(beyond, part(0, area(1600.0, 500.0, 320.0, 200.0)));
    let back = dragged(Chosen::Active, (1, (320.0, 100.0)), (-900.0, -900.0));
    assert_eq!(back, part(1, area(2080.0, 40.0, 160.0, 100.0)));
}

#[test]
fn an_area_is_large_enough_to_be_moved_and_stays_on_the_monitor() {
    let tiny = dragged(Chosen::Active, (0, (500.0, 500.0)), (510.0, 510.0));
    assert_eq!(tiny, part(0, area(500.0, 500.0, 100.0, 63.0)));
    let in_the_corner = dragged(Chosen::Active, (0, (1900.0, 1060.0)), (1915.0, 1075.0));
    assert_eq!(in_the_corner, part(0, area(1820.0, 1017.0, 100.0, 63.0)));
}

#[test]
fn the_area_is_moved_with_the_mouse_and_onto_another_monitor() {
    let before = part(0, area(100.0, 100.0, 1200.0, 750.0));
    let by = |to| dragged(before, (0, (200.0, 200.0)), to);
    let moved = |x, y| part(0, area(x, y, 1200.0, 750.0));
    assert_eq!(by((250.4, 190.0)), moved(150.0, 90.0));
    assert_eq!(by((0.0, 1070.0)), moved(0.0, 330.0));
    assert_eq!(
        by((2100.0, 200.0)),
        part(1, area(1960.0, 40.0, 960.0, 600.0))
    );
    let mut choice = choosing(before);
    choice.presses(0, (200.0, 200.0));
    choice.moves(0, (2100.0, 200.0));
    choice.moves(0, (220.0, 200.0));
    assert_eq!(choice.chosen(), moved(120.0, 100.0));
}

#[test]
fn the_lower_right_corner_resizes_the_area() {
    let before = part(0, area(100.0, 100.0, 320.0, 200.0));
    let to = |to| dragged(before, (0, (425.0, 295.0)), to);
    assert_eq!(
        to((585.0, 900.0)),
        part(0, area(100.0, 100.0, 480.0, 300.0))
    );
    assert_eq!(
        to((300.0, 200.0)),
        part(0, area(100.0, 100.0, 168.0, 105.0))
    );
    let over = |at| {
        let mut choice = choosing(before);
        choice.moves(0, at);
        choice.over()
    };
    assert_eq!(over((430.0, 310.0)), Over::Corner);
    assert_eq!(over((399.0, 279.0)), Over::Corner);
    assert_eq!(over((390.0, 270.0)), Over::Area);
    assert_eq!(over((443.0, 300.0)), Over::Rest);
}

#[test]
fn a_click_chooses_the_area_around_a_window_or_the_whole_monitor() {
    let clicked = |screen, at: (f64, f64)| {
        let mut choice = choosing(Chosen::Active);
        choice.presses(screen, at);
        choice.moves(screen, (at.0 + 2.0, at.1 - 2.0));
        assert!(!choice.is_dragged());
        assert!(choice.lets_go());
        choice.chosen()
    };
    let around = area(560.0, 300.0, 480.0, 300.0);
    assert_eq!(clicked(0, (700.0, 400.0)), part(0, around));
    assert_eq!(clicked(0, (50.0, 50.0)), Chosen::Monitor(0));
    assert_eq!(clicked(1, (500.0, 300.0)), Chosen::Monitor(1));
}

#[test]
fn a_window_that_leaves_no_room_for_the_tablets_proportions_gives_the_whole_monitor() {
    let window = |area| Window {
        area,
        active: false,
    };
    let wide = area(0.0, 40.0, 1920.0, 1040.0);
    let clicked = |screen, windows| {
        let mut choice = Choice::new(vec![screen], windows, RATIO, Chosen::Active);
        choice.presses(0, (700.0, 400.0));
        choice.lets_go();
        choice.chosen()
    };
    assert_eq!(clicked(LARGE, vec![window(wide)]), Chosen::Monitor(0));
    let high = area(480.0, 0.0, 960.0, 1080.0);
    let around = area(96.0, 0.0, 1728.0, 1080.0);
    assert_eq!(clicked(LARGE, vec![window(high)]), part(0, around));
    let low = area(400.0, 300.0, 800.0, 200.0);
    let around = area(400.0, 150.0, 800.0, 500.0);
    assert_eq!(clicked(LARGE, vec![window(low)]), part(0, around));
    let like_the_tablet = area(0.0, 0.0, 1600.0, 1000.0);
    assert_eq!(clicked(like_the_tablet, vec![]), Chosen::Monitor(0));
}

#[test]
fn a_click_on_the_area_changes_nothing() {
    let before = part(0, area(600.0, 300.0, 320.0, 200.0));
    for at in [(700.0, 400.0), (920.0, 500.0)] {
        let mut choice = choosing(before);
        choice.presses(0, at);
        choice.moves(0, (at.0 + 2.0, at.1 - 2.0));
        assert!(!choice.lets_go());
        assert_eq!(choice.chosen(), before);
    }
    assert!(!choosing(before).lets_go());
}

#[test]
fn a_drag_whose_mouse_is_gone_leaves_the_area_as_it_was() {
    let mut choice = choosing(Chosen::Monitor(1));
    choice.presses(0, (100.0, 100.0));
    choice.moves(0, (500.0, 500.0));
    choice.loses_the_mouse();
    assert_eq!(choice.chosen(), Chosen::Monitor(1));
    assert!(!choice.lets_go());
}

#[test]
fn what_a_click_would_choose_is_told_only_beside_the_area() {
    let mut choice = choosing(part(0, area(600.0, 300.0, 320.0, 200.0)));
    assert_eq!(choice.hovered(), None);
    let mark = |screen, area| Some(Mark { screen, area });
    choice.moves(0, (980.0, 580.0));
    assert_eq!(choice.hovered(), mark(0, NOTES));
    choice.moves(0, (50.0, 50.0));
    assert_eq!(choice.hovered(), mark(0, LARGE));
    choice.moves(0, (700.0, 400.0));
    assert_eq!(choice.hovered(), None);
    choice.moves(0, (980.0, 580.0));
    choice.presses(0, (980.0, 580.0));
    assert_eq!(choice.hovered(), None);
    choice.loses_the_mouse();
    assert_eq!(choice.hovered(), None);
    choice.takes(Chosen::Monitor(0));
    choice.moves(0, (50.0, 50.0));
    assert_eq!(choice.hovered(), None);
}

#[test]
fn a_drag_that_began_on_a_window_and_ended_beside_its_area_marks_nothing() {
    let mut choice = choosing(Chosen::Active);
    choice.presses(0, (700.0, 400.0));
    choice.moves(0, (1000.0, 1000.0));
    assert!(choice.lets_go());
    assert_eq!(choice.chosen(), part(0, area(700.0, 400.0, 300.0, 188.0)));
    assert_eq!(choice.hovered(), None);
    choice.moves(0, (1000.0, 1001.0));
    assert_eq!(choice.hovered().map(|mark| mark.area), Some(LARGE));
}

#[test]
fn the_active_monitor_is_shown_where_the_mouse_is() {
    let mut choice = choosing(Chosen::Active);
    let shown = |choice: &Choice| choice.shown().map(|mark| mark.screen);
    assert_eq!(shown(&choice), Some(0));
    choice.moves(1, (5.0, 5.0));
    assert_eq!(shown(&choice), Some(1));
    choice.takes(Chosen::Monitor(0));
    assert_eq!(shown(&choice), Some(0));
}

#[test]
fn bach_is_asked_for_the_place_on_the_monitor() {
    let asks = |chosen| choosing(chosen).asks(|screen| [Some(3), Some(8)][screen]);
    assert_eq!(asks(Chosen::Active).unwrap(), "tablet area active");
    assert_eq!(asks(Chosen::Monitor(1)).unwrap(), "tablet area 8");
    let area = area(1930.0, 40.0, 320.0, 200.0);
    assert_eq!(
        asks(part(1, area)).unwrap(),
        "tablet area 8 x=10 y=0 width=320 height=200"
    );
    assert_eq!(choosing(Chosen::Monitor(1)).asks(|_| None), None);
}

#[test]
fn the_place_of_the_pen_is_found_on_the_tablet() {
    let on = |chosen, screen, at| choosing(chosen).on_the_tablet(screen, at).unwrap();
    let near = |one: (f64, f64), other: (f64, f64)| {
        (one.0 - other.0).abs() < 1e-9 && (one.1 - other.1).abs() < 1e-9
    };
    let of = part(1, area(1930.0, 60.0, 320.0, 200.0));
    assert!(near(on(of, 1, (10.0, 20.0)), (0.0, 0.0)));
    assert!(near(on(of, 1, (90.0, 120.0)), (0.25, 0.5)));
    assert!(near(on(of, 1, (900.0, 520.0)), (1.0, 1.0)));
    let whole = Chosen::Monitor(0);
    assert!(near(on(whole, 0, (0.0, 0.0)), (0.0, 0.05)));
    assert!(near(on(whole, 0, (1920.0, 1080.0)), (1.0, 0.95)));
    assert!(near(on(Chosen::Active, 1, (500.0, 300.0)), (0.5, 0.5)));
    let upright = area(0.0, 0.0, 500.0, 1000.0);
    let choice = Choice::new(vec![upright], vec![], RATIO, Chosen::Active);
    let share = choice.on_the_tablet(0, (0.0, 1000.0)).unwrap();
    assert!(near(share, (0.34375, 1.0)), "{share:?}");
}
