use super::*;

fn stand(id: u64, x: i64, y: i64, width: i64, height: i64) -> Stand {
    Stand {
        id,
        x,
        y,
        width,
        height,
    }
}

fn row() -> Vec<Stand> {
    vec![
        stand(1, 0, 0, 1920, 1080),
        stand(2, 1920, 0, 1920, 1080),
        stand(3, 3840, 0, 1280, 800),
    ]
}

fn spots(desk: &[Stand]) -> Vec<(u64, i64, i64)> {
    desk.iter().map(|one| (one.id, one.x, one.y)).collect()
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i64::try_from(self.0 >> 1).unwrap() % most
    }
}

#[test]
fn a_screen_dropped_over_the_others_lands_on_top_of_them() {
    let after = dropped(&row(), 3, (500, -700), 40);
    assert_eq!(spots(&after), [(1, 0, 800), (2, 1920, 800), (3, 500, 0)]);
}

#[test]
fn a_screen_dropped_near_an_edge_or_the_middle_lines_up_with_it() {
    let two = &row()[..2];
    let top = dropped(two, 2, (1900, 30), 40);
    assert_eq!(spots(&top), [(1, 0, 0), (2, 1920, 0)]);
    let mixed = [stand(1, 0, 0, 1920, 1080), stand(3, 1920, 0, 1280, 800)];
    let bottom = dropped(&mixed, 3, (-1300, 290), 40);
    assert_eq!(spots(&bottom), [(1, 1280, 0), (3, 0, 280)]);
    let middle = dropped(&mixed, 3, (300, 1100), 40);
    assert_eq!(spots(&middle), [(1, 0, 0), (3, 320, 1080)]);
    let free = dropped(&mixed, 3, (500, 1100), 40);
    assert_eq!(spots(&free), [(1, 0, 0), (3, 500, 1080)]);
}

#[test]
fn a_screen_taken_out_of_the_middle_lets_the_others_close_the_gap() {
    let after = dropped(&row(), 2, (5200, 0), 40);
    assert_eq!(spots(&after), [(1, 0, 0), (2, 3200, 0), (3, 1920, 0)]);
    assert_eq!(spots(&without(&row(), 2)), [(1, 0, 0), (3, 1920, 0)]);
    assert_eq!(spots(&without(&row(), 1)), [(2, 1920, 0), (3, 3840, 0)]);
}

#[test]
fn a_screen_put_back_where_it_was_changes_nothing() {
    for one in row() {
        assert_eq!(dropped(&row(), one.id, (one.x, one.y), 40), row());
    }
}

#[test]
fn a_screen_that_shares_little_of_a_side_stays_where_it_is_put_back() {
    let far = stand(2, 1920, 900, 1920, 1080);
    let desk = [stand(1, 0, 0, 1920, 1080), far];
    assert_eq!(dropped(&desk, 2, (far.x, far.y), 40), desk);
    let past = dropped(&desk, 2, (1920, 1200), 40);
    assert_eq!(spots(&past), [(1, 0, 0), (2, 1920, 810)]);
}

#[test]
fn a_screen_that_grows_or_shrinks_pushes_and_pulls_its_neighbours() {
    let smaller = resized(&row(), 1, (1280, 720));
    assert_eq!(spots(&smaller), [(1, 0, 0), (2, 1280, 0), (3, 3200, 0)]);
    let larger = resized(&row(), 2, (3840, 2160));
    assert_eq!(spots(&larger), [(1, 0, 0), (2, 1920, 0), (3, 5760, 0)]);
    let tower = [stand(1, 0, 0, 1920, 1080), stand(2, 300, 1080, 1280, 800)];
    let taller = resized(&tower, 1, (1080, 1920));
    assert_eq!(spots(&taller), [(1, 0, 0), (2, 300, 1920)]);
}

