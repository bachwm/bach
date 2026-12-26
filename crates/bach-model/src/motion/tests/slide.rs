use super::*;
use crate::motion::slide::windows_of;
use crate::workspaces::{States, WorkspaceId};

pub(super) const W4: WindowId = WindowId(4);
pub(super) const W5: WindowId = WindowId(5);
const PAST: Pace = Pace::Curve {
    ms: 100,
    ease: [300, 2000, 600, 1500],
};

pub(super) fn screen(place: u64, y: i32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x: 0, y },
        size: size(800, 1000),
    }
}

pub(super) fn passing(style: Passing) -> Desk {
    let mut desk = desk(LINE);
    desk.windows.screens(&[screen(1, 0)]);
    desk.windows.sized(W1, Some(size(80, 100))).unwrap();
    desk.laid.at.insert(W1, Point { x: 20, y: 10 });
    desk.laid.paces = BTreeMap::from([(Animation::Workspace, LINE)]);
    desk.laid.passes = style;
    for (id, x) in [(W2, 200), (W3, 400), (W4, 600)] {
        desk.stands_at(id, x);
    }
    for id in 1..=4 {
        let workspace = WorkspaceId(id);
        desk.workspaces.make(workspace).unwrap();
        desk.stands_on(workspace, 1, u32::try_from(id).unwrap());
        desk.workspaces.put(WindowId(id), Some(workspace));
    }
    desk.goes_to(1);
    desk.at(100);
    desk
}

impl Desk {
    fn stands_at(&mut self, id: WindowId, y: i32) {
        self.adds(id, 0);
        self.windows.sized(id, Some(size(80, 100))).unwrap();
        self.laid.at.insert(id, Point { x: 0, y });
        self.lays();
    }

    pub(super) fn stands_on(&mut self, workspace: WorkspaceId, place: u64, number: u32) {
        let change = |one: &mut Workspace| {
            one.screen = Some(PlaceId(place));
            one.number = Some(number);
        };
        self.workspaces.change(workspace, change).unwrap();
    }

    pub(super) fn goes_to(&mut self, id: u64) {
        self.workspaces.apply();
        let ids: Vec<WorkspaceId> = self.workspaces.shown().keys().copied().collect();
        for one in ids {
            let change = |workspace: &mut Workspace| {
                workspace.states = States {
                    active: one.0 == id,
                    ..States::default()
                };
            };
            self.workspaces.change(one, change).unwrap();
        }
        self.workspaces.apply();
        self.laid.hidden = (1..=4).filter(|one| *one != id).map(WindowId).collect();
        self.lays();
    }

    fn by(&self, id: WindowId) -> Option<f64> {
        self.motions.slid(id).map(|slid| slid.down.round())
    }

    pub(super) fn seen_windows(&self) -> Vec<u64> {
        let all = self.motions.pictured(&self.windows);
        windows_of(&all).into_iter().map(|id| id.0).collect()
    }
}

#[test]
fn a_higher_workspace_comes_from_below_and_a_lower_one_from_above() {
    let mut desk = passing(Passing::Slide);
    assert!(!desk.motions.moving() && desk.by(W1).is_none());
    desk.goes_to(2);
    desk.at(1000);
    assert_eq!((desk.by(W1), desk.by(W2)), (Some(0.0), Some(1000.0)));
    assert_eq!(desk.seen_windows(), [1, 2]);
    assert_eq!(desk.windows.drawn().len(), 1);
    assert!(desk.motions.moving());
    desk.at(1050);
    assert_eq!((desk.by(W1), desk.by(W2)), (Some(-500.0), Some(500.0)));
    desk.at(1100);
    assert_eq!((desk.by(W1), desk.by(W2)), (None, None));
    assert_eq!(desk.seen_windows(), [2]);
    assert!(!desk.motions.moving());
    desk.goes_to(1);
    desk.at(2000);
    desk.at(2025);
    assert_eq!((desk.by(W2), desk.by(W1)), (Some(250.0), Some(-750.0)));
}

#[test]
fn a_switch_on_the_way_goes_on_from_what_is_seen() {
    let mut desk = passing(Passing::Slide);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1050);
    desk.goes_to(1);
    desk.at(1050);
    assert_eq!((desk.by(W1), desk.by(W2)), (Some(-500.0), Some(500.0)));
    desk.at(1100);
    assert_eq!((desk.by(W1), desk.by(W2)), (Some(-250.0), Some(750.0)));
    desk.goes_to(3);
    desk.at(1100);
    assert_eq!(desk.seen_windows(), [1, 2, 3]);
    assert_eq!((desk.by(W2), desk.by(W3)), (Some(750.0), Some(1750.0)));
    desk.goes_to(4);
    desk.at(1100);
    assert_eq!(desk.seen_windows(), [1, 2, 4]);
    assert_eq!(desk.by(W4), Some(1750.0));
    desk.at(1200);
    assert_eq!(desk.seen_windows(), [4]);
}

