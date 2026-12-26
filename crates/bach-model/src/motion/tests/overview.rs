use super::slide::{W4, passing, screen};
use super::*;
use crate::panels::Layer;
use crate::workspaces::{Card, Workspace, WorkspaceId};

const PLACE: PlaceId = PlaceId(1);

fn card(x: i32, y: i32, width: u32) -> Option<Card> {
    Some(Card {
        at: Point { x, y },
        width,
    })
}

fn runs(open: bool, speed: i32) -> Overview {
    Overview::Runs {
        open,
        speed,
        pace: LINE,
    }
}

impl Desk {
    fn puts_cards(&mut self, down: i32) {
        for id in 1..=4 {
            let at = 300 * i32::try_from(id).unwrap() + down;
            let lay = self.workspaces.lay(WorkspaceId(id), card(300, at, 200));
            lay.unwrap();
        }
        self.workspaces.apply();
    }

    fn overview(&mut self, wish: Overview) {
        self.laid.overviews.insert(PLACE, wish);
        self.lays();
    }

    fn card(&self, id: u64) -> Option<Frame> {
        let cards = self.motions.cards(PLACE);
        let mut cards = cards.into_iter();
        let (_, card) = cards.find(|(one, _)| *one == WorkspaceId(id))?;
        Some(card.to)
    }

    fn drawn_in(&self, id: WindowId) -> Option<(Frame, Option<Frame>)> {
        let slid = self.motions.slid(id)?;
        let zoomed = slid.zoomed?;
        assert_eq!(slid.on, PLACE);
        Some((zoomed.to, slid.sheet))
    }
}

fn overview() -> Desk {
    let mut desk = passing(Passing::Slide);
    desk.puts_cards(0);
    desk
}

fn close(one: Option<Frame>, other: Frame) {
    let one = one.unwrap();
    assert!(near(one, other), "{one:?} {other:?}");
}

#[test]
fn an_overview_opens_from_the_whole_screen_to_its_cards_and_back() {
    let mut desk = overview();
    assert_eq!(desk.motions.cards(PLACE), []);
    desk.overview(runs(true, 0));
    desk.at(1000);
    assert!(desk.motions.moving() && desk.motions.is_zoomed(PLACE));
    close(desk.card(1), frame(0.0, 0.0, 800.0, 1000.0));
    close(desk.card(2), frame(0.0, 1200.0, 800.0, 1000.0));
    assert_eq!(desk.seen_windows(), [1, 2, 3, 4]);
    desk.at(1050);
    let half = desk.card(1).unwrap();
    assert!((half.width - 400.0).abs() < 0.5, "{half:?}");
    assert!((half.height - 500.0).abs() < 0.5, "{half:?}");
    let two = desk.card(2).unwrap();
    assert!((two.y - half.y - 600.0).abs() < 0.5, "{two:?}");
    desk.overview(Overview::Open);
    desk.at(1100);
    assert!(!desk.motions.moving());
    close(desk.card(1), frame(300.0, 300.0, 200.0, 250.0));
    close(desk.card(4), frame(300.0, 1200.0, 200.0, 250.0));
    let (to, sheet) = desk.drawn_in(W2).unwrap();
    assert_eq!(Some(to), desk.card(2));
    assert_eq!(sheet, Some(to));
    desk.overview(runs(false, 0));
    desk.at(2000);
    desk.at(2050);
    assert!((desk.card(1).unwrap().width - 400.0).abs() < 0.5);
    desk.laid.overviews.clear();
    desk.lays();
    desk.at(2075);
    assert!(desk.motions.is_zoomed(PLACE));
    desk.at(2100);
    assert!(!desk.motions.is_zoomed(PLACE) && !desk.motions.moving());
    assert_eq!(desk.seen_windows(), [1]);
    assert!(desk.motions.slid(W1).is_none());
}

#[test]
fn an_overview_closes_into_the_workspace_that_is_active_by_then() {
    let mut desk = overview();
    desk.overview(Overview::Open);
    desk.at(1000);
    close(desk.card(1), frame(300.0, 300.0, 200.0, 250.0));
    desk.laid.overviews.insert(PLACE, runs(false, 0));
    desk.goes_to(3);
    desk.at(2000);
    close(desk.card(3), frame(300.0, 900.0, 200.0, 250.0));
    desk.at(2099);
    let last = desk.card(3).unwrap();
    assert!(last.width > 780.0 && last.x < 10.0, "{last:?}");
    desk.at(2100);
    assert!(!desk.motions.is_zoomed(PLACE));
    assert_eq!(desk.seen_windows(), [3]);
    assert!(!desk.motions.moving());
}