#[test]
fn screens_in_a_row_swap_places_with_their_neighbour() {
    let left = moved(&row(), 2, Way::Left).unwrap();
    assert_eq!(spots(&left), [(1, 1920, 0), (2, 0, 0), (3, 3840, 0)]);
    let right = moved(&row(), 2, Way::Right).unwrap();
    assert_eq!(spots(&right), [(1, 0, 0), (2, 3200, 0), (3, 1920, 0)]);
    assert_eq!(moved(&row(), 1, Way::Left), None);
    assert_eq!(moved(&row(), 3, Way::Right), None);
    assert_eq!(moved(&row(), 9, Way::Right), None);
}

#[test]
fn a_row_that_goes_down_like_stairs_stays_a_row_when_two_swap() {
    let stairs = [
        stand(1, 0, 0, 1920, 1080),
        stand(2, 1920, 900, 1920, 1080),
        stand(3, 3840, 1800, 1920, 1080),
    ];
    let after = moved(&stairs, 3, Way::Left).unwrap();
    assert_eq!(spots(&after), [(1, 0, 0), (2, 3840, 900), (3, 1920, 810)]);
    assert!(is_sound(&after));
    let back = moved(&after, 3, Way::Right).unwrap();
    let mut order = spots(&back);
    order.sort_by_key(|(_, x, _)| *x);
    assert_eq!(
        order.iter().map(|(id, ..)| *id).collect::<Vec<_>>(),
        [1, 2, 3]
    );
}

#[test]
fn screens_above_one_another_swap_and_can_stand_side_by_side() {
    let tower = [stand(1, 0, 0, 1920, 1080), stand(2, 300, 1080, 1280, 800)];
    let turned = [(1, 0, 800), (2, 300, 0)];
    for (id, way) in [(1, Way::Down), (2, Way::Up)] {
        assert_eq!(spots(&moved(&tower, id, way).unwrap()), turned);
    }
    for (id, way) in [(1, Way::Up), (2, Way::Down)] {
        assert_eq!(moved(&tower, id, way), None);
    }
    for (way, wanted) in [
        (Way::Left, [(1, 1280, 0), (2, 0, 280)]),
        (Way::Right, [(1, 0, 0), (2, 1920, 280)]),
    ] {
        assert_eq!(spots(&moved(&tower, 2, way).unwrap()), wanted);
    }
}

#[test]
fn a_screen_at_the_end_stays_where_it_is_also_when_the_next_one_stands_lower() {
    let pair = [stand(1, 0, 0, 1920, 1080), stand(2, 1920, 200, 1920, 1080)];
    assert_eq!(moved(&pair, 1, Way::Left), None);
    assert_eq!(moved(&pair, 2, Way::Right), None);
    assert_eq!(moved(&turned(&pair), 1, Way::Up), None);
    assert_eq!(moved(&turned(&pair), 2, Way::Down), None);
    let corner = [
        stand(1, 0, 0, 1000, 1000),
        stand(2, 1000, 300, 1000, 1000),
        stand(3, 1200, 1300, 1000, 1000),
    ];
    assert_eq!(moved(&corner, 1, Way::Left), None);
    assert_eq!(moved(&corner, 3, Way::Down), None);
}

#[test]
fn a_screen_out_of_a_row_goes_above_or_below_it() {
    let up = moved(&row(), 3, Way::Up).unwrap();
    assert_eq!(spots(&up), [(1, 0, 800), (2, 1920, 800), (3, 640, 0)]);
    let down = moved(&row(), 2, Way::Down).unwrap();
    assert!(is_sound(&down));
    assert_eq!(moved(&row()[..1], 1, Way::Down), None);
}

#[test]
fn a_corner_or_a_gap_or_an_overlap_is_not_sound() {
    let with = |x, y| [stand(1, 0, 0, 100, 100), stand(2, x, y, 100, 100)];
    assert!(is_sound(&with(100, 99)) && is_sound(&with(-99, 100)));
    for (x, y) in [(100, 100), (101, 0), (99, 0), (0, 0)] {
        assert!(!is_sound(&with(x, y)), "{x} {y}");
    }
    assert!(is_sound(&[]));
}