#[test]
fn a_spring_carries_its_speed_into_the_next_switch() {
    let mut desk = passing(Passing::Slide);
    desk.laid.paces.insert(Animation::Workspace, SPRING);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1100);
    let half = desk.by(W1).unwrap();
    desk.goes_to(1);
    desk.at(1100);
    desk.at(1105);
    assert!(desk.by(W1).unwrap() < half);
}

#[test]
fn a_fade_turns_one_workspace_clear_while_the_other_turns_solid() {
    let come = |desk: &Desk, id| {
        let slid = desk.motions.slid(id).unwrap();
        ((slid.come * 100.0).round(), slid.down)
    };
    let mut desk = passing(Passing::Fade);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1025);
    assert_eq!(come(&desk, W1), (75.0, 0.0));
    assert_eq!(come(&desk, W2), (25.0, 0.0));
    desk.goes_to(3);
    desk.at(1025);
    assert_eq!(come(&desk, W3), (0.0, 0.0));
    let mut desk = passing(Passing::Fade);
    desk.laid.paces.insert(Animation::Workspace, PAST);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1070);
    assert_eq!(come(&desk, W2), (100.0, 0.0));
}

#[test]
fn a_fade_that_is_changed_on_the_way_starts_from_the_shares_that_are_seen() {
    let shares = |desk: &Desk| {
        [W1, W2, W3].map(|id| {
            let slid = desk.motions.slid(id);
            slid.map_or(0.0, |slid| (slid.come * 100.0).round())
        })
    };
    let mut desk = passing(Passing::Fade);
    desk.laid.paces.insert(Animation::Workspace, PAST);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1050);
    assert_eq!(shares(&desk), [0.0, 100.0, 0.0]);
    desk.goes_to(3);
    desk.at(1050);
    assert_eq!(shares(&desk), [0.0, 100.0, 0.0]);
    desk.at(1060);
    let [_, two, three] = shares(&desk);
    assert!(two < 100.0 && three > 0.0, "{two} {three}");
}

#[test]
fn a_spring_that_runs_beyond_a_fade_turns_round_at_once() {
    let mut desk = passing(Passing::Fade);
    let bouncy = Pace::Spring {
        ms: 100,
        bounce: 50,
    };
    desk.laid.paces.insert(Animation::Workspace, bouncy);
    desk.goes_to(2);
    desk.at(1000);
    let come = |desk: &Desk, id| desk.motions.slid(id).map_or(0.0, |slid| slid.come);
    let full = (1001..1100).find(|ms| {
        desk.at(*ms);
        come(&desk, W2) >= 1.0
    });
    let full = full.unwrap();
    desk.goes_to(1);
    desk.at(full);
    assert_eq!(come(&desk, W1), 0.0);
    desk.at(full + 2);
    assert!(come(&desk, W1) > 0.0);
}

#[test]
fn windows_leave_in_the_places_and_the_order_they_last_had() {
    let mut desk = passing(Passing::Slide);
    desk.stands_at(W5, 50);
    desk.workspaces.put(W5, Some(WorkspaceId(1)));
    desk.workspaces.apply();
    desk.at(200);
    let placed = |desk: &Desk| {
        let all = desk.motions.pictured(&desk.windows).into_iter();
        let all = all.map(|one| (one.part, one.at.y));
        all.collect::<Vec<_>>()
    };
    let (one, five) = (Part::Window(W1), Part::Window(W5));
    let before = placed(&desk);
    assert_eq!(before, [(one, 10), (five, 50)]);
    desk.goes_to(2);
    desk.laid.hidden.insert(W5);
    desk.laid.at.insert(W1, Point { x: 0, y: 500 });
    desk.laid.stack = vec![W5, W1, W2, W3, W4];
    desk.lays();
    for ms in [1000, 1050] {
        desk.at(ms);
        let leaving = placed(&desk);
        assert_eq!(leaving[..2], before);
        assert_eq!(leaving.len(), 3);
    }
    desk.goes_to(3);
    desk.laid.hidden.insert(W5);
    desk.lays();
    desk.at(1050);
    let two = Part::Window(W2);
    assert_eq!(placed(&desk)[..3], [(one, 10), (five, 50), (two, 200)]);
}

#[test]
fn a_window_whose_app_takes_it_away_leaves_no_more_even_when_it_opens_anew() {
    for between in [true, false] {
        let mut desk = passing(Passing::Slide);
        desk.goes_to(2);
        desk.at(1000);
        desk.windows.sized(W1, None).unwrap();
        assert_eq!(desk.seen_windows(), [2]);
        if between {
            desk.at(1010);
        }
        desk.windows.sized(W1, Some(size(80, 100))).unwrap();
        desk.lays();
        assert_eq!(desk.seen_windows(), [2]);
        desk.at(1020);
        assert_eq!(desk.seen_windows(), [2]);
        assert_eq!(desk.by(W1), None);
    }
    let mut desk = passing(Passing::Slide);
    desk.windows.sized(W1, None).unwrap();
    desk.windows.sized(W1, Some(size(80, 100))).unwrap();
    desk.goes_to(2);
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [2]);
}

