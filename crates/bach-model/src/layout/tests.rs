use super::*;
use crate::identity::{Key, Serial};

const HDMI: u32 = 11;
const DISPLAY_PORT: u32 = 10;
const PANEL: u32 = 14;

fn key(serial: u32) -> Option<Key> {
    Some(Key {
        maker: *b"DEL",
        product: 0x1234,
        serial: Some(Serial::Number(serial)),
        week: 10,
        year: 2024,
    })
}

fn port(kind: u32, number: u32) -> Port {
    Port {
        card: "pci-0000:00:02.0".to_string(),
        kind,
        number,
        chain: Vec::new(),
    }
}

fn screen(place: u64, key: Option<Key>, port: Port, width: u32, height: u32) -> Screen {
    Screen {
        place: PlaceId(place),
        monitor: Connected { key, port },
        size: Size { width, height },
        wished: None,
    }
}

fn wide(place: u64, serial: u32, socket: u32) -> Screen {
    screen(place, key(serial), port(HDMI, socket), 1920, 1080)
}

fn panel(place: u64) -> Screen {
    screen(place, key(900), port(PANEL, 1), 1280, 800)
}

fn at(layouts: &Layouts, place: u64) -> (i32, i32) {
    let spot = layouts
        .shown()
        .iter()
        .find(|spot| spot.place == PlaceId(place))
        .unwrap();
    (spot.at.x, spot.at.y)
}

fn spots(layouts: &Layouts) -> Vec<(Point, Size)> {
    layouts
        .shown()
        .iter()
        .map(|spot| (spot.at, spot.size))
        .collect()
}

fn member(key: Option<Key>, port: Port, x: i32, y: i32, width: u32, height: u32) -> Member {
    Member {
        monitor: Connected { key, port },
        at: Point { x, y },
        size: Size { width, height },
    }
}

fn settled(layouts: &mut Layouts, screens: &[Screen]) -> Arranged {
    let arranged = layouts.arrange(screens);
    layouts.remember();
    arranged
}

fn two(left: Screen, right: Screen) -> Arrangement {
    let width = i32::try_from(left.size.width).unwrap();
    Arrangement {
        members: vec![
            Member {
                monitor: left.monitor,
                at: Point { x: 0, y: 0 },
                size: left.size,
            },
            Member {
                monitor: right.monitor,
                at: Point { x: width, y: 0 },
                size: right.size,
            },
        ],
    }
}

#[test]
fn a_single_screen_sits_at_the_corner() {
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&[wide(1, 1, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Order,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 1), (0, 0));
}

#[test]
fn arranging_remembers_nothing_and_remembering_is_asked_for() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(1, 1, 1)]);
    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    layouts.arrange(&[wide(2, 2, 2)]);
    layouts.arrange(&[]);
    assert!(layouts.known().is_empty());
    assert!(!layouts.remember());

    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    assert!(layouts.remember());
    assert_eq!(layouts.known(), [two(wide(1, 1, 1), wide(2, 2, 2))]);
    assert!(!layouts.remember());
    assert_eq!(layouts.known().len(), 1);
}

#[test]
fn a_set_that_is_only_shown_costs_the_memory_nothing() {
    let single = |n: u32| Arrangement {
        members: vec![member(key(n), port(HDMI, 1), 0, 0, 800, 600)],
    };
    let count = u32::try_from(SETS).unwrap();
    let mut layouts = Layouts::new((0..count).map(single).collect());
    let full = layouts.known().to_vec();

    let nameless = screen(1, None, port(DISPLAY_PORT, 3), 1024, 768);
    assert_eq!(layouts.arrange(&[nameless]).basis, Basis::Order);
    assert_eq!(layouts.known(), full);
    let named = screen(1, key(5000), port(DISPLAY_PORT, 3), 2560, 1440);
    assert_eq!(layouts.arrange(&[named]).basis, Basis::Desktop);
    assert_eq!(layouts.known(), full);
    assert_eq!(
        layouts
            .arrange(&[screen(2, key(0), port(HDMI, 1), 800, 600)])
            .basis,
        Basis::Memory
    );
    assert_eq!(layouts.known(), full, "using a set does not move it either");

    layouts.arrange(&[screen(1, key(5000), port(DISPLAY_PORT, 3), 2560, 1440)]);
    assert!(layouts.remember());
    assert_eq!(layouts.known().len(), SETS);
    assert_eq!(layouts.known()[0], single(1));
    assert_eq!(layouts.known()[SETS - 1].members[0].monitor.key, key(5000));
}

#[test]
fn with_nothing_to_go_by_screens_stand_in_the_order_of_their_sockets() {
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&[wide(5, 3, 3), wide(6, 1, 1), wide(7, 2, 2)]);
    assert_eq!(arranged.basis, Basis::Order);
    assert_eq!(at(&layouts, 6), (0, 0));
    assert_eq!(at(&layouts, 7), (1920, 0));
    assert_eq!(at(&layouts, 5), (3840, 0));

    let mut layouts = Layouts::default();
    let twin = |place| screen(place, None, port(HDMI, 4), 1024, 768);
    layouts.arrange(&[twin(9), twin(8)]);
    assert_eq!(at(&layouts, 8), (0, 0));
    assert_eq!(at(&layouts, 9), (1024, 0));
}

#[test]
fn with_nothing_to_go_by_the_laptop_panel_goes_first() {
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&[wide(1, 1, 1), panel(2)]);
    assert_eq!(arranged.basis, Basis::Order);
    assert_eq!(at(&layouts, 2), (0, 0));
    assert_eq!(at(&layouts, 1), (1280, 0));
    assert!(port(PANEL, 1) > port(HDMI, 1));
}

#[test]
fn every_kind_of_built_in_panel_counts_as_one() {
    for kind in [7, 14, 16] {
        assert!(built_in(&port(kind, 1)), "{kind}");
    }
    for kind in [0, 10, 11, 15] {
        assert!(!built_in(&port(kind, 1)), "{kind}");
    }
}

#[test]
fn screens_that_join_go_to_the_right_in_the_order_of_their_sockets() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(1, 1, 5)]);
    let arranged = layouts.arrange(&[
        wide(2, 3, 3),
        screen(3, key(2), port(HDMI, 2), 2560, 1440),
        wide(1, 1, 5),
    ]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 3), (1920, 0));
    assert_eq!(at(&layouts, 2), (4480, 0));
    assert!(sound(&spots(&layouts)));
}

#[test]
fn a_laptop_panel_that_joins_goes_to_the_right_like_any_other() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2), panel(3)]);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 3), (3840, 0));

    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(1, 1, 1)]);
    let arranged = layouts.arrange(&[wide(1, 1, 1), panel(2), wide(3, 3, 3)]);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 3), (1920, 0));
    assert_eq!(at(&layouts, 2), (3840, 0));
}

#[test]
fn when_one_leaves_the_others_close_the_gap_and_keep_their_order() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(3, 3, 1)]);
    layouts.arrange(&[wide(3, 3, 1), wide(2, 2, 2)]);
    layouts.arrange(&[wide(3, 3, 1), wide(2, 2, 2), wide(1, 1, 3)]);
    assert_eq!(at(&layouts, 3), (0, 0));
    assert_eq!(at(&layouts, 1), (3840, 0));
    let arranged = layouts.arrange(&[wide(1, 1, 3), wide(3, 3, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 3), (0, 0));
    assert_eq!(at(&layouts, 1), (1920, 0));

    let arranged = layouts.arrange(&[wide(1, 1, 3)]);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!(at(&layouts, 1), (0, 0));
}

#[test]
fn a_screen_that_joins_leaves_the_others_exactly_where_they_are() {
    let stacked = Arrangement {
        members: vec![
            member(key(1), port(HDMI, 1), 0, 0, 1920, 1080),
            member(key(2), port(HDMI, 2), 320, 1080, 2560, 1440),
        ],
    };
    let mut layouts = Layouts::new(vec![stacked]);
    let lower = || screen(2, key(2), port(HDMI, 2), 2560, 1440);
    assert_eq!(
        layouts.arrange(&[wide(1, 1, 1), lower()]).basis,
        Basis::Memory
    );
    assert_eq!(at(&layouts, 2), (320, 1080));

    let arranged = layouts.arrange(&[wide(3, 3, 3), wide(1, 1, 1), lower()]);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 2), (320, 1080));
    assert_eq!(at(&layouts, 3), (2880, 1080));
    assert!(sound(&spots(&layouts)));
}