#[test]
fn a_switch_while_the_overview_still_opens_does_not_jump() {
    let mut desk = overview();
    desk.overview(runs(true, 0));
    desk.at(1000);
    desk.at(1050);
    let before = [1, 2].map(|id| desk.card(id).unwrap());
    desk.goes_to(2);
    desk.at(1050);
    let after = [1, 2].map(|id| desk.card(id).unwrap());
    for (one, other) in before.into_iter().zip(after) {
        assert!(near(one, other), "{one:?} {other:?}");
    }
    desk.overview(Overview::Open);
    desk.at(1200);
    close(desk.card(2), frame(300.0, 600.0, 200.0, 250.0));
}

#[test]
fn a_switch_in_a_later_round_or_under_the_hand_does_not_jump_either() {
    for (wish, pace) in [
        (runs(true, 0), None),
        (Overview::Held { by: 500 }, None),
        (Overview::Held { by: 500 }, Some(LINE)),
    ] {
        let mut desk = overview();
        desk.laid.paces = pace
            .map(|pace| (Animation::Workspace, pace))
            .into_iter()
            .collect();
        desk.overview(wish);
        desk.at(1000);
        let wish = wish.lasts().unwrap();
        desk.overview(wish);
        desk.at(1050);
        let before = [1, 2].map(|id| desk.card(id).unwrap());
        assert!((before[0].width - 400.0).abs() < 0.5);
        desk.goes_to(2);
        desk.at(1050);
        let after = [1, 2].map(|id| desk.card(id).unwrap());
        for (one, other) in before.into_iter().zip(after) {
            assert!(near(one, other), "{wish:?} {one:?} {other:?}");
        }
        assert!(desk.motions.moving());
        desk.overview(Overview::Open);
        desk.at(2000);
        close(desk.card(2), frame(300.0, 600.0, 200.0, 250.0));
    }
}

#[test]
fn a_hand_holds_the_overview_and_lets_it_run() {
    let mut desk = overview();
    desk.overview(Overview::Held { by: 500 });
    desk.at(1000);
    close(desk.card(1), frame(200.0, 200.0, 400.0, 500.0));
    assert!(!desk.motions.moving());
    desk.at(5000);
    desk.overview(Overview::Held { by: 2000 });
    desk.at(5000);
    close(desk.card(1), frame(300.0, 300.0, 200.0, 250.0));
    desk.overview(Overview::Held { by: 500 });
    desk.at(5010);
    desk.overview(runs(false, 0));
    desk.at(5010);
    let there = desk.card(1).unwrap();
    assert!((there.width - 400.0).abs() < 0.5);
    desk.at(5060);
    let later = desk.card(1).unwrap();
    assert!(later.width > there.width);
    desk.overview(Overview::Held { by: 0 });
    desk.at(5060);
    close(desk.card(1), later);
    desk.overview(runs(true, 0));
    desk.at(5060);
    desk.overview(Overview::Open);
    desk.at(5200);
    close(desk.card(1), frame(300.0, 300.0, 200.0, 250.0));
}

#[test]
fn a_thrown_overview_never_runs_past_its_end() {
    for speed in [-90_000, 0, 3000, 90_000] {
        let mut desk = overview();
        desk.overview(Overview::Held { by: 300 });
        desk.at(1000);
        desk.overview(Overview::Runs {
            open: true,
            speed,
            pace: SPRING,
        });
        desk.at(1000);
        let mut last = desk.card(1).unwrap().width;
        for ms in 1001..2000 {
            desk.at(ms);
            let now = desk.card(1).unwrap().width;
            assert!(now <= last + 1e-6 && now >= 200.0 - 1e-6, "{speed} {ms}");
            last = now;
        }
        assert!((last - 200.0).abs() < 1e-6);
    }
}