#[test]
fn whatever_is_done_the_desk_stays_sound_and_whole() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let sizes = [
        (1920, 1080),
        (1080, 1920),
        (2194, 1234),
        (1280, 800),
        (640, 480),
    ];
    for _ in 0..400 {
        let mut desk: Vec<Stand> = Vec::new();
        for id in 0..=u64::try_from(dice.below(6)).unwrap() {
            let (width, height) = sizes[usize::try_from(dice.below(5)).unwrap()];
            desk.push(stand(id, 0, 0, width, height));
            let to = (dice.below(9000) - 4000, dice.below(9000) - 4000);
            desk = dropped(&desk, id, to, dice.below(80));
            assert!(is_sound(&desk), "{desk:?}");
        }
        for _ in 0..10 {
            let id = desk[usize::try_from(dice.below(6)).unwrap() % desk.len()].id;
            let before = desk.clone();
            let size = sizes[usize::try_from(dice.below(5)).unwrap()];
            desk = match dice.below(4) {
                0 => dropped(&desk, id, (dice.below(9000) - 4000, dice.below(5000)), 60),
                1 => resized(&desk, id, size),
                2 => {
                    let ways = [Way::Left, Way::Right, Way::Up, Way::Down];
                    let way = ways[usize::try_from(dice.below(4)).unwrap()];
                    moved(&desk, id, way).unwrap_or(desk)
                }
                _ if desk.len() > 1 => {
                    let rest = without(&desk, id);
                    assert!(
                        is_sound(&rest) && rest.len() + 1 == desk.len(),
                        "{before:?}"
                    );
                    desk
                }
                _ => desk,
            };
            assert!(is_sound(&desk), "{before:?} {desk:?}");
            assert!(desk.iter().all(|one| one.x >= 0 && one.y >= 0));
            let ids = |desk: &[Stand]| desk.iter().map(|one| one.id).collect::<Vec<_>>();
            assert_eq!(ids(&before), ids(&desk));
        }
    }
}

#[test]
fn a_screen_that_comes_back_takes_its_old_spot_or_stands_beside_it() {
    let back = |desk: &[Stand], one: Stand| spots(&with(desk, one));
    let one = |id: u64, x: i64, y: i64| Stand {
        id,
        x,
        y,
        width: 1920,
        height: 1080,
    };
    let apart = [one(2, 1920, 0), one(3, 3840, 0)];
    assert_eq!(
        back(&apart, one(1, 0, 0)),
        [(2, 1920, 0), (3, 3840, 0), (1, 0, 0)]
    );
    let closed = [one(1, 0, 0), one(3, 1920, 0)];
    assert_eq!(
        back(&closed, one(2, 1920, 0)),
        [(1, 0, 0), (3, 3840, 0), (2, 1920, 0)]
    );
    let stacked = [one(1, 0, 0), one(3, 0, 1080)];
    assert_eq!(
        back(&stacked, one(2, 0, 1080)),
        [(1, 0, 0), (3, 0, 2160), (2, 0, 1080)]
    );
    assert_eq!(at_the_end(&closed), Some((3840, 0)));
    assert_eq!(at_the_end(&[]), None);
}

#[test]
fn a_row_or_a_column_keeps_its_order_when_a_screen_goes_and_comes_back() {
    let order = |desk: &[Stand], along: fn(&Stand) -> i64| {
        let mut desk = desk.to_vec();
        desk.sort_by_key(along);
        desk.iter().map(|one| one.id).collect::<Vec<u64>>()
    };
    for first in [-900, 0, 100, 900] {
        for last in [-900, 0, 100, 900] {
            let row: Vec<Stand> = [first, 0, last]
                .into_iter()
                .zip([1, 2, 3])
                .map(|(y, id)| Stand {
                    id,
                    x: 1920 * (i64::try_from(id).unwrap() - 1),
                    y,
                    width: 1920,
                    height: 1080,
                })
                .collect();
            for one in row.clone() {
                let after = with(&without(&row, one.id), one);
                assert!(is_sound(&after));
                assert_eq!(order(&after, |one| one.x), [1, 2, 3], "{row:?} {one:?}");
                let after = with(&without(&turned(&row), one.id), one.turned());
                assert!(is_sound(&after));
                assert_eq!(order(&after, |one| one.y), [1, 2, 3], "{row:?} {one:?}");
            }
        }
    }
}