#[test]
fn a_new_set_takes_the_layout_of_the_largest_set_in_it_that_is_remembered() {
    let b_left_of_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_left_of_a.clone()]);
    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Part,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 2), (0, 0));
    assert_eq!(at(&layouts, 1), (1920, 0));
    assert_eq!(at(&layouts, 3), (3840, 0));
    assert_eq!(layouts.known(), [b_left_of_a]);
}

#[test]
fn of_remembered_sets_of_one_size_the_one_used_last_is_taken() {
    let b_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let d_c = two(wide(0, 4, 4), wide(0, 3, 3));
    let all = [wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3), wide(4, 4, 4)];
    let from_the_left = |layouts: &Layouts| {
        let mut places: Vec<(i32, u64)> = layouts
            .shown()
            .iter()
            .map(|spot| (spot.at.x, spot.place.0))
            .collect();
        places.sort_unstable();
        places
            .into_iter()
            .map(|(_, place)| place)
            .collect::<Vec<_>>()
    };

    let mut layouts = Layouts::new(vec![b_a.clone(), d_c.clone()]);
    assert_eq!(layouts.arrange(&all).basis, Basis::Part);
    assert_eq!(from_the_left(&layouts), [4, 3, 1, 2]);

    let mut layouts = Layouts::new(vec![d_c, b_a]);
    assert_eq!(layouts.arrange(&all).basis, Basis::Part);
    assert_eq!(from_the_left(&layouts), [2, 1, 3, 4]);
}

#[test]
fn a_larger_remembered_set_is_taken_before_a_smaller_one_used_later() {
    let c_b_a = Arrangement {
        members: vec![
            member(key(3), port(HDMI, 3), 0, 0, 1920, 1080),
            member(key(2), port(HDMI, 2), 1920, 0, 1920, 1080),
            member(key(1), port(HDMI, 1), 3840, 0, 1920, 1080),
        ],
    };
    let a_b = two(wide(0, 1, 1), wide(0, 2, 2));
    let mut layouts = Layouts::new(vec![c_b_a, a_b]);
    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3), wide(4, 4, 4)]);
    assert_eq!(arranged.basis, Basis::Part);
    assert_eq!(at(&layouts, 3), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 1), (3840, 0));
    assert_eq!(at(&layouts, 4), (5760, 0));
}

#[test]
fn what_is_on_the_desktop_counts_as_used_last() {
    let c_a = two(wide(0, 3, 3), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![c_a]);
    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));
    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)]);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 3), (3840, 0));
}

#[test]
fn a_remembered_set_larger_than_what_stays_on_the_desktop_is_taken() {
    let c_b = two(wide(0, 3, 3), wide(0, 2, 2));
    let mut layouts = Layouts::new(vec![c_b]);
    layouts.arrange(&[wide(1, 1, 1)]);
    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)]);
    assert_eq!(arranged.basis, Basis::Part);
    assert_eq!(at(&layouts, 3), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 1), (3840, 0));
}

#[test]
fn a_remembered_part_whose_size_changed_is_packed_in_its_remembered_order() {
    let b_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_a]);
    let arranged = layouts.arrange(&[
        wide(1, 1, 1),
        screen(2, key(2), port(HDMI, 2), 1280, 720),
        wide(3, 3, 3),
    ]);
    assert_eq!(arranged.basis, Basis::Part);
    assert_eq!(at(&layouts, 2), (0, 0));
    assert_eq!(at(&layouts, 1), (1280, 0));
    assert_eq!(at(&layouts, 3), (3200, 0));
}

#[test]
fn places_that_stay_keep_their_spots_when_their_sockets_change() {
    let twin = |place, socket| screen(place, key(7), port(HDMI, socket), 1920, 1080);
    let mut layouts = Layouts::new(vec![two(twin(0, 1), twin(0, 2))]);
    assert_eq!(
        layouts.arrange(&[twin(1, 1), twin(2, 2)]).basis,
        Basis::Memory
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));

    let arranged = layouts.arrange(&[twin(1, 3), twin(2, 2)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    let arranged = layouts.arrange(&[twin(1, 3), twin(2, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));

    assert!(layouts.remember());
    assert_eq!(layouts.known(), [two(twin(0, 3), twin(0, 1))]);
    layouts.arrange(&[]);
    assert_eq!(
        layouts.arrange(&[twin(5, 1), twin(6, 3)]).basis,
        Basis::Memory
    );
    assert_eq!((at(&layouts, 6), at(&layouts, 5)), ((0, 0), (1920, 0)));
}

#[test]
fn a_name_that_arrives_lets_the_memory_place_the_same_places() {
    let b_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_a]);
    let nameless = |place, socket| screen(place, None, port(HDMI, socket), 1920, 1080);
    assert_eq!(
        layouts.arrange(&[nameless(1, 1), nameless(2, 2)]).basis,
        Basis::Order
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));
    let arranged = layouts.arrange(&[wide(1, 1, 1), nameless(2, 2)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Memory,
            moved: true
        }
    );
    assert_eq!((at(&layouts, 2), at(&layouts, 1)), ((0, 0), (1920, 0)));
}

#[test]
fn while_a_monitor_is_held_the_memory_moves_nothing_that_stands() {
    let e_d_c = Arrangement {
        members: vec![
            member(key(5), port(HDMI, 5), 0, 0, 1920, 1080),
            member(key(4), port(HDMI, 4), 1920, 0, 1920, 1080),
            member(key(3), port(HDMI, 3), 3840, 0, 1920, 1080),
        ],
    };
    let mut layouts = Layouts::new(vec![e_d_c.clone()]);
    let a_b = [wide(1, 1, 1), wide(2, 2, 2)];
    let dock = [wide(5, 5, 5), wide(3, 3, 3), wide(4, 4, 4)];
    let all: Vec<Screen> = a_b.iter().chain(&dock).cloned().collect();
    layouts.arrange(&a_b);

    let arranged = layouts.arrange_around(&all);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: true
        }
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));
    assert_eq!(at(&layouts, 3), (3840, 0));
    assert_eq!(at(&layouts, 4), (5760, 0));
    assert_eq!(at(&layouts, 5), (7680, 0));
    assert!(sound(&spots(&layouts)));
    assert!(!layouts.arrange_around(&all).moved);
    assert!(!layouts.remember(), "what stands only for now is not kept");
    assert_eq!(layouts.known(), [e_d_c]);

    let arranged = layouts.arrange(&all);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Part,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 5), (0, 0));
    assert_eq!(at(&layouts, 4), (1920, 0));
    assert_eq!(at(&layouts, 3), (3840, 0));
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((5760, 0), (7680, 0)));
    assert!(!layouts.arrange(&all).moved);
    assert!(layouts.remember());
}

#[test]
fn a_whole_set_that_is_remembered_waits_for_the_hold_to_end_too() {
    let c_b_a = Arrangement {
        members: vec![
            member(key(3), port(HDMI, 3), 0, 0, 1920, 1080),
            member(key(2), port(HDMI, 2), 1920, 0, 1920, 1080),
            member(key(1), port(HDMI, 1), 3840, 0, 1920, 1080),
        ],
    };
    let mut layouts = Layouts::new(vec![c_b_a]);
    let all = [wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)];
    layouts.arrange(&all[..2]);
    assert_eq!(layouts.arrange_around(&all).basis, Basis::Desktop);
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 3), (3840, 0));

    assert_eq!(layouts.arrange(&all).basis, Basis::Memory);
    assert_eq!(at(&layouts, 3), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 1), (3840, 0));
}

#[test]
fn one_that_leaves_during_a_hold_lets_the_rest_close_the_gap_without_the_memory() {
    let c_a = two(wide(0, 3, 3), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![c_a]);
    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    layouts.arrange_around(&[wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)]);
    let arranged = layouts.arrange_around(&[wide(1, 1, 1), wide(3, 3, 3)]);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!((at(&layouts, 1), at(&layouts, 3)), ((0, 0), (1920, 0)));
    assert!(!layouts.remember());

    let arranged = layouts.arrange(&[wide(1, 1, 1), wide(3, 3, 3)]);
    assert_eq!(arranged.basis, Basis::Memory);
    assert_eq!((at(&layouts, 3), at(&layouts, 1)), ((0, 0), (1920, 0)));
}