#[test]
fn cards_follow_the_hand_at_once_and_run_when_told() {
    let mut desk = overview();
    desk.overview(Overview::Open);
    desk.at(1000);
    desk.puts_cards(-40);
    desk.at(1000);
    close(desk.card(2), frame(300.0, 560.0, 200.0, 250.0));
    assert!(!desk.motions.moving());
    desk.puts_cards(-240);
    let thrown = Thrown {
        speed: 0,
        pace: LINE,
    };
    desk.laid.cards_run.insert(PLACE, thrown);
    desk.lays();
    desk.at(1000);
    desk.at(1050);
    close(desk.card(2), frame(300.0, 460.0, 200.0, 250.0));
    desk.laid.cards_run.clear();
    desk.puts_cards(-250);
    desk.lays();
    desk.at(1050);
    close(desk.card(2), frame(300.0, 450.0, 200.0, 250.0));
    desk.at(1100);
    close(desk.card(2), frame(300.0, 350.0, 200.0, 250.0));
    assert!(!desk.motions.moving());
}

#[test]
fn nothing_is_shown_without_a_card_for_the_active_workspace() {
    let mut desk = overview();
    desk.workspaces.lay(WorkspaceId(1), None).unwrap();
    desk.workspaces.apply();
    desk.overview(Overview::Open);
    desk.at(1000);
    assert!(!desk.motions.is_zoomed(PLACE));
    assert_eq!(desk.seen_windows(), [1]);
    desk.goes_to(2);
    desk.at(1000);
    assert!(desk.motions.is_zoomed(PLACE));
    assert_eq!(desk.seen_windows(), [2, 3, 4]);
    desk.stands_on(WorkspaceId(3), 2, 3);
    desk.workspaces.apply();
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [2, 4]);
    assert!(desk.motions.slid(W3).is_none() && desk.motions.slid(W4).is_some());
}

#[test]
fn a_window_kept_on_the_screen_is_cut_at_the_screen_and_one_on_no_workspace_goes_along() {
    let mut desk = overview();
    desk.laid.only_on.insert(W1, PLACE);
    desk.workspaces.put(W2, None);
    desk.workspaces.apply();
    desk.laid.hidden.remove(&W2);
    desk.overview(Overview::Open);
    desk.at(1000);
    let (to, sheet) = desk.drawn_in(W1).unwrap();
    assert_eq!(Some(to), desk.card(1));
    assert_eq!(sheet, Some(frame(0.0, 0.0, 800.0, 1000.0)));
    assert_eq!(desk.drawn_in(W2).map(|(to, _)| to), desk.card(1));
}

#[test]
fn a_window_hidden_on_the_active_workspace_is_seen_on_its_card_and_not_beside() {
    let mut desk = overview();
    desk.workspaces.put(W2, Some(WorkspaceId(1)));
    desk.workspaces.apply();
    desk.at(900);
    assert_eq!(desk.seen_windows(), [1]);
    desk.overview(Overview::Open);
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [1, 2, 3, 4]);
    assert_eq!(desk.drawn_in(W2).map(|(to, _)| to), desk.card(1));
    desk.overview(runs(false, 0));
    desk.at(1100);
    desk.at(1300);
    assert_eq!(desk.seen_windows(), [1]);
}

#[test]
fn a_window_kept_on_another_screen_stays_there() {
    let two = PlaceId(2);
    let mut desk = overview();
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    for (window, hidden) in [(W2, false), (W3, true)] {
        desk.laid.only_on.insert(window, two);
        desk.laid.at.insert(window, Point { x: 0, y: 995 });
        if !hidden {
            desk.laid.hidden.remove(&window);
        }
    }
    desk.overview(Overview::Open);
    desk.at(1000);
    assert!(desk.motions.slid(W2).is_none());
    assert_eq!(desk.seen_windows(), [1, 2, 4]);
    let all = desk.motions.pictured(&desk.windows);
    assert!(
        all.iter()
            .all(|one| (one.part == Part::Window(W2)) == (one.on == two))
    );
    desk.stands_on(WorkspaceId(4), 2, 4);
    let active = |one: &mut Workspace| one.states.active = true;
    desk.workspaces.change(WorkspaceId(4), active).unwrap();
    desk.workspaces.apply();
    desk.laid.overviews.insert(two, Overview::Open);
    desk.lays();
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [1, 2, 3, 4]);
    let cards = desk.motions.cards(two);
    for window in [W2, W3] {
        let slid = desk.motions.slid(window).unwrap();
        assert_eq!(slid.on, two);
        assert_eq!(slid.zoomed.map(|zoomed| zoomed.to), Some(cards[0].1.to));
    }
}

