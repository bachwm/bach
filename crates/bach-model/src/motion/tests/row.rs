use super::*;

const W5: WindowId = WindowId(5);
const LONG: Pace = Pace::Spring { ms: 400, bounce: 0 };

fn row(pace: Option<Pace>) -> Desk {
    let mut desk = desk(LINE);
    desk.adds(W5, 500);
    desk.laid.paces = pace
        .map(|pace| (Animation::Move, pace))
        .into_iter()
        .collect();
    desk.laid.only_on = BTreeMap::from([(W1, PlaceId(1))]);
    desk.lays();
    desk.at(500);
    desk
}

impl Desk {
    fn goes(&mut self, x: i32, row: Option<Row>) {
        self.laid.rows = row.map(|row| (PlaceId(1), row)).into_iter().collect();
        self.laid.at.insert(W1, Point { x, y: 20 });
        self.lays();
    }

    fn x(&self) -> f64 {
        self.x_of(W1)
    }

    fn x_of(&self, id: WindowId) -> f64 {
        let drawn = self.windows.drawn();
        let one = drawn.iter().find(|one| one.part == Part::Window(id));
        let one = one.unwrap();
        let carried = self.motions.carried(id, one.at, one.size);
        carried.map_or(f64::from(one.at.x), |carried| carried.to.x)
    }
}

fn let_go(speed: i32) -> Option<Row> {
    Some(Row::LetGo { speed, pace: LONG })
}

#[test]
fn a_row_under_the_hand_stands_at_once_where_it_was_put() {
    for pace in [None, Some(LINE)] {
        let mut desk = row(pace);
        for (ms, x) in [(1000, -20), (1010, -300), (1020, 40)] {
            desk.goes(x, Some(Row::Held));
            desk.at(ms);
            assert_eq!(desk.x(), f64::from(x));
            assert!(!desk.motions.moving());
        }
    }
}

#[test]
fn a_row_grabbed_on_its_way_goes_with_the_hand_and_ends_its_way() {
    let mut desk = row(Some(LINE));
    desk.goes(210, None);
    desk.at(1000);
    desk.at(1050);
    assert_eq!(desk.x().round(), 110.0);
    desk.goes(180, Some(Row::Held));
    desk.at(1050);
    assert_eq!(desk.x().round(), 80.0);
    desk.at(1075);
    assert_eq!(desk.x().round(), 130.0);
    desk.goes(170, Some(Row::Held));
    desk.at(1100);
    assert_eq!(desk.x().round(), 170.0);
}

#[test]
fn a_row_let_go_runs_on_with_the_speed_of_the_hand_and_never_too_far() {
    let after = |speed| {
        let mut desk = row(None);
        desk.goes(0, Some(Row::Held));
        desk.at(1000);
        desk.goes(-300, let_go(speed));
        desk.at(1000);
        assert_eq!(desk.x(), 0.0);
        desk.at(1020);
        let soon = desk.x();
        let far = (1021..3000).map(|ms| {
            desk.at(ms);
            desk.x()
        });
        let far = far.fold(0.0, f64::min);
        assert_eq!((far, desk.motions.moving()), (-300.0, false));
        soon
    };
    let (against, still, thrown) = (after(-900), after(0), after(900));
    assert_eq!(against, still);
    assert!(thrown < still - 10.0, "{thrown} {still}");
    after(1_000_000);
}

#[test]
fn a_row_let_go_runs_to_its_end_whatever_the_next_round_says() {
    let mut desk = row(None);
    desk.goes(0, Some(Row::Held));
    desk.at(1000);
    desk.goes(300, let_go(0));
    desk.at(1000);
    desk.at(1050);
    let seen = desk.x();
    assert!((1.0..299.0).contains(&seen));
    desk.laid.rows.clear();
    desk.lays();
    desk.at(1050);
    assert_eq!(desk.x(), seen);
    desk.at(3000);
    assert_eq!(desk.x(), 300.0);
}

#[test]
fn only_the_windows_kept_on_the_screen_follow_the_hand() {
    let mut desk = row(Some(LINE));
    desk.laid.at.insert(W5, Point { x: 600, y: 0 });
    desk.goes(110, Some(Row::Held));
    desk.at(1000);
    desk.at(1050);
    assert_eq!((desk.x(), desk.x_of(W5).round()), (110.0, 550.0));
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.laid.only_on.insert(W5, PlaceId(2));
    desk.lays();
    desk.at(1200);
    desk.at(1300);
    desk.laid.at.insert(W5, Point { x: 1100, y: 0 });
    desk.goes(210, Some(Row::Held));
    desk.at(2000);
    assert_eq!((desk.x(), desk.x_of(W5).round()), (210.0, 600.0));
}

#[test]
fn a_row_let_go_while_windows_jump_stands_at_once() {
    let mut desk = row(Some(LINE));
    desk.goes(300, let_go(500));
    desk.now = 1000;
    desk.follows(false, true);
    assert_eq!((desk.x(), desk.motions.moving()), (300.0, false));
}
