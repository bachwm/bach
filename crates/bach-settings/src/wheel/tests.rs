use super::*;

fn frame(wheel: &mut Wheel, notched: i32, moved: f64) -> isize {
    wheel.moves(moved);
    wheel.notches(notched);
    wheel.rows()
}

#[test]
fn a_notch_is_one_row_also_when_it_comes_in_parts() {
    let mut wheel = Wheel::default();
    assert_eq!(frame(&mut wheel, 120, 15.0), 1);
    assert_eq!(frame(&mut wheel, -240, -30.0), -2);
    for by in [30, -30] {
        let rows = [0; 4].map(|_| frame(&mut wheel, by, f64::from(by) / 8.0));
        assert_eq!(rows, [0, 0, 0, by.signum() as isize]);
    }
}

#[test]
fn a_finger_scrolls_by_the_way_it_goes() {
    let mut wheel = Wheel::default();
    let rows = [20.0, 20.0, 50.0, -29.0, -1.0].map(|by| {
        wheel.moves(by);
        wheel.rows()
    });
    assert_eq!(rows, [0, 1, 2, 0, -1]);
    wheel.moves(29.0);
    assert_eq!(wheel.rows(), 0);
    wheel.stops();
    wheel.moves(29.0);
    assert_eq!(wheel.rows(), 0);
}