#[test]
fn one_that_only_leaves_during_a_hold_is_made_up_for_when_the_hold_ends() {
    let c_a = two(wide(0, 3, 3), wide(0, 1, 1));
    let a_b_c = Arrangement {
        members: vec![
            member(key(1), port(HDMI, 1), 0, 0, 1920, 1080),
            member(key(2), port(HDMI, 2), 1920, 0, 1920, 1080),
            member(key(3), port(HDMI, 3), 3840, 0, 1920, 1080),
        ],
    };
    let known = vec![c_a.clone(), a_b_c.clone()];
    let mut layouts = Layouts::new(known.clone());
    let all = [wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)];
    let a_c = [wide(1, 1, 1), wide(3, 3, 3)];
    assert_eq!(layouts.arrange(&all).basis, Basis::Memory);

    let arranged = layouts.arrange_around(&a_c);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: true
        }
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 3)), ((0, 0), (1920, 0)));
    assert!(!layouts.arrange_around(&a_c).moved);
    assert!(!layouts.remember(), "the gap was only closed for now");
    assert_eq!(layouts.known(), known);

    let arranged = layouts.arrange(&a_c);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Memory,
            moved: true
        }
    );
    assert_eq!((at(&layouts, 3), at(&layouts, 1)), ((0, 0), (1920, 0)));
    assert!(!layouts.arrange(&a_c).moved);
    assert!(layouts.remember());
    assert_eq!(layouts.known(), [a_b_c, c_a]);
}

#[test]
fn a_name_that_only_arrives_during_a_hold_is_made_up_for_when_the_hold_ends() {
    let b_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_a.clone()]);
    let nameless = screen(1, None, port(HDMI, 1), 1920, 1080);
    assert_eq!(
        layouts.arrange(&[nameless, wide(2, 2, 2)]).basis,
        Basis::Order
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));

    let named = [wide(1, 1, 1), wide(2, 2, 2)];
    let arranged = layouts.arrange_around(&named);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert!(
        !layouts.remember(),
        "the memory has not been asked about this name"
    );
    assert_eq!(layouts.known(), std::slice::from_ref(&b_a));

    let arranged = layouts.arrange(&named);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Memory,
            moved: true
        }
    );
    assert_eq!((at(&layouts, 2), at(&layouts, 1)), ((0, 0), (1920, 0)));
    assert_eq!(layouts.known(), [b_a]);
}

#[test]
fn one_that_came_and_went_during_a_hold_leaves_the_places_that_stay_unasked() {
    let twin = |place, socket| screen(place, key(7), port(HDMI, socket), 1920, 1080);
    let mut layouts = Layouts::new(vec![two(twin(0, 1), twin(0, 2))]);
    assert_eq!(
        layouts.arrange(&[twin(1, 1), twin(2, 2)]).basis,
        Basis::Memory
    );
    layouts.arrange_around(&[twin(1, 3), twin(2, 2), wide(3, 9, 5)]);
    assert_eq!(at(&layouts, 3), (3840, 0));
    assert!(!layouts.remember());
    layouts.arrange_around(&[twin(1, 3), twin(2, 1)]);
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));

    let arranged = layouts.arrange(&[twin(1, 3), twin(2, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));
    assert!(layouts.remember());
    assert_eq!(layouts.known(), [two(twin(0, 3), twin(0, 1))]);
}

#[test]
fn the_same_places_get_back_the_spots_they_had_before_the_hold() {
    let mut layouts = Layouts::default();
    let all = [wide(1, 1, 1), wide(2, 2, 2), wide(3, 3, 3)];
    assert_eq!(layouts.arrange(&all).basis, Basis::Order);
    assert!(layouts.remember());
    let known = layouts.known().to_vec();

    layouts.arrange_around(&[wide(1, 1, 1), wide(3, 3, 3)]);
    assert_eq!((at(&layouts, 1), at(&layouts, 3)), ((0, 0), (1920, 0)));
    layouts.arrange_around(&[wide(1, 1, 1), wide(3, 3, 3), wide(2, 2, 2)]);
    assert_eq!(at(&layouts, 2), (3840, 0));
    assert!(!layouts.remember(), "the row stands this way only for now");
    assert_eq!(layouts.known(), known);

    let arranged = layouts.arrange(&all);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 1), (0, 0));
    assert_eq!(at(&layouts, 2), (1920, 0));
    assert_eq!(at(&layouts, 3), (3840, 0));
    assert_eq!(layouts.known(), known);
}

#[test]
fn with_nothing_on_the_desktop_there_is_nothing_to_hold_still() {
    let b_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_a]);
    let arranged = layouts.arrange_around(&[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!(arranged.basis, Basis::Memory);
    assert_eq!((at(&layouts, 2), at(&layouts, 1)), ((0, 0), (1920, 0)));
    assert!(
        !layouts.remember(),
        "it is the newest in the memory as it is"
    );
    layouts.arrange(&[]);
    layouts.arrange_around(&[wide(1, 1, 1)]);
    assert!(layouts.remember());
}

#[test]
fn a_set_seen_before_comes_back_as_it_was_whatever_the_order_of_arrival() {
    let mut layouts = Layouts::default();
    settled(&mut layouts, &[wide(1, 1, 1)]);
    settled(&mut layouts, &[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));
    layouts.arrange(&[]);
    assert!(layouts.shown().is_empty());

    settled(&mut layouts, &[wide(3, 2, 2)]);
    assert_eq!(at(&layouts, 3), (0, 0));
    let arranged = layouts.arrange(&[wide(3, 2, 2), wide(4, 1, 1)]);
    assert_eq!(arranged.basis, Basis::Memory);
    assert_eq!(at(&layouts, 4), (0, 0));
    assert_eq!(at(&layouts, 3), (1920, 0));
}

#[test]
fn a_set_is_the_same_set_on_other_sockets() {
    let mut layouts = Layouts::default();
    settled(&mut layouts, &[wide(1, 1, 1), wide(2, 2, 2)]);
    layouts.arrange(&[]);
    let arranged = layouts.arrange(&[
        screen(5, key(2), port(DISPLAY_PORT, 1), 1920, 1080),
        screen(6, key(1), port(DISPLAY_PORT, 4), 1920, 1080),
    ]);
    assert_eq!(arranged.basis, Basis::Memory);
    assert_eq!(at(&layouts, 6), (0, 0));
    assert_eq!(at(&layouts, 5), (1920, 0));
    assert!(layouts.remember(), "the new sockets are written down");
    assert_eq!(layouts.known().len(), 1);
    assert_eq!(
        layouts.known()[0].members[0].monitor.port,
        port(DISPLAY_PORT, 4)
    );
}

#[test]
fn identical_monitors_are_told_apart_by_their_sockets() {
    let twin = |place, socket| screen(place, key(7), port(HDMI, socket), 1920, 1080);
    let mut layouts = Layouts::default();
    layouts.arrange(&[twin(1, 2)]);
    settled(&mut layouts, &[twin(1, 2), twin(2, 1)]);
    assert_eq!((at(&layouts, 1), at(&layouts, 2)), ((0, 0), (1920, 0)));
    layouts.arrange(&[]);
    let arranged = layouts.arrange(&[twin(3, 1), twin(4, 2)]);
    assert_eq!(arranged.basis, Basis::Memory);
    assert_eq!(at(&layouts, 4), (0, 0));
    assert_eq!(at(&layouts, 3), (1920, 0));
}

#[test]
fn monitors_without_a_name_are_remembered_by_their_sockets() {
    let nameless = |place, socket| screen(place, None, port(HDMI, socket), 1024, 768);
    let mut layouts = Layouts::default();
    layouts.arrange(&[nameless(1, 2)]);
    settled(&mut layouts, &[nameless(1, 2), nameless(2, 1)]);
    layouts.arrange(&[]);
    let arranged = layouts.arrange(&[nameless(3, 1), nameless(4, 2)]);
    assert_eq!(arranged.basis, Basis::Memory);
    assert_eq!(at(&layouts, 4), (0, 0));
    assert_eq!(at(&layouts, 3), (1024, 0));

    layouts.arrange(&[]);
    let arranged = layouts.arrange(&[nameless(5, 1), nameless(6, 3)]);
    assert_eq!(arranged.basis, Basis::Order);
}

#[test]
fn a_set_with_one_monitor_swapped_for_another_is_another_set() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(2, 2, 2)]);
    settled(&mut layouts, &[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!(at(&layouts, 2), (0, 0));
    layouts.arrange(&[]);
    let arranged = settled(&mut layouts, &[wide(3, 3, 2), wide(4, 1, 1)]);
    assert_eq!(arranged.basis, Basis::Order);
    assert_eq!(at(&layouts, 4), (0, 0));
    assert_eq!(at(&layouts, 3), (1920, 0));
    assert_eq!(layouts.known().len(), 2);
}

#[test]
fn a_changed_size_packs_the_row_again_in_the_remembered_order() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(2, 2, 2)]);
    settled(&mut layouts, &[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!((at(&layouts, 2), at(&layouts, 1)), ((0, 0), (1920, 0)));
    layouts.arrange(&[]);
    let smaller = || screen(2, key(2), port(HDMI, 2), 1280, 720);
    let arranged = layouts.arrange(&[wide(1, 1, 1), smaller()]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Memory,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 2), (0, 0));
    assert_eq!(at(&layouts, 1), (1280, 0));
    assert!(sound(&spots(&layouts)));
    assert_eq!(layouts.known(), [two(wide(0, 2, 2), wide(0, 1, 1))]);
    assert!(layouts.remember());
    assert_eq!(layouts.known(), [two(smaller(), wide(0, 1, 1))]);
}