#[test]
fn a_switch_back_as_the_last_one_ends_slides_whether_a_frame_came_between_or_not() {
    for between in [true, false] {
        let mut desk = passing(Passing::Slide);
        desk.goes_to(2);
        desk.at(1000);
        desk.at(1090);
        if between {
            desk.at(1100);
        }
        desk.goes_to(1);
        desk.at(1100);
        assert_eq!((desk.by(W2), desk.by(W1)), (Some(0.0), Some(-1000.0)));
    }
}

#[test]
fn a_window_that_closes_as_it_has_slid_away_does_not_come_back_to_fade() {
    for arrives in [false, true] {
        let mut desk = passing(Passing::Slide);
        desk.laid.paces.insert(Animation::Close, LINE);
        desk.stands_at(W5, 800);
        desk.at(200);
        desk.goes_to(2);
        desk.at(1000);
        desk.at(1090);
        if arrives {
            desk.motions.arrive();
        }
        desk.windows.close(W1).unwrap();
        desk.windows.close(W5).unwrap();
        desk.at(1100);
        let left: Vec<_> = desk.left().iter().map(|left| left.id).collect();
        assert_eq!(left, [W5]);
    }
}

#[test]
fn a_window_that_comes_back_glides_to_the_place_it_got_while_it_left() {
    let mut desk = passing(Passing::Slide);
    desk.laid.paces.insert(Animation::Move, LINE);
    desk.laid.at.insert(W1, Point { x: 0, y: 300 });
    desk.lays();
    desk.at(200);
    desk.at(500);
    let seen = |desk: &Desk| {
        let all = desk.motions.pictured(&desk.windows);
        let one = all.iter().find(|one| one.part == Part::Window(W1)).unwrap();
        let carried = desk.motions.carried(W1, one.at, one.size);
        let y = carried.map_or(f64::from(one.at.y), |carried| carried.to.y);
        (y + desk.motions.slid(W1).map_or(0.0, |slid| slid.down)).round()
    };
    desk.laid.at.insert(W1, Point { x: 0, y: 600 });
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1025);
    assert_eq!(seen(&desk), 50.0);
    desk.goes_to(1);
    desk.at(1025);
    assert_eq!(seen(&desk), 50.0);
    desk.at(1200);
    assert_eq!(seen(&desk), 600.0);
}

#[test]
fn a_picture_that_closes_on_the_way_goes_with_the_screen_it_is_seen_on() {
    for (place, stays) in [(1, false), (2, true)] {
        let mut desk = passing(Passing::Slide);
        desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
        for id in [6, 7] {
            desk.workspaces.make(WorkspaceId(id)).unwrap();
            desk.stands_on(WorkspaceId(id), 2, u32::try_from(id).unwrap());
        }
        desk.laid.paces.insert(Animation::Move, LINE);
        desk.laid.paces.insert(Animation::Close, LINE);
        desk.stands_at(W5, 100);
        let shows = |desk: &mut Desk, ids: [u64; 2]| {
            desk.goes_to(ids[0]);
            let active = |one: &mut Workspace| one.states.active = true;
            desk.workspaces.change(WorkspaceId(ids[1]), active).unwrap();
            desk.workspaces.apply();
        };
        desk.windows.close(W1).unwrap();
        desk.windows.close(W2).unwrap();
        shows(&mut desk, [1, 6]);
        desk.at(500);
        desk.at(700);
        desk.laid.at.insert(W5, Point { x: 0, y: 1100 });
        desk.lays();
        desk.at(1000);
        desk.at(1025);
        desk.windows.close(W5).unwrap();
        desk.at(1025);
        assert_eq!(desk.left()[0].frame.y.round(), 350.0);
        shows(&mut desk, if place == 1 { [2, 6] } else { [1, 7] });
        desk.at(1030);
        assert_eq!(!desk.left().is_empty(), stays, "{place}");
        desk.at(1040);
        assert_eq!(!desk.left().is_empty(), stays, "{place}");
    }
}

#[test]
fn a_window_that_closes_as_it_slides_in_leaves_no_picture_on_the_next_screen() {
    let mut desk = passing(Passing::Slide);
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.laid.paces.insert(Animation::Close, LINE);
    desk.laid.at.insert(W1, Point { x: 0, y: 1100 });
    desk.goes_to(2);
    desk.at(500);
    desk.at(700);
    desk.goes_to(1);
    desk.at(1000);
    desk.at(1050);
    assert_eq!(desk.by(W1), Some(-500.0));
    desk.windows.close(W1).unwrap();
    desk.at(1060);
    assert!(desk.left().is_empty());
}

#[test]
fn a_window_that_goes_along_or_is_on_no_workspace_stands_still() {
    let mut desk = passing(Passing::Slide);
    desk.stands_at(W5, 800);
    desk.at(200);
    desk.workspaces.put(W1, Some(WorkspaceId(2)));
    desk.goes_to(2);
    desk.laid.hidden.remove(&W1);
    desk.lays();
    desk.at(1000);
    desk.at(1050);
    assert_eq!((desk.by(W1), desk.by(W5)), (None, None));
    assert_eq!(desk.by(W2), Some(500.0));
    assert_eq!(desk.seen_windows(), [1, 2, 5]);
}