#[test]
fn a_switch_in_the_overview_slides_nothing_and_windows_glide_in_their_cards() {
    let mut desk = overview();
    desk.overview(Overview::Open);
    desk.at(1000);
    desk.goes_to(2);
    desk.at(1010);
    assert!(!desk.motions.moving());
    desk.laid.paces.insert(Animation::Move, LINE);
    desk.laid.at.insert(W4, Point { x: 100, y: 600 });
    desk.lays();
    desk.at(1010);
    desk.at(1060);
    assert!(desk.motions.moving());
    assert_eq!(desk.drawn_in(W4).map(|(to, _)| to), desk.card(4));
    let glides = desk
        .motions
        .carried(W4, Point { x: 100, y: 600 }, size(80, 100));
    let glides = glides.unwrap().to;
    assert!((glides.x - 50.0).abs() < 1.0, "{glides:?}");
}

#[test]
fn a_window_that_closes_in_the_overview_is_gone_at_once() {
    let mut desk = overview();
    desk.laid.paces.insert(Animation::Close, LINE);
    desk.overview(Overview::Open);
    desk.at(1000);
    desk.windows.close(W1).unwrap();
    desk.windows.close(W2).unwrap();
    desk.at(1010);
    assert!(!desk.motions.closes());
    assert_eq!(desk.seen_windows(), [3, 4]);
}

#[test]
fn the_overview_stays_when_windows_jump_and_goes_with_the_window_manager() {
    let mut desk = overview();
    desk.overview(runs(true, 0));
    desk.at(1000);
    desk.follows(false, true);
    close(desk.card(1), frame(300.0, 300.0, 200.0, 250.0));
    desk.overview(runs(false, 0));
    desk.follows(false, true);
    assert!(!desk.motions.is_zoomed(PLACE));
    desk.overview(runs(true, 0));
    desk.at(1200);
    desk.windows.unlay();
    desk.at(1210);
    assert!(!desk.motions.is_zoomed(PLACE));
}

#[test]
fn an_overview_that_arrives_early_stands_where_it_was_going() {
    let mut desk = overview();
    desk.overview(runs(true, 0));
    desk.at(1000);
    desk.motions.arrive();
    close(desk.card(1), frame(300.0, 300.0, 200.0, 250.0));
    assert!(!desk.motions.moving());
}

#[test]
fn a_window_hidden_from_capture_is_seen_on_its_card() {
    let mut desk = overview();
    desk.laid.unseen.insert(W3);
    desk.lays();
    desk.at(900);
    assert!(!desk.motions.shows_unseen());
    desk.overview(Overview::Open);
    desk.at(1000);
    assert!(desk.motions.shows_unseen());
}

#[test]
fn each_screen_has_an_overview_of_its_own_and_no_window_reaches_over() {
    let mut desk = overview();
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.stands_on(WorkspaceId(4), 2, 4);
    desk.workspaces.apply();
    desk.laid.at.insert(W1, Point { x: 0, y: 950 });
    desk.overview(Overview::Open);
    desk.at(1000);
    assert!(desk.motions.is_zoomed(PLACE) && !desk.motions.is_zoomed(PlaceId(2)));
    let all = desk.motions.pictured(&desk.windows);
    assert!(all.iter().all(|one| !one.may_be_on(PlaceId(2))), "{all:?}");
}

#[test]
fn bars_stay_over_a_window_that_covers_the_whole_screen() {
    use crate::panels::{PanelId, PanelWish};
    let mut desk = overview();
    let bar = PanelId(1);
    desk.windows.open_panel(bar, Some(PLACE), None).unwrap();
    let wish = PanelWish {
        layer: Layer::Top,
        size: size(800, 20),
        ..PanelWish::default()
    };
    let shown = Some(size(800, 20));
    desk.windows.panel_committed(bar, wish, shown).unwrap();
    desk.windows.sized(W1, Some(size(800, 1000))).unwrap();
    desk.laid.at.insert(W1, Point { x: 0, y: 0 });
    desk.lays();
    desk.at(1000);
    let last = |desk: &Desk| desk.motions.pictured(&desk.windows).last().unwrap().part;
    assert_eq!(last(&desk), Part::Window(W1));
    desk.overview(Overview::Open);
    desk.at(1010);
    assert_eq!(last(&desk), Part::Panel(bar));
}