#[test]
fn arranging_the_same_set_again_moves_nothing() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    let before = layouts.clone();
    let arranged = layouts.arrange(&[wide(2, 2, 2), wide(1, 1, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert_eq!(layouts.shown(), before.shown());

    layouts.remember();
    let before = layouts.clone();
    let arranged = layouts.arrange(&[wide(2, 2, 2), wide(1, 1, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert_eq!(layouts.shown(), before.shown());
    assert!(!layouts.remember());
    assert_eq!(layouts.known(), before.known());
}

#[test]
fn no_screens_show_nothing_and_forget_nothing() {
    let mut layouts = Layouts::default();
    assert_eq!(
        layouts.arrange(&[]),
        Arranged {
            basis: Basis::Nothing,
            moved: false
        }
    );
    assert!(!layouts.remember());
    settled(&mut layouts, &[wide(1, 1, 1), wide(2, 2, 2)]);
    let known = layouts.known().to_vec();
    assert_eq!(
        layouts.arrange(&[]),
        Arranged {
            basis: Basis::Nothing,
            moved: true
        }
    );
    assert!(layouts.shown().is_empty());
    assert!(!layouts.remember());
    assert_eq!(layouts.known(), known);
}

#[test]
fn only_so_many_sets_are_remembered_and_the_one_used_longest_ago_is_forgotten() {
    let mut layouts = Layouts::default();
    let pair = |n: u32| [wide(1, 1, 1), wide(2, 1000 + n, 2)];
    for n in 0..u32::try_from(SETS).unwrap() {
        layouts.arrange(&[]);
        settled(&mut layouts, &pair(n));
    }
    assert_eq!(layouts.known().len(), SETS);
    layouts.arrange(&[]);
    assert_eq!(settled(&mut layouts, &pair(0)).basis, Basis::Memory);
    layouts.arrange(&[]);
    settled(&mut layouts, &pair(5000));
    assert_eq!(layouts.known().len(), SETS);
    layouts.arrange(&[]);
    assert_eq!(layouts.arrange(&pair(0)).basis, Basis::Memory);
    layouts.arrange(&[]);
    assert_eq!(layouts.arrange(&pair(1)).basis, Basis::Order);
}

#[test]
fn more_screens_than_a_set_may_hold_are_arranged_and_not_remembered() {
    let many: Vec<Screen> = (0..u32::try_from(SCREENS).unwrap() + 1)
        .map(|n| wide(u64::from(n) + 1, n + 1, n + 1))
        .collect();
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&many);
    assert_eq!(arranged.basis, Basis::Order);
    assert_eq!(layouts.shown().len(), SCREENS + 1);
    assert_eq!(at(&layouts, 17), (1920 * 16, 0));
    assert!(sound(&spots(&layouts)));
    assert!(!layouts.remember());
    assert!(layouts.known().is_empty());

    layouts.arrange(&many[..SCREENS]);
    assert!(layouts.remember());
    assert_eq!(layouts.known()[0].members.len(), SCREENS);
}

#[test]
fn a_screen_with_an_impossible_size_or_a_place_given_twice_is_left_out() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[
        screen(1, key(1), port(HDMI, 1), 0, 1080),
        screen(2, key(2), port(HDMI, 2), 1920, EDGE + 1),
        wide(3, 3, 3),
        wide(3, 4, 4),
        screen(4, key(5), port(HDMI, 5), EDGE, EDGE),
    ]);
    assert_eq!(layouts.shown().len(), 2);
    assert_eq!(at(&layouts, 3), (0, 0));
    assert_eq!(at(&layouts, 4), (1920, 0));
    assert!(layouts.remember());
    let known = &layouts.known()[0];
    assert_eq!(known.members.len(), 2);
    assert_eq!(known.members[0].monitor.key, key(3));
}

#[test]
fn what_is_remembered_is_used_as_it_is_while_the_sizes_are_the_same() {
    let stacked = Arrangement {
        members: vec![
            member(key(1), port(HDMI, 1), 0, 0, 1920, 1080),
            member(key(2), port(HDMI, 2), 320, 1080, 1280, 720),
        ],
    };
    let mut layouts = Layouts::new(vec![stacked.clone()]);
    let arranged = layouts.arrange(&[screen(1, key(2), port(HDMI, 2), 1280, 720), wide(2, 1, 1)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Memory,
            moved: true
        }
    );
    assert_eq!(at(&layouts, 2), (0, 0));
    assert_eq!(at(&layouts, 1), (320, 1080));
    assert!(!layouts.remember());
    assert_eq!(layouts.known(), [stacked]);

    layouts.arrange(&[screen(1, key(2), port(HDMI, 2), 1280, 1024), wide(2, 1, 1)]);
    assert_eq!(at(&layouts, 2), (0, 0));
    assert_eq!(at(&layouts, 1), (1920, 0));
}

#[test]
fn an_arrangement_is_sound_only_without_overlap_gap_or_offset() {
    let one = |x, y, width, height| (Point { x, y }, Size { width, height });
    assert!(sound(&[one(0, 0, 100, 100)]));
    assert!(sound(&[one(0, 0, 100, 100), one(100, 0, 50, 50)]));
    assert!(sound(&[one(0, 0, 100, 100), one(100, 99, 50, 50)]));
    assert!(sound(&[one(0, 0, 100, 100), one(20, 100, 50, 50)]));
    assert!(sound(&[
        one(0, 50, 100, 100),
        one(100, 0, 100, 100),
        one(200, 99, 10, 10)
    ]));
    assert!(!sound(&[]));
    assert!(!sound(&[one(1, 0, 100, 100)]));
    assert!(!sound(&[one(0, -1, 100, 100), one(100, 0, 100, 100)]));
    assert!(!sound(&[one(0, 0, 100, 100), one(99, 0, 50, 50)]));
    assert!(!sound(&[one(0, 0, 100, 100), one(0, 0, 100, 100)]));
    assert!(!sound(&[one(0, 0, 100, 100), one(101, 0, 50, 50)]));
    assert!(!sound(&[one(0, 0, 100, 100), one(100, 100, 50, 50)]));
    assert!(!sound(&[one(0, 0, 100, 100), one(100, 0, 0, 50)]));
    assert!(!sound(&[one(0, 0, 100, 100), one(100, 0, EDGE + 1, 50)]));
    assert!(!sound(&[
        one(0, 0, 100, 100),
        one(100, 0, 100, 100),
        one(300, 0, 100, 100),
        one(400, 0, 100, 100)
    ]));
    assert!(!sound(&[
        one(0, 0, 100, 100),
        one(i32::MAX, 0, 100, 100),
        one(i32::MIN, 0, 100, 100)
    ]));
    let row: Vec<(Point, Size)> = (0..40).map(|n| one(n * 10, 0, 10, 10)).collect();
    assert!(sound(&row[..SCREENS]));
    assert!(sound(&row));
}

#[test]
fn what_cannot_be_an_arrangement_is_not_taken_into_memory() {
    let good = Arrangement {
        members: vec![
            member(key(1), port(HDMI, 1), 0, 0, 1920, 1080),
            member(key(2), port(HDMI, 2), 1920, 0, 1920, 1080),
        ],
    };
    let overlapping = Arrangement {
        members: vec![
            member(key(1), port(HDMI, 1), 0, 0, 1920, 1080),
            member(key(3), port(HDMI, 2), 1000, 0, 1920, 1080),
        ],
    };
    let apart = Arrangement {
        members: vec![
            member(key(1), port(HDMI, 1), 0, 0, 1920, 1080),
            member(key(4), port(HDMI, 2), 5000, 0, 1920, 1080),
        ],
    };
    let empty = Arrangement {
        members: Vec::new(),
    };
    let row = |count: u32| Arrangement {
        members: (0..count)
            .map(|n| {
                member(
                    key(100 + n),
                    port(HDMI, n + 1),
                    i32::try_from(n * 800).unwrap(),
                    0,
                    800,
                    600,
                )
            })
            .collect(),
    };
    let full = row(u32::try_from(SCREENS).unwrap());
    let too_many = row(u32::try_from(SCREENS).unwrap() + 1);
    let layouts = Layouts::new(vec![
        overlapping,
        good.clone(),
        apart,
        empty,
        too_many,
        full.clone(),
    ]);
    assert_eq!(layouts.known(), [good, full]);

    let single = |n: u32| Arrangement {
        members: vec![member(key(n), port(HDMI, 1), 0, 0, 800, 600)],
    };
    let count = u32::try_from(SETS).unwrap() + 3;
    let layouts = Layouts::new((0..count).map(single).collect());
    assert_eq!(layouts.known().len(), SETS);
    assert_eq!(layouts.known()[0], single(3));
    assert_eq!(layouts.known()[SETS - 1], single(count - 1));
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

#[test]
fn whatever_comes_and_goes_every_screen_has_one_spot_in_a_sound_arrangement() {
    let sizes = [(1920, 1080), (2560, 1440), (1280, 800), (3840, 2160)];
    let mut remembered = 0u32;
    let mut held = 0u32;
    let mut by_part = 0u32;
    let mut by_memory = 0u32;
    let mut restored = 0u32;
    let mut made_up = 0u32;
    let mut refused = 0u32;
    for seed in 1..=200u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut layouts = Layouts::default();
        let mut present: Vec<Screen> = Vec::new();
        let mut places = 0u64;
        let mut said: Vec<(PlaceId, Option<Key>)> = Vec::new();
        let mut stood: Vec<Spot> = Vec::new();
        let mut last: Vec<(PlaceId, Option<Key>)> = Vec::new();
        let mut holding = false;
        let mut away: Vec<Screen> = Vec::new();
        for step in 0..120 {
            let ends = holding && dice.roll(2) == 0;
            let coming = match dice.roll(7) {
                _ if ends => 0,
                0 | 1 => 1,
                5 | 6 => 3,
                _ => 0,
            };
            for _ in 0..coming {
                if present.len() == 6 {
                    break;
                }
                places += 1;
                let back = away.iter().position(|was| {
                    present
                        .iter()
                        .all(|screen| screen.monitor.port != was.monitor.port)
                });
                if let Some(back) = back
                    && dice.roll(2) == 0
                {
                    let mut screen = away.remove(back);
                    screen.place = PlaceId(places);
                    present.push(screen);
                    continue;
                }
                let serial = u32::try_from(dice.roll(8)).unwrap();
                let free: Vec<u32> = (1..=8)
                    .filter(|socket| {
                        present
                            .iter()
                            .all(|screen| screen.monitor.port.number != *socket)
                    })
                    .collect();
                let socket = free[usize::try_from(dice.roll(free.len() as u64)).unwrap()];
                let (width, height) = sizes[usize::try_from(dice.roll(4)).unwrap()];
                let kind = if dice.roll(6) == 0 { PANEL } else { HDMI };
                let name = if dice.roll(5) == 0 { None } else { key(serial) };
                present.push(screen(places, name, port(kind, socket), width, height));
            }
            match dice.roll(5) {
                _ if ends => {}
                2 if !present.is_empty() => {
                    let gone = usize::try_from(dice.roll(present.len() as u64)).unwrap();
                    away.push(present.remove(gone));
                }
                3 if !present.is_empty() => {
                    let changed = usize::try_from(dice.roll(present.len() as u64)).unwrap();
                    let (width, height) = sizes[usize::try_from(dice.roll(4)).unwrap()];
                    present[changed].size = Size { width, height };
                }
                4 => away.append(&mut present),
                _ => {}
            }
            if !ends
                && dice.roll(6) == 0
                && let Some(nameless) = present
                    .iter_mut()
                    .find(|screen| screen.monitor.key.is_none())
            {
                nameless.monitor.key = key(u32::try_from(places).unwrap() + 100);
            }
            let known = layouts.known().to_vec();
            let before = layouts.shown().to_vec();
            let around = !ends && dice.roll(4) == 0;
            let names: Vec<(PlaceId, Option<Key>)> = present
                .iter()
                .map(|screen| (screen.place, screen.monitor.key.clone()))
                .collect();
            let asked = !around || before.is_empty() || present.is_empty();
            let arranged = if around {
                layouts.arrange_around(&present)
            } else {
                layouts.arrange(&present)
            };
            let context = format!("seed {seed} step {step} around {around}: {present:?}");
            assert_eq!(layouts.known(), known, "{context}");
            assert_eq!(layouts.shown().len(), present.len(), "{context}");
            for screen in &present {
                let spot = layouts
                    .shown()
                    .iter()
                    .find(|spot| spot.place == screen.place)
                    .unwrap_or_else(|| panic!("{context}"));
                assert_eq!(spot.size, screen.size, "{context}");
            }
            if present.is_empty() {
                assert_eq!(arranged.basis, Basis::Nothing, "{context}");
            } else {
                assert!(sound(&spots(&layouts)), "{context}");
            }
            let all_stayed = before.iter().all(|was| {
                present
                    .iter()
                    .any(|screen| screen.place == was.place && screen.size == was.size)
            });
            if around && all_stayed {
                held += 1;
                for was in &before {
                    assert!(layouts.shown().contains(was), "{context}: {was:?} moved");
                }
            }
            if asked && names == said {
                let sizes_stayed = stood.iter().all(|was| {
                    present
                        .iter()
                        .any(|screen| screen.place == was.place && screen.size == was.size)
                });
                if sizes_stayed {
                    restored += 1;
                    assert_eq!(layouts.shown(), stood, "{context}");
                }
            } else if asked {
                let mut fresh = Layouts::new(known.clone());
                if fresh.arrange(&present).basis == Basis::Memory {
                    assert_eq!(arranged.basis, Basis::Memory, "{context}");
                    assert_eq!(layouts.shown(), fresh.shown(), "{context}");
                    if holding && names == last {
                        made_up += 1;
                    }
                }
            }
            if asked {
                said.clone_from(&names);
                stood = layouts.shown().to_vec();
            }
            last.clone_from(&names);
            away.drain(..away.len().saturating_sub(6));
            holding = !asked;
            match arranged.basis {
                Basis::Part => by_part += 1,
                Basis::Memory => by_memory += 1,
                _ => {}
            }
            let again = if around {
                layouts.clone().arrange_around(&present)
            } else {
                layouts.clone().arrange(&present)
            };
            assert!(!again.moved, "{context}: {again:?}");
            if dice.roll(3) == 0 {
                let shown = layouts.shown().to_vec();
                let waiting = names != said || layouts.shown() != stood;
                if layouts.remember() {
                    remembered += 1;
                    assert!(!waiting, "{context}");
                } else if waiting {
                    refused += 1;
                    assert_eq!(layouts.known(), known, "{context}");
                }
                assert_eq!(layouts.shown(), shown, "{context}");
                assert!(!layouts.remember(), "{context}");
                if !present.is_empty() && !waiting {
                    let mut fresh = Layouts::new(layouts.known().to_vec());
                    assert_eq!(fresh.arrange(&present).basis, Basis::Memory, "{context}");
                    assert_eq!(fresh.shown(), shown, "{context}");
                }
            }
            assert!(layouts.known().len() <= SETS, "{context}");
            for arrangement in layouts.known() {
                let remembered: Vec<(Point, Size)> = arrangement
                    .members
                    .iter()
                    .map(|member| (member.at, member.size))
                    .collect();
                assert!(sound(&remembered), "{context}");
                assert!(arrangement.members.len() <= SCREENS, "{context}");
            }
        }
    }
    assert!(remembered > 1_000, "{remembered}");
    assert!(by_part > 100, "{by_part}");
    assert!(by_memory > 100, "{by_memory}");
    assert!(held > 1_000, "{held}");
    assert!(restored > 1_000, "{restored}");
    assert!(made_up > 20, "{made_up}");
    assert!(refused > 100, "{refused}");
}

fn placed(mut screen: Screen, x: i32, y: i32) -> Screen {
    screen.wished = Some(Point { x, y });
    screen
}

fn all(layouts: &Layouts) -> Vec<(u64, i32, i32)> {
    layouts
        .shown()
        .iter()
        .map(|spot| (spot.place.0, spot.at.x, spot.at.y))
        .collect()
}

#[test]
fn positions_from_the_file_put_the_screens_there() {
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&[
        placed(wide(1, 1, 1), 2560, 360),
        placed(screen(2, key(2), port(HDMI, 2), 2560, 1440), 0, 0),
    ]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::File,
            moved: true
        }
    );
    assert_eq!(all(&layouts), [(1, 2560, 360), (2, 0, 0)]);
    assert_eq!(layouts.unsound(), None);
    assert!(sound(&spots(&layouts)));

    let mut layouts = Layouts::default();
    layouts.arrange(&[
        placed(wide(1, 1, 1), 0, 0),
        placed(wide(2, 2, 2), 0, 1080),
        placed(wide(3, 3, 3), 1920, 540),
    ]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 0, 1080), (3, 1920, 540)]);
}