#[test]
fn what_the_workspace_hid_before_the_switch_stays_hidden() {
    let mut desk = passing(Passing::Slide);
    desk.workspaces.put(W3, Some(WorkspaceId(1)));
    desk.goes_to(2);
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [1, 2]);
}

#[test]
fn a_window_that_slid_away_does_not_come_back_with_the_workspace_it_was_sent_to() {
    let mut desk = passing(Passing::Slide);
    desk.laid.paces.insert(Animation::Workspace, PAST);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1070);
    assert!(desk.by(W1).unwrap() < -1000.0);
    desk.workspaces.put(W1, Some(WorkspaceId(2)));
    desk.workspaces.apply();
    desk.lays();
    desk.at(1070);
    desk.goes_to(3);
    desk.at(1070);
    assert_eq!(desk.seen_windows(), [2, 3]);
}

#[test]
fn a_new_workspace_with_the_number_of_one_that_is_gone_takes_its_spot() {
    let mut desk = passing(Passing::Slide);
    desk.workspaces.remove(WorkspaceId(1));
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1050);
    let again = WorkspaceId(9);
    desk.workspaces.make(again).unwrap();
    desk.stands_on(again, 1, 1);
    desk.goes_to(9);
    desk.at(1050);
    desk.at(1100);
    assert_eq!(desk.by(W2), Some(750.0));
}

fn covers(desk: &mut Desk, id: WindowId) {
    desk.windows.sized(id, Some(size(800, 1000))).unwrap();
    desk.laid.at.insert(id, Point { x: 0, y: 0 });
    desk.lays();
}

#[test]
fn nothing_slides_without_a_pace_or_when_a_window_covers_the_screen() {
    let slides = |change: &dyn Fn(&mut Desk)| {
        let mut desk = passing(Passing::Slide);
        change(&mut desk);
        desk.goes_to(2);
        desk.at(1000);
        desk.motions.moving()
    };
    assert!(slides(&|_| {}));
    assert!(!slides(&|desk| {
        desk.laid.paces = BTreeMap::from([(Animation::Move, LINE)]);
    }));
    for id in [W1, W2] {
        assert!(!slides(&|desk| {
            covers(desk, id);
            desk.at(500);
        }));
    }
    for (only, passes) in [(1, false), (2, true)] {
        let kept_over = |desk: &mut Desk| {
            desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
            desk.stands_at(W5, 0);
            desk.laid.only_on.insert(W5, PlaceId(only));
            covers(desk, W5);
            desk.at(500);
        };
        assert_eq!(slides(&kept_over), passes, "{only}");
    }
    assert!(!slides(&|desk| desk.stands_on(WorkspaceId(1), 2, 1)));
    assert!(slides(&|desk| {
        let detach = |one: &mut Workspace| one.screen = None;
        desk.workspaces.change(WorkspaceId(1), detach).unwrap();
    }));
}

#[test]
fn a_slide_on_its_way_ends_where_windows_must_jump() {
    let halfway = |change: &dyn Fn(&mut Desk)| {
        let mut desk = passing(Passing::Slide);
        desk.goes_to(2);
        desk.at(1000);
        change(&mut desk);
        (desk.motions.moving(), desk.seen_windows().len())
    };
    assert_eq!(halfway(&|desk| desk.follows(false, false)), (true, 2));
    assert_eq!(halfway(&|desk| desk.follows(false, true)), (false, 1));
    assert_eq!(halfway(&|desk| desk.motions.arrive()), (false, 1));
    assert_eq!(halfway(&|desk| desk.motions.stop()), (false, 1));
    assert_eq!(
        halfway(&|desk| {
            covers(desk, W2);
            desk.follows(false, false);
        }),
        (false, 1)
    );
    assert_eq!(
        halfway(&|desk| {
            desk.laid.passes = Passing::Fade;
            desk.lays();
            desk.follows(false, false);
        }),
        (false, 1)
    );
}

#[test]
fn a_switch_after_one_that_jumped_slides_from_where_the_screen_is() {
    let mut desk = passing(Passing::Slide);
    desk.goes_to(2);
    desk.follows(false, true);
    desk.goes_to(3);
    desk.at(1000);
    assert_eq!((desk.by(W2), desk.by(W3)), (Some(0.0), Some(1000.0)));
}

#[test]
fn each_screen_slides_by_itself() {
    let mut desk = passing(Passing::Slide);
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.stands_at(W5, 1500);
    let other = WorkspaceId(5);
    desk.workspaces.make(other).unwrap();
    desk.workspaces.put(W5, Some(other));
    desk.stands_on(other, 2, 5);
    let active = |one: &mut Workspace| one.states.active = true;
    desk.workspaces.change(other, active).unwrap();
    desk.workspaces.apply();
    desk.at(500);
    desk.goes_to(2);
    desk.workspaces.change(other, active).unwrap();
    desk.workspaces.apply();
    desk.at(1000);
    let slid = desk.motions.slid(W2).unwrap();
    assert_eq!((slid.on, slid.down.round()), (PlaceId(1), 1000.0));
    assert_eq!(desk.by(W5), None);
}

