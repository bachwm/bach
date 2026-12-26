use super::*;

fn at(ms: u64) -> Time {
    Time(ms)
}

#[test]
fn rounds_are_counted_in_one_line_once_a_second_has_passed() {
    let mut tally = Tally::default();
    tally.finished(Kind::Manage, 1, 3, at(0));
    tally.finished(Kind::Render, 2, 12, at(400));
    tally.finished(Kind::Manage, 3, 5, at(999));
    assert!(tally.lines().is_empty());
    tally.finished(Kind::Render, 4, 1, at(1_000));
    assert_eq!(
        tally.lines(),
        ["window manager rounds: 2 manage, 2 render, the longest render 2 at 12 ms"]
    );
    tally.finished(Kind::Manage, 5, 7, at(1_500));
    assert!(tally.lines().is_empty());
    tally.finished(Kind::Render, 6, 2, at(2_499));
    assert!(tally.lines().is_empty());
    tally.finished(Kind::Manage, 7, 2, at(2_500));
    assert_eq!(
        tally.lines(),
        ["window manager rounds: 2 manage, 1 render, the longest manage 5 at 7 ms"]
    );
}

#[test]
fn a_busy_window_manager_gets_no_more_than_a_line_a_second() {
    let mut tally = Tally::default();
    for number in 0..10_000 {
        tally.finished(Kind::Manage, number, 1, at(number));
    }
    assert_eq!(tally.lines().len(), COUNTED_LINES);
    let mut drained = 0;
    for number in 10_000..20_000 {
        tally.finished(Kind::Manage, number, 1, at(number));
        drained += tally.lines().len();
    }
    assert_eq!(drained, 10);
}

#[test]
fn a_drop_counts_what_is_left_and_writes_the_last_rounds_and_the_open_one() {
    let mut tally = Tally::default();
    for number in 1..=40 {
        tally.finished(Kind::Manage, number, number, at(0));
    }
    tally.dropped(Some(Open::Round(Kind::Render, 41)));
    let lines = tally.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        "window manager rounds: 40 manage, 0 render, the longest manage 40 at 40 ms"
    );
    assert!(
        lines[1].starts_with("the window manager's last rounds: manage 9 9 ms, manage 10 10 ms,"),
        "{}",
        lines[1]
    );
    assert!(
        lines[1].ends_with("manage 40 40 ms; render 41 open"),
        "{}",
        lines[1]
    );
    assert_eq!(lines[1].matches(" ms").count(), KEPT_ROUNDS);

    tally.dropped(None);
    assert!(tally.lines().is_empty());

    tally.dropped(Some(Open::Redraw(7)));
    assert_eq!(
        tally.lines(),
        ["the window manager's last rounds: none finished; apps redrawing after manage 7"]
    );
}

#[test]
fn the_count_starts_again_after_a_drop() {
    let mut tally = Tally::default();
    tally.finished(Kind::Manage, 1, 900, at(0));
    tally.dropped(None);
    tally.lines();
    tally.finished(Kind::Manage, 1, 2, at(5_000));
    tally.finished(Kind::Render, 2, 3, at(6_000));
    assert_eq!(
        tally.lines(),
        ["window manager rounds: 1 manage, 1 render, the longest render 2 at 3 ms"]
    );
}