#[test]
fn positions_count_from_the_top_left_corner_of_what_they_place() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[placed(wide(1, 1, 1), 5000, -300)]);
    assert_eq!(all(&layouts), [(1, 0, 0)]);
    assert_eq!(layouts.unsound(), None);

    layouts.arrange(&[
        placed(wide(1, 1, 1), -1920, 200),
        placed(wide(2, 2, 2), 0, 0),
    ]);
    assert_eq!(all(&layouts), [(1, 0, 200), (2, 1920, 0)]);

    layouts.arrange(&[
        placed(wide(1, 1, 1), 1_000_000, 1_000_000),
        placed(wide(2, 2, 2), 998_080, 999_000),
    ]);
    assert_eq!(all(&layouts), [(1, 1920, 1000), (2, 0, 0)]);
    assert_eq!(layouts.unsound(), None);
}

#[test]
fn a_screen_without_a_position_goes_to_the_right_of_those_that_have_one() {
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&[
        panel(1),
        wide(2, 2, 3),
        placed(wide(3, 3, 2), 0, 0),
        wide(4, 4, 1),
    ]);
    assert_eq!(arranged.basis, Basis::File);
    assert_eq!(
        all(&layouts),
        [(1, 5760, 0), (2, 3840, 0), (3, 0, 0), (4, 1920, 0)]
    );
    assert!(sound(&spots(&layouts)));

    let mut layouts = Layouts::default();
    layouts.arrange(&[
        placed(wide(1, 1, 1), 0, 0),
        placed(wide(2, 2, 2), 400, 1080),
        wide(3, 3, 3),
    ]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 400, 1080), (3, 2320, 1080)]);
    assert!(sound(&spots(&layouts)));
}