#[test]
fn a_window_leaves_on_its_screen_though_it_goes_to_a_workspace_that_comes_on_another() {
    for [leaves, comes] in [[1, 2], [2, 1]] {
        let mut desk = passing(Passing::Slide);
        desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
        for id in 1..=4 {
            desk.stands_on(WorkspaceId(id), leaves, u32::try_from(id).unwrap());
        }
        for id in [5, 6] {
            desk.workspaces.make(WorkspaceId(id)).unwrap();
            desk.stands_on(WorkspaceId(id), comes, u32::try_from(id).unwrap());
        }
        for [one, other] in [[1, 5], [2, 6]] {
            desk.at(one * 500);
            desk.goes_to(one);
            let active = |one: &mut Workspace| one.states.active = true;
            desk.workspaces.change(WorkspaceId(other), active).unwrap();
            if other == 6 {
                desk.workspaces.put(W1, Some(WorkspaceId(other)));
            }
            desk.workspaces.apply();
            desk.at(one * 500 + 10);
        }
        desk.at(1060);
        let slid = desk.motions.slid(W1).unwrap();
        assert_eq!((slid.on, slid.down.round()), (PlaceId(leaves), -500.0));
        assert_eq!(
            slid.sheet.map(|sheet| sheet.y),
            Some(slid.down + 1000.0 * (leaves - 1) as f64)
        );
    }
}

#[test]
fn closed_windows_go_at_once_on_a_screen_that_switches_or_slides() {
    for slides in [true, false] {
        let mut desk = passing(Passing::Slide);
        if !slides {
            desk.laid.paces.remove(&Animation::Workspace);
        }
        desk.laid.paces.insert(Animation::Close, LINE);
        desk.stands_at(W5, 800);
        desk.at(200);
        desk.windows.close(W5).unwrap();
        desk.at(300);
        assert_eq!(desk.left().len(), 1);
        desk.goes_to(2);
        desk.at(310);
        assert!(desk.left().is_empty());
        desk.windows.close(W2).unwrap();
        desk.at(320);
        assert_eq!(desk.left().is_empty(), slides);
    }
}

#[test]
fn a_window_that_stands_still_and_closes_while_its_screen_slides_goes_at_once() {
    for slides in [true, false] {
        let mut desk = passing(Passing::Slide);
        if !slides {
            desk.laid.paces.remove(&Animation::Workspace);
        }
        desk.laid.paces.insert(Animation::Close, LINE);
        desk.stands_at(W5, 800);
        desk.at(200);
        desk.goes_to(2);
        desk.at(300);
        desk.at(310);
        assert_eq!(desk.by(W1).is_some(), slides);
        assert_eq!(desk.by(W5), None);
        desk.windows.close(W5).unwrap();
        desk.at(320);
        assert_eq!(desk.left().is_empty(), slides);
    }
}

#[test]
fn a_window_hidden_from_capture_is_still_one_while_it_slides_away() {
    let mut desk = passing(Passing::Slide);
    desk.laid.unseen.insert(W1);
    desk.lays();
    desk.at(200);
    desk.goes_to(2);
    desk.at(1000);
    assert!(!desk.windows.shows_unseen() && desk.motions.shows_unseen());
    desk.at(1100);
    assert!(!desk.motions.shows_unseen());
}

#[test]
fn a_window_kept_on_another_screen_takes_no_part_in_the_slide_of_its_workspace() {
    let mut desk = passing(Passing::Slide);
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    for id in [W1, W2] {
        desk.laid.only_on.insert(id, PlaceId(2));
    }
    desk.lays();
    desk.at(200);
    desk.goes_to(2);
    desk.at(500);
    assert_eq!((desk.by(W1), desk.by(W2)), (None, None));
    assert_eq!(desk.seen_windows(), [2]);
    desk.at(700);
    desk.goes_to(3);
    desk.at(1000);
    assert_eq!((desk.by(W2), desk.by(W3)), (None, Some(1000.0)));
    assert_eq!(desk.seen_windows(), [3]);
    let mut desk = held(2);
    desk.windows.screens(&[screen(1, 0), screen(2, 1000)]);
    desk.laid.only_on.insert(W3, PlaceId(2));
    desk.at(600);
    desk.holds(Some(3), 100);
    desk.at(1000);
    assert_eq!(desk.all_by(), [None, Some(-100.0), None, None]);
    assert_eq!(desk.seen_windows(), [2]);
    desk.laid.only_on.insert(W3, PlaceId(1));
    desk.lays();
    desk.at(1100);
    assert_eq!(desk.all_by(), [None, Some(-100.0), Some(900.0), None]);
}

const HAND: Pace = Pace::Spring { ms: 200, bounce: 0 };

impl Desk {
    fn holds(&mut self, beside: Option<u64>, by: i32) {
        let beside = beside.map(WorkspaceId);
        let view = View::Held { beside, by };
        self.laid.views.insert(PlaceId(1), view);
        self.lays();
    }

    fn lets_go(&mut self, speed: i32) {
        let view = View::LetGo { speed, pace: HAND };
        self.laid.views.insert(PlaceId(1), view);
        self.lays();
    }

