use super::*;

#[test]
fn a_sheet_that_was_up_to_date_misses_only_what_changed() {
    let dots = |x, y, width, height| Dots {
        x,
        y,
        width,
        height,
    };
    let first = fallen(None, dots(10, 10, 20, 20));
    assert_eq!(first, Some(dots(10, 10, 20, 20)));
    let second = fallen(first, dots(40, 10, 10, 30));
    assert_eq!(second, Some(dots(10, 10, 40, 30)));
}