#[test]
fn the_file_wins_over_the_memory_and_over_where_the_screens_stand() {
    let b_left_of_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_left_of_a.clone()]);
    let a_left = [placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 1920, 0)];
    assert_eq!(layouts.arrange(&a_left).basis, Basis::File);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);

    let mut layouts = Layouts::new(vec![b_left_of_a]);
    assert_eq!(
        layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]).basis,
        Basis::Memory
    );
    assert_eq!(all(&layouts), [(1, 1920, 0), (2, 0, 0)]);
    let arranged = layouts.arrange(&a_left);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::File,
            moved: true
        }
    );
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
}

#[test]
fn a_position_that_changes_in_the_file_moves_the_same_screens() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 1920, 0)]);
    let arranged = layouts.arrange(&[placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 0, 1080)]);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::File,
            moved: true
        }
    );
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 0, 1080)]);
    let again = layouts.arrange(&[placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 0, 1080)]);
    assert_eq!(
        again,
        Arranged {
            basis: Basis::File,
            moved: false
        }
    );
}

#[test]
fn an_arrangement_from_the_file_is_not_remembered() {
    let mut layouts = Layouts::default();
    let b_left = [placed(wide(1, 1, 1), 1920, 0), wide(2, 2, 2)];
    layouts.arrange(&b_left);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
    assert!(!layouts.remember());
    assert_eq!(layouts.known(), []);

    let stacked = [placed(wide(1, 1, 1), 0, 1080), placed(wide(2, 2, 2), 0, 0)];
    layouts.arrange(&stacked);
    assert!(!layouts.remember());
    layouts.arrange_around(&stacked);
    assert!(!layouts.remember());
    assert_eq!(layouts.known(), []);

    let b_left_of_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_left_of_a.clone()]);
    layouts.arrange(&stacked);
    assert!(!layouts.remember());
    assert_eq!(layouts.known(), [b_left_of_a]);
}

#[test]
fn when_the_file_stops_placing_them_screens_go_by_the_memory_or_stay() {
    let stacked = [placed(wide(1, 1, 1), 0, 1080), placed(wide(2, 2, 2), 0, 0)];
    let plain = [wide(1, 1, 1), wide(2, 2, 2)];

    let mut layouts = Layouts::default();
    layouts.arrange(&stacked);
    let arranged = layouts.arrange(&plain);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert_eq!(all(&layouts), [(1, 0, 1080), (2, 0, 0)]);
    assert!(layouts.remember());
    let mut fresh = Layouts::new(layouts.known().to_vec());
    assert_eq!(fresh.arrange(&plain).basis, Basis::Memory);
    assert_eq!(all(&fresh), [(1, 0, 1080), (2, 0, 0)]);

    let b_left_of_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_left_of_a]);
    layouts.arrange(&stacked);
    let arranged = layouts.arrange(&plain);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Memory,
            moved: true
        }
    );
    assert_eq!(all(&layouts), [(1, 1920, 0), (2, 0, 0)]);
}

#[test]
fn positions_that_overlap_are_not_obeyed_and_the_arrangement_says_which() {
    let overlapping = [
        placed(wide(3, 3, 3), 0, 0),
        placed(wide(1, 1, 1), 1920, 0),
        placed(wide(2, 2, 2), 1000, 500),
    ];
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&overlapping);
    assert_eq!(arranged.basis, Basis::Order);
    assert_eq!(
        layouts.unsound(),
        Some(Unsound::Overlap(PlaceId(1), PlaceId(2)))
    );
    let mut unasked = Layouts::default();
    unasked.arrange(&[wide(3, 3, 3), wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!(layouts.shown(), unasked.shown());
    assert!(sound(&spots(&layouts)));

    let same = [placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 0, 0)];
    let mut layouts = Layouts::default();
    assert_eq!(layouts.arrange(&same).basis, Basis::Order);
    assert_eq!(
        layouts.unsound(),
        Some(Unsound::Overlap(PlaceId(1), PlaceId(2)))
    );

    let by_one = [
        placed(wide(1, 1, 1), 0, 0),
        placed(wide(2, 2, 2), 1919, 1079),
    ];
    let mut layouts = Layouts::default();
    layouts.arrange(&by_one);
    assert_eq!(
        layouts.unsound(),
        Some(Unsound::Overlap(PlaceId(1), PlaceId(2)))
    );
}