    fn all_by(&self) -> [Option<f64>; 4] {
        [W1, W2, W3, W4].map(|id| self.by(id))
    }
}

fn held(at: u64) -> Desk {
    let mut desk = passing(Passing::Slide);
    desk.laid.paces.clear();
    desk.goes_to(at);
    desk.at(500);
    desk
}

#[test]
fn a_held_view_shows_the_workspace_beside_and_stands_as_long_as_the_hand_does() {
    let mut desk = held(2);
    assert!(!desk.motions.moving());
    desk.holds(Some(3), 100);
    for ms in [1000, 1100, 5000] {
        desk.at(ms);
        assert_eq!(desk.all_by(), [None, Some(-100.0), Some(900.0), None]);
    }
    assert_eq!(desk.seen_windows(), [2, 3]);
    assert_eq!(desk.windows.drawn().len(), 1);
    desk.holds(Some(3), 400);
    desk.at(5001);
    assert_eq!(desk.all_by(), [None, Some(-400.0), Some(600.0), None]);
    desk.holds(Some(1), -300);
    desk.at(5002);
    assert_eq!(desk.all_by(), [Some(-700.0), Some(300.0), None, None]);
    assert_eq!(desk.seen_windows(), [1, 2]);
    desk.holds(Some(1), -5000);
    desk.at(5003);
    assert_eq!(desk.by(W2), Some(1000.0));
    desk.holds(Some(3), 0);
    desk.at(5004);
    assert_eq!(desk.all_by(), [None, Some(0.0), Some(1000.0), None]);
}

#[test]
fn a_view_let_go_runs_on_to_the_new_workspace_with_the_speed_of_the_hand() {
    let runs = |speed: i32| {
        let mut desk = held(1);
        desk.holds(Some(2), 400);
        desk.at(1000);
        desk.lets_go(speed);
        desk.goes_to(2);
        desk.at(1000);
        assert_eq!((desk.by(W1), desk.by(W2)), (Some(-400.0), Some(600.0)));
        let mut last = 600.0;
        for ms in 1001..3000 {
            desk.at(ms);
            let by = desk.by(W2).unwrap_or(0.0);
            assert!((0.0..=last).contains(&by), "{speed} {ms} {by}");
            last = by;
            if ms == 1020 {
                last = by;
                break;
            }
        }
        let early = last;
        desk.at(4000);
        assert!(!desk.motions.moving());
        assert_eq!(desk.seen_windows(), [2]);
        early
    };
    let (rests, moves, wild, back) = (runs(0), runs(5000), runs(i32::MAX), runs(-5000));
    assert!(moves < rests && wild < moves, "{rests} {moves} {wild}");
    assert_eq!(rests, back);
}

#[test]
fn a_thrown_view_never_runs_beyond_the_workspace_it_goes_to() {
    let mut desk = held(1);
    desk.holds(Some(2), 900);
    desk.at(1000);
    desk.lets_go(i32::MAX);
    desk.goes_to(2);
    for ms in 1000..2000 {
        desk.at(ms);
        assert!(desk.by(W2).unwrap_or(0.0) >= 0.0);
    }
}

#[test]
fn a_view_let_go_without_a_switch_runs_back() {
    let mut desk = held(1);
    desk.holds(Some(2), 300);
    desk.at(1000);
    desk.lets_go(2000);
    desk.at(1000);
    assert_eq!((desk.by(W1), desk.by(W2)), (Some(-300.0), Some(700.0)));
    desk.at(1050);
    let by = desk.by(W1).unwrap();
    assert!(by > -300.0 && by < 0.0);
    assert_eq!(desk.by(W2), Some(1000.0 + by));
    desk.at(2000);
    assert!(!desk.motions.moving());
    assert_eq!(desk.seen_windows(), [1]);
    desk.goes_to(2);
    desk.at(2001);
    assert!(!desk.motions.moving());
}

#[test]
fn a_view_grabbed_on_its_way_goes_on_from_what_is_seen() {
    let mut desk = held(1);
    desk.holds(Some(2), 400);
    desk.at(1000);
    desk.lets_go(0);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1030);
    let seen = desk.by(W2).unwrap();
    assert!(seen > 100.0);
    desk.holds(Some(3), 0);
    desk.at(1030);
    let three = Some(seen + 1000.0);
    assert_eq!(
        desk.all_by(),
        [Some(seen - 1000.0), Some(seen), three, None]
    );
    desk.holds(Some(3), 100);
    desk.at(1040);
    assert_eq!(desk.by(W2), Some(seen - 100.0));
    desk.holds(Some(3), 900);
    desk.at(1050);
    assert_eq!(desk.by(W3), Some(seen + 100.0));
    desk.holds(Some(3), 1000);
    desk.at(1050);
    assert_eq!(desk.by(W3), Some(seen));
    desk.holds(Some(3), 2000);
    desk.at(1050);
    assert_eq!(desk.by(W3), Some(seen));
    desk.holds(Some(3), 100);
    desk.at(1060);
    let back = [seen - 1100.0, seen - 100.0, seen + 900.0].map(Some);
    assert_eq!(desk.all_by()[..3], back);
    assert_eq!(desk.seen_windows(), [1, 2, 3]);
}