#[test]
fn positions_that_leave_a_screen_apart_are_not_obeyed_and_the_arrangement_says_which() {
    let gap = [
        placed(wide(1, 1, 1), 0, 0),
        placed(wide(2, 2, 2), 1920, 0),
        placed(wide(3, 3, 3), 3841, 0),
    ];
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange(&gap);
    assert_eq!(arranged.basis, Basis::Order);
    assert_eq!(layouts.unsound(), Some(Unsound::Apart(PlaceId(3))));
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0), (3, 3840, 0)]);

    let corner = [
        placed(wide(1, 1, 1), 0, 0),
        placed(wide(2, 2, 2), 1920, 1080),
    ];
    let mut layouts = Layouts::default();
    assert_eq!(layouts.arrange(&corner).basis, Basis::Order);
    assert_eq!(layouts.unsound(), Some(Unsound::Apart(PlaceId(2))));

    let first_alone = [
        placed(wide(1, 1, 1), 0, 0),
        placed(wide(2, 2, 2), 5000, 0),
        placed(wide(3, 3, 3), 6920, 0),
    ];
    let mut layouts = Layouts::default();
    layouts.arrange(&first_alone);
    assert_eq!(layouts.unsound(), Some(Unsound::Apart(PlaceId(2))));

    let far = [
        placed(wide(1, 1, 1), i32::MIN, i32::MIN),
        placed(wide(2, 2, 2), i32::MAX, i32::MAX),
        placed(wide(3, 3, 3), i32::MAX, 0),
    ];
    let mut layouts = Layouts::default();
    assert_eq!(layouts.arrange(&far).basis, Basis::Order);
    assert!(layouts.unsound().is_some());
    assert!(sound(&spots(&layouts)));
}

#[test]
fn positions_that_are_not_obeyed_leave_the_memory_and_the_desktop_in_charge() {
    let overlapping = [placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 100, 100)];
    let b_left_of_a = two(wide(0, 2, 2), wide(0, 1, 1));
    let mut layouts = Layouts::new(vec![b_left_of_a]);
    assert_eq!(layouts.arrange(&overlapping).basis, Basis::Memory);
    assert_eq!(all(&layouts), [(1, 1920, 0), (2, 0, 0)]);

    let mut layouts = Layouts::default();
    layouts.arrange(&[placed(wide(1, 1, 1), 0, 1080), placed(wide(2, 2, 2), 0, 0)]);
    assert_eq!(layouts.unsound(), None);
    let arranged = layouts.arrange(&overlapping);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::Desktop,
            moved: false
        }
    );
    assert!(layouts.unsound().is_some());
    assert!(layouts.remember());

    let sound_again = [placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 1920, 0)];
    assert_eq!(layouts.arrange(&sound_again).basis, Basis::File);
    assert_eq!(layouts.unsound(), None);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
    let unasked = layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    assert_eq!(unasked.basis, Basis::Memory);
    assert_eq!(all(&layouts), [(1, 0, 1080), (2, 0, 0)]);
    assert_eq!(layouts.unsound(), None);
}

#[test]
fn while_a_monitor_is_held_a_position_moves_nobody() {
    let mut layouts = Layouts::default();
    layouts.arrange(&[wide(1, 1, 1), wide(2, 2, 2)]);
    let wished = [
        placed(wide(1, 1, 1), 1920, 0),
        placed(wide(2, 2, 2), 0, 0),
        placed(wide(3, 3, 3), -1920, 0),
    ];
    let arranged = layouts.arrange_around(&wished);
    assert_eq!(arranged.basis, Basis::Desktop);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0), (3, 3840, 0)]);

    let overlapping = [placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 1, 1)];
    layouts.arrange_around(&overlapping);
    assert_eq!(layouts.unsound(), None);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);

    let arranged = layouts.arrange(&wished);
    assert_eq!(
        arranged,
        Arranged {
            basis: Basis::File,
            moved: true
        }
    );
    assert_eq!(all(&layouts), [(1, 3840, 0), (2, 1920, 0), (3, 0, 0)]);

    let arranged = layouts.arrange_around(&wished);
    assert!(!arranged.moved);
    assert_eq!(layouts.arrange(&wished).basis, Basis::File);
}

#[test]
fn on_an_empty_desktop_positions_count_also_while_a_monitor_is_held() {
    let stacked = [placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 0, 1080)];
    let mut layouts = Layouts::default();
    let arranged = layouts.arrange_around(&stacked);
    assert_eq!(arranged.basis, Basis::File);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 0, 1080)]);

    let mut layouts = Layouts::default();
    layouts.arrange_around(&[placed(wide(1, 1, 1), 0, 0), placed(wide(2, 2, 2), 1, 1)]);
    assert_eq!(
        layouts.unsound(),
        Some(Unsound::Overlap(PlaceId(1), PlaceId(2)))
    );
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
}

#[test]
fn the_reason_is_found_where_the_file_put_the_screens_not_where_they_would_land() {
    let far = [
        placed(wide(1, 1, 1), i32::MIN, 0),
        placed(wide(2, 2, 2), 0, 0),
        placed(wide(3, 3, 3), 1920, 0),
    ];
    let mut layouts = Layouts::default();
    assert_eq!(layouts.arrange(&far).basis, Basis::Order);
    assert_eq!(layouts.unsound(), Some(Unsound::Apart(PlaceId(2))));

    let tall = [
        placed(wide(1, 1, 1), 0, i32::MIN),
        placed(wide(2, 2, 2), 0, 0),
        placed(wide(3, 3, 3), 0, 1080),
    ];
    let mut layouts = Layouts::default();
    layouts.arrange(&tall);
    assert_eq!(layouts.unsound(), Some(Unsound::Apart(PlaceId(2))));

    let ends = [
        placed(wide(1, 1, 1), i32::MIN, 0),
        placed(wide(2, 2, 2), i32::MAX - 1920, 0),
    ];
    let mut layouts = Layouts::default();
    layouts.arrange(&ends);
    assert_eq!(layouts.unsound(), Some(Unsound::Apart(PlaceId(2))));
    assert!(sound(&spots(&layouts)));
}