#[test]
fn a_view_grabbed_two_workspaces_away_does_not_jump() {
    let mut desk = passing(Passing::Slide);
    desk.goes_to(2);
    desk.at(1000);
    desk.at(1020);
    desk.goes_to(3);
    desk.at(1020);
    desk.at(1030);
    let seen = desk.by(W3).unwrap();
    assert!(seen > 1000.0);
    desk.holds(Some(2), 0);
    desk.at(1030);
    assert_eq!(desk.by(W3), Some(seen));
    desk.holds(Some(2), -50);
    desk.at(1040);
    assert_eq!(desk.by(W3), Some(seen));
    desk.holds(Some(2), 50);
    desk.at(1050);
    assert_eq!(desk.by(W3), Some(seen - 50.0));
}

#[test]
fn a_view_let_go_goes_on_when_the_next_round_says_nothing() {
    let mut desk = held(1);
    desk.holds(Some(2), 500);
    desk.at(1000);
    desk.lets_go(0);
    desk.at(1000);
    desk.laid.views.clear();
    desk.lays();
    desk.at(1020);
    assert!(desk.by(W1).is_some_and(|by| by < 0.0));
    desk.at(3000);
    assert!(!desk.motions.moving());
}

#[test]
fn a_switch_under_the_hand_does_not_count_its_way_twice() {
    for pace in [None, Some(LINE)] {
        let mut desk = held(1);
        desk.laid
            .paces
            .extend(pace.map(|it| (Animation::Workspace, it)));
        desk.holds(Some(2), 300);
        desk.at(1000);
        desk.goes_to(2);
        desk.holds(Some(3), 300);
        desk.at(1000);
        let seen = if pace.is_some() { 700.0 } else { 0.0 };
        assert_eq!(desk.by(W2), Some(seen));
        desk.holds(Some(3), 400);
        desk.at(1010);
        assert_eq!(desk.by(W2), Some(seen - 100.0));
    }
}

#[test]
fn a_window_on_no_workspace_stands_still_under_the_hand_and_after_it() {
    for commits in [true, false] {
        let mut desk = held(1);
        desk.stands_at(W5, 800);
        desk.at(600);
        desk.holds(Some(2), 300);
        desk.at(1000);
        assert_eq!((desk.by(W1), desk.by(W5)), (Some(-300.0), None));
        let on = if commits { 2 } else { 1 };
        desk.workspaces.put(W5, Some(WorkspaceId(on)));
        desk.lets_go(0);
        desk.goes_to(on);
        for ms in [1000, 1020, 1040] {
            desk.at(ms);
            assert!(desk.by(W1).is_some());
            assert_eq!(desk.by(W5), None);
        }
    }
}

#[test]
fn nothing_is_held_when_windows_jump_or_one_covers_the_screen() {
    let mut desk = held(1);
    desk.holds(Some(2), 300);
    desk.at(1000);
    desk.follows(false, true);
    assert!(!desk.motions.moving());
    assert_eq!(desk.seen_windows(), [1]);
    desk.at(1001);
    assert_eq!(desk.by(W1), Some(-300.0));
    desk.motions.arrive();
    desk.lets_go(0);
    desk.at(1002);
    assert!(!desk.motions.moving());
    for id in [W1, W2] {
        let mut desk = held(1);
        covers(&mut desk, id);
        desk.holds(Some(2), 300);
        desk.at(1000);
        assert!(!desk.motions.moving());
        assert_eq!(desk.seen_windows(), [1]);
        desk.lets_go(0);
        desk.goes_to(2);
        desk.at(1001);
        assert!(!desk.motions.moving());
    }
}

#[test]
fn a_neighbour_that_is_not_there_is_nothing() {
    for (beside, gone) in [
        (None, false),
        (Some(9), false),
        (Some(1), false),
        (Some(2), true),
    ] {
        let mut desk = held(1);
        if gone {
            desk.stands_on(WorkspaceId(2), 2, 2);
            desk.goes_to(1);
        }
        desk.holds(beside, 300);
        desk.at(1000);
        assert_eq!(desk.seen_windows(), [1]);
        assert_eq!(desk.by(W1), Some(-300.0));
    }
}

#[test]
fn a_held_fade_shows_as_much_of_the_other_as_the_hand_has_gone() {
    let mut desk = held(1);
    desk.laid.passes = Passing::Fade;
    desk.lays();
    desk.holds(Some(2), 250);
    desk.at(1000);
    let come = |id| desk.motions.slid(id).map(|slid| (slid.come, slid.down));
    assert_eq!((come(W1), come(W2)), (Some((0.75, 0.0)), Some((0.25, 0.0))));
}