#[test]
fn whatever_positions_the_file_gives_the_arrangement_is_sound_and_obeys_them_or_says_why_not() {
    let sizes = [(1920, 1080), (2560, 1440), (1280, 800)];
    let steps = [0, 640, 1080, 1280, 1920, 2560];
    let mut obeyed = 0u32;
    let mut overlapping = 0u32;
    let mut apart = 0u32;
    let mut joined = 0u32;
    for seed in 1..=4_000u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let count = 1 + dice.roll(4);
        let shift = i32::try_from(dice.roll(5)).unwrap() * 700 - 1400;
        let screens: Vec<Screen> = (1..=count)
            .map(|place| {
                let (width, height) = sizes[usize::try_from(dice.roll(3)).unwrap()];
                let socket = u32::try_from(place).unwrap();
                let mut one = screen(place, key(socket), port(HDMI, socket), width, height);
                if dice.roll(4) != 0 {
                    let x = steps[usize::try_from(dice.roll(6)).unwrap()];
                    let y = steps[usize::try_from(dice.roll(4)).unwrap()];
                    one.wished = Some(Point {
                        x: x + shift,
                        y: y - shift,
                    });
                }
                one
            })
            .collect();
        let mut layouts = Layouts::default();
        let arranged = layouts.arrange(&screens);
        let context = format!("seed {seed}: {screens:?} gave {:?}", layouts.shown());
        assert_eq!(layouts.shown().len(), screens.len(), "{context}");
        assert!(sound(&spots(&layouts)), "{context}");
        let asked: Vec<&Screen> = screens.iter().filter(|one| one.wished.is_some()).collect();
        let pairs = || {
            asked
                .iter()
                .enumerate()
                .flat_map(|(i, a)| asked.iter().skip(i + 1).map(move |b| (*a, *b)))
        };
        let on_top = |a: &Screen, b: &Screen| {
            let (p, q) = (a.wished.unwrap(), b.wished.unwrap());
            i64::from(p.x) < i64::from(q.x) + i64::from(b.size.width)
                && i64::from(q.x) < i64::from(p.x) + i64::from(a.size.width)
                && i64::from(p.y) < i64::from(q.y) + i64::from(b.size.height)
                && i64::from(q.y) < i64::from(p.y) + i64::from(a.size.height)
        };
        match (arranged.basis, layouts.unsound()) {
            (Basis::File, None) => {
                obeyed += 1;
                assert!(!asked.is_empty(), "{context}");
                assert!(pairs().all(|(a, b)| !on_top(a, b)), "{context}");
                let spot = |one: &Screen| {
                    let spot = layouts.shown().iter().find(|spot| spot.place == one.place);
                    spot.unwrap().at
                };
                for (a, b) in pairs() {
                    let (p, q) = (a.wished.unwrap(), b.wished.unwrap());
                    assert_eq!(spot(a).x - spot(b).x, p.x - q.x, "{context}");
                    assert_eq!(spot(a).y - spot(b).y, p.y - q.y, "{context}");
                }
                let right = asked
                    .iter()
                    .map(|one| spot(one).x + i32::try_from(one.size.width).unwrap())
                    .max()
                    .unwrap();
                for one in screens.iter().filter(|one| one.wished.is_none()) {
                    joined += 1;
                    assert!(spot(one).x >= right, "{context}");
                }
                assert!(!layouts.remember(), "{context}");
            }
            (Basis::Order, None) => assert!(asked.is_empty(), "{context}"),
            (Basis::Order, Some(Unsound::Overlap(a, b))) => {
                overlapping += 1;
                let one = |place: PlaceId| *asked.iter().find(|one| one.place == place).unwrap();
                assert!(a < b && on_top(one(a), one(b)), "{context}");
                let mut unasked = screens.clone();
                unasked.iter_mut().for_each(|one| one.wished = None);
                let mut fresh = Layouts::default();
                fresh.arrange(&unasked);
                assert_eq!(layouts.shown(), fresh.shown(), "{context}");
            }
            (Basis::Order, Some(Unsound::Apart(place))) => {
                apart += 1;
                assert!(pairs().all(|(a, b)| !on_top(a, b)), "{context}");
                let along = |from: i32, length: u32| {
                    let from = i64::from(from);
                    (from, from + i64::from(length))
                };
                let common = |a: (i64, i64), b: (i64, i64)| a.1.min(b.1) - a.0.max(b.0);
                let side_by_side = |a: &Screen, b: &Screen| {
                    let (p, q) = (a.wished.unwrap(), b.wished.unwrap());
                    let across = common(along(p.x, a.size.width), along(q.x, b.size.width));
                    let down = common(along(p.y, a.size.height), along(q.y, b.size.height));
                    (across == 0 && down > 0) || (down == 0 && across > 0)
                };
                let mut by_place = asked.clone();
                by_place.sort_by_key(|one| one.place);
                let mut reached = vec![by_place[0].place];
                while let Some(next) = by_place.iter().find(|one| {
                    !reached.contains(&one.place)
                        && by_place
                            .iter()
                            .any(|other| reached.contains(&other.place) && side_by_side(one, other))
                }) {
                    reached.push(next.place);
                }
                let lowest_apart = by_place.iter().find(|one| !reached.contains(&one.place));
                assert_eq!(lowest_apart.map(|one| one.place), Some(place), "{context}");
            }
            other => panic!("{context}: {other:?}"),
        }
    }
    assert!(obeyed > 500, "{obeyed}");
    assert!(overlapping > 500, "{overlapping}");
    assert!(apart > 200, "{apart}");
    assert!(joined > 200, "{joined}");
}

#[test]
fn a_held_desktop_comes_back_when_positions_tried_for_a_while_are_put_back() {
    let first = || wide(1, 1, 1);
    let second = || wide(2, 2, 2);
    let tried = |layouts: &mut Layouts| {
        layouts.hold();
        layouts.arrange(&[first(), placed(second(), 0, 0)]);
        assert_eq!(all(layouts), [(1, 1920, 0), (2, 0, 0)]);
    };

    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
    tried(&mut layouts);
    layouts.put_back();
    layouts.arrange(&[first(), second()]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
    assert!(layouts.remember());

    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    tried(&mut layouts);
    layouts.put_back();
    layouts.arrange(&[first(), second()]);
    layouts.arrange(&[first(), placed(second(), 0, 0)]);
    layouts.put_back();
    layouts.arrange(&[first(), second()]);
    assert_eq!(
        all(&layouts),
        [(1, 1920, 0), (2, 0, 0)],
        "a put back with nothing held gives nothing back"
    );

    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    tried(&mut layouts);
    layouts.let_go();
    layouts.put_back();
    layouts.arrange(&[first(), second()]);
    assert_eq!(all(&layouts), [(1, 1920, 0), (2, 0, 0)]);

    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    tried(&mut layouts);
    layouts.arrange(&[placed(second(), 0, 0)]);
    layouts.put_back();
    layouts.arrange(&[second()]);
    assert_eq!(all(&layouts), [(2, 0, 0)]);
    layouts.arrange(&[first(), second()]);
    assert_eq!(
        all(&layouts),
        [(1, 0, 0), (2, 1920, 0)],
        "owed back through a desktop of one"
    );

    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    tried(&mut layouts);
    layouts.put_back();
    layouts.arrange(&[first(), second(), wide(3, 3, 3)]);
    layouts.arrange(&[first(), second()]);
    assert_eq!(
        all(&layouts),
        [(1, 1920, 0), (2, 0, 0)],
        "a screen that was not there ends what was owed"
    );
}

#[test]
fn a_desktop_owed_back_waits_for_a_screen_the_trial_switched_off() {
    let first = || wide(1, 1, 1);
    let second = || wide(2, 2, 2);
    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    layouts.hold();
    layouts.arrange(&[second()]);
    assert_eq!(all(&layouts), [(2, 0, 0)]);
    layouts.put_back();
    layouts.arrange(&[second()]);
    layouts.arrange(&[first(), second()]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
}

#[test]
fn a_trial_that_starts_before_the_desktop_is_given_back_holds_what_is_owed() {
    let first = || wide(1, 1, 1);
    let second = || wide(2, 2, 2);
    let scaled = || screen(1, key(1), port(HDMI, 1), 1280, 720);
    let mut layouts = Layouts::default();
    layouts.arrange(&[first(), second()]);
    layouts.hold();
    layouts.arrange(&[first(), placed(second(), 0, 0)]);
    assert_eq!(all(&layouts), [(1, 1920, 0), (2, 0, 0)]);
    layouts.put_back();
    layouts.hold();
    layouts.arrange(&[scaled(), second()]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1280, 0)]);
    layouts.put_back();
    layouts.arrange(&[first(), second()]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);
}

#[test]
fn a_place_that_closes_leaves_what_is_held_and_owed_to_the_others() {
    let one = || wide(1, 1, 1);
    let two = || wide(2, 2, 2);
    let three = || wide(3, 3, 3);
    let open = |places: &[u64]| -> Vec<PlaceId> { places.iter().map(|p| PlaceId(*p)).collect() };

    let mut layouts = Layouts::default();
    layouts.arrange(&[one(), two(), three()]);
    layouts.hold();
    layouts.arrange(&[one(), two()]);
    layouts.closed(&open(&[1, 2]));
    layouts.put_back();
    layouts.hold();
    layouts.arrange(&[one(), placed(two(), 0, 0)]);
    assert_eq!(all(&layouts), [(1, 1920, 0), (2, 0, 0)]);
    layouts.put_back();
    layouts.arrange(&[one(), two()]);
    assert_eq!(all(&layouts), [(1, 0, 0), (2, 1920, 0)]);

    let mut layouts = Layouts::default();
    layouts.arrange(&[one(), two(), three()]);
    layouts.hold();
    layouts.arrange(&[one(), placed(three(), 0, 0)]);
    layouts.closed(&open(&[1, 3]));
    layouts.put_back();
    layouts.arrange(&[one(), three()]);
    assert_eq!(
        all(&layouts),
        [(1, 0, 0), (3, 1920, 0)],
        "the gap of the closed place closes"
    );

    let mut layouts = Layouts::default();
    layouts.arrange(&[one(), two()]);
    layouts.hold();
    layouts.arrange(&[two()]);
    layouts.closed(&open(&[1]));
    layouts.closed(&open(&[]));
    layouts.put_back();
    layouts.arrange(&[one(), two()]);
    assert_eq!(
        all(&layouts),
        [(1, 1920, 0), (2, 0, 0)],
        "nothing is left to give back"
    );
}