#[test]
fn a_window_that_opens_or_goes_on_the_workspace_beside_is_seen_so() {
    let mut desk = held(1);
    desk.holds(Some(2), 300);
    desk.at(1000);
    desk.laid.hidden.insert(W5);
    desk.stands_at(W5, 250);
    desk.workspaces.put(W5, Some(WorkspaceId(2)));
    desk.workspaces.apply();
    desk.at(1010);
    assert_eq!(desk.by(W5), Some(700.0));
    desk.windows.close(W2).unwrap();
    desk.at(1020);
    assert_eq!(desk.seen_windows(), [1, 5]);
}

#[test]
fn another_neighbour_on_the_same_side_takes_the_place_of_the_last() {
    let mut desk = held(1);
    for (beside, seen) in [
        (Some(3), vec![1, 3]),
        (Some(2), vec![1, 2]),
        (Some(3), vec![1, 3]),
    ] {
        desk.holds(beside, 600);
        desk.at(1000);
        assert_eq!(desk.seen_windows(), seen);
        let id = WindowId(beside.unwrap());
        assert_eq!(desk.by(id), Some(400.0));
    }
    desk.lets_go(0);
    desk.goes_to(3);
    desk.at(1000);
    assert_eq!((desk.by(W1), desk.by(W3)), (Some(-600.0), Some(400.0)));
}

#[test]
fn a_neighbour_that_goes_to_another_screen_is_seen_no_more() {
    let mut desk = held(1);
    desk.holds(Some(2), 600);
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [1, 2]);
    desk.stands_on(WorkspaceId(2), 2, 2);
    desk.workspaces.apply();
    desk.holds(None, 100);
    desk.at(1000);
    assert_eq!(desk.seen_windows(), [1]);
}

#[test]
fn a_neighbour_that_is_no_longer_asked_for_is_seen_no_more() {
    for beside in [None, Some(1), Some(9)] {
        let mut desk = held(1);
        desk.holds(Some(2), 600);
        desk.at(1000);
        assert_eq!(desk.seen_windows(), [1, 2]);
        desk.holds(beside, 600);
        desk.at(1000);
        assert_eq!(desk.seen_windows(), [1], "{beside:?}");
        assert_eq!(desk.by(W1), Some(-600.0));
    }
}

#[test]
fn a_hand_that_turns_a_jump_round_reaches_the_workspace_in_between() {
    let mut desk = passing(Passing::Slide);
    desk.goes_to(3);
    desk.at(1000);
    desk.at(1060);
    let seen = desk.by(W3).unwrap();
    assert!(seen > 0.0 && seen < 1000.0);
    desk.holds(None, 0);
    desk.at(1060);
    let stands = [Some(seen - 1000.0), None, Some(seen), None];
    assert_eq!(desk.all_by(), stands);
    desk.holds(Some(2), -1);
    desk.at(1061);
    let by = desk.by(W1).unwrap();
    assert!((by - (seen - 1000.0)).abs() <= 3.0, "{by}");
    assert_eq!(desk.by(W2), Some(by - 1000.0));
    desk.holds(Some(2), -1000);
    desk.at(1070);
    assert_eq!((desk.by(W2), desk.by(W1)), (Some(0.0), Some(1000.0)));
    desk.holds(Some(2), -100);
    desk.at(1080);
    assert!(desk.by(W1).is_some_and(|by| by < 0.0));
    desk.holds(Some(2), -500);
    desk.at(1090);
    desk.lets_go(0);
    desk.goes_to(2);
    desk.at(1090);
    assert_eq!(desk.by(W2), Some(-800.0));
    desk.at(3000);
    assert_eq!(desk.by(W2), None);
    assert_eq!(desk.windows.drawn().len(), 1);
    assert!(!desk.motions.moving());
}

#[test]
fn a_workspace_that_left_on_the_other_side_comes_in_on_the_side_of_the_hand() {
    let mut desk = passing(Passing::Slide);
    desk.goes_to(3);
    desk.at(1000);
    desk.at(1060);
    desk.goes_to(2);
    desk.at(1060);
    desk.at(1135);
    let first = [desk.by(W1), desk.by(W2)];
    let seen = desk.by(W2).unwrap();
    assert!(seen < 0.0 && seen > -1000.0, "{seen}");
    assert_eq!(desk.by(W1), Some(seen + 1000.0));
    desk.holds(Some(1), -1);
    desk.at(1135);
    assert!((desk.by(W1).unwrap() - desk.by(W2).unwrap() - 1000.0).abs() < 1.0);
    desk.holds(Some(1), -1000);
    desk.at(1140);
    assert_eq!(
        (desk.by(W1), desk.by(W2)),
        (Some(seen), Some(seen + 1000.0))
    );
    desk.holds(Some(1), 0);
    desk.at(1150);
    assert_eq!([desk.by(W1), desk.by(W2)], first);
    desk.holds(Some(1), -1000);
    desk.at(1160);
    desk.lets_go(0);
    desk.goes_to(1);
    desk.at(1160);
    assert_eq!(
        (desk.by(W1), desk.by(W2)),
        (Some(seen), Some(seen + 1000.0))
    );
    desk.holds(Some(2), 0);
    desk.at(1160);
    assert_eq!(
        (desk.by(W1), desk.by(W2)),
        (Some(seen), Some(seen + 1000.0))
    );
}
