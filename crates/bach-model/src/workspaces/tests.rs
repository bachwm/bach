use super::*;
use crate::layout::{Size, Spot};
use crate::windows::Laid;

const ONE: WorkspaceId = WorkspaceId(1);
const TWO: WorkspaceId = WorkspaceId(2);
const THREE: WorkspaceId = WorkspaceId(3);

fn active() -> States {
    States {
        active: true,
        ..States::default()
    }
}

#[test]
fn a_workspace_is_seen_only_once_its_round_is_shown_with_all_it_was_given() {
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    workspaces.name(ONE, "web").unwrap();
    workspaces
        .change(ONE, |workspace| {
            workspace.number = Some(2);
            workspace.screen = Some(PlaceId(1));
            workspace.states.active = true;
        })
        .unwrap();
    assert!(workspaces.shown().is_empty());
    assert!(workspaces.apply());
    let made = Workspace {
        name: "web".to_string(),
        number: Some(2),
        screen: Some(PlaceId(1)),
        states: active(),
        abilities: Abilities::default(),
        card: None,
        look: CardLook::default(),
        label: None,
    };
    assert_eq!(workspaces.shown().get(&ONE), Some(&made));
    assert!(!workspaces.apply());
}

#[test]
fn a_change_back_within_a_round_changes_nothing() {
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    workspaces.name(ONE, "web").unwrap();
    workspaces.apply();
    workspaces.name(ONE, "mail").unwrap();
    workspaces.name(ONE, "web").unwrap();
    assert!(!workspaces.apply());
    workspaces.name(ONE, "mail").unwrap();
    assert!(workspaces.apply());
    assert_eq!(workspaces.shown()[&ONE].name, "mail");
}

#[test]
fn a_workspace_removed_before_it_was_shown_is_never_seen() {
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    workspaces.remove(ONE);
    assert!(!workspaces.apply());
    workspaces.make(TWO).unwrap();
    workspaces.apply();
    workspaces.name(TWO, "web").unwrap();
    workspaces.remove(TWO);
    assert!(workspaces.apply());
    assert!(workspaces.shown().is_empty());
}

#[test]
fn an_unknown_or_removed_workspace_takes_no_change_and_a_workspace_is_made_once() {
    let mut workspaces = Workspaces::new();
    assert_eq!(workspaces.name(ONE, "web"), Err(Refused::Unknown));
    workspaces.make(ONE).unwrap();
    assert_eq!(workspaces.make(ONE), Err(Refused::Twice));
    workspaces.apply();
    assert_eq!(workspaces.make(ONE), Err(Refused::Twice));
    workspaces.remove(ONE);
    assert_eq!(
        workspaces.change(ONE, |workspace| workspace.number = Some(1)),
        Err(Refused::Unknown)
    );
    assert_eq!(workspaces.make(ONE), Err(Refused::Twice));
    assert!(workspaces.apply());
    assert!(workspaces.shown().is_empty());
}

#[test]
fn a_name_longer_than_the_limit_is_refused_and_one_at_it_is_taken() {
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    assert_eq!(
        workspaces.name(ONE, &"x".repeat(NAME_BYTES + 1)),
        Err(Refused::LongName)
    );
    assert_eq!(workspaces.name(ONE, &"é".repeat(NAME_BYTES / 2)), Ok(()));
}

#[test]
fn no_more_workspaces_than_the_limit_live_at_once_counting_those_on_their_way() {
    let mut workspaces = Workspaces::new();
    for id in 0..WORKSPACES as u64 - 1 {
        workspaces.make(WorkspaceId(id)).unwrap();
    }
    workspaces.apply();
    workspaces.make(WorkspaceId(1000)).unwrap();
    assert_eq!(workspaces.make(WorkspaceId(1001)), Err(Refused::Many));
    workspaces.remove(WorkspaceId(0));
    workspaces.make(WorkspaceId(1001)).unwrap();
    assert_eq!(workspaces.make(WorkspaceId(1002)), Err(Refused::Many));
    workspaces.apply();
    assert_eq!(workspaces.shown().len(), WORKSPACES);
}

#[test]
fn clearing_removes_every_shown_workspace_and_forgets_what_was_wished() {
    let mut workspaces = Workspaces::new();
    assert!(!workspaces.clear());
    workspaces.make(ONE).unwrap();
    workspaces.apply();
    workspaces.make(TWO).unwrap();
    workspaces.name(ONE, "web").unwrap();
    assert!(workspaces.clear());
    assert!(!workspaces.apply());
    assert!(workspaces.shown().is_empty());
}

#[test]
fn bars_list_a_workspace_in_the_group_of_its_screen_only_while_the_screen_is_lit() {
    let mut workspaces = Workspaces::new();
    for (id, screen) in [(ONE, Some(1)), (TWO, Some(2)), (THREE, None)] {
        workspaces.make(id).unwrap();
        workspaces
            .change(id, |workspace| {
                workspace.screen = screen.map(PlaceId);
                workspace.states = active();
            })
            .unwrap();
    }
    workspaces.apply();
    let listed = workspaces.listed(&[PlaceId(1)]);
    assert_eq!(listed[&ONE].group, Some(PlaceId(1)));
    assert_eq!(listed[&TWO].group, None);
    assert_eq!(listed[&THREE].group, None);
    assert_eq!(listed[&ONE].states, active());
    let listed = workspaces.listed(&[PlaceId(1), PlaceId(2)]);
    assert_eq!(listed[&TWO].group, Some(PlaceId(2)));
}

#[test]
fn of_two_workspaces_with_one_number_in_a_group_the_one_made_later_gets_the_first_free_number() {
    let mut workspaces = Workspaces::new();
    for (id, screen) in [(ONE, 1), (TWO, 1), (THREE, 2)] {
        workspaces.make(id).unwrap();
        workspaces
            .change(id, |workspace| {
                workspace.screen = Some(PlaceId(screen));
                workspace.number = Some(1);
            })
            .unwrap();
    }
    workspaces.apply();
    let listed = workspaces.listed(&[PlaceId(1), PlaceId(2)]);
    assert_eq!(listed[&ONE].number, Some(1));
    assert_eq!(listed[&TWO].number, Some(2));
    assert_eq!(listed[&THREE].number, Some(1));
    let listed = workspaces.listed(&[]);
    assert_eq!(listed[&ONE].number, Some(1));
    assert_eq!(listed[&TWO].number, Some(1));
    assert_eq!(listed[&THREE].number, Some(1));
    let listed = workspaces.listed(&[PlaceId(1)]);
    assert_eq!(listed[&ONE].number, Some(1));
    assert_eq!(listed[&TWO].number, Some(2));
    assert_eq!(listed[&THREE].number, Some(1));
    assert_eq!(listed[&THREE].group, None);
}

#[test]
fn every_workspace_in_a_group_gets_a_number_of_its_own_around_those_given() {
    let mut workspaces = Workspaces::new();
    for (id, number) in [
        (ONE, None),
        (TWO, Some(1)),
        (THREE, None),
        (WorkspaceId(4), Some(3)),
    ] {
        workspaces.make(id).unwrap();
        workspaces
            .change(id, |workspace| {
                workspace.screen = Some(PlaceId(1));
                workspace.number = number;
            })
            .unwrap();
    }
    workspaces.apply();
    let listed = workspaces.listed(&[PlaceId(1)]);
    let numbers: Vec<Option<u32>> = listed.values().map(|listed| listed.number).collect();
    assert_eq!(numbers, [Some(2), Some(1), Some(4), Some(3)]);
    let listed = workspaces.listed(&[]);
    assert_eq!(listed[&ONE].number, None);
    assert_eq!(listed[&TWO].number, Some(1));
}

fn able(workspaces: &mut Workspaces, id: WorkspaceId, abilities: Abilities) {
    workspaces.make(id).unwrap();
    workspaces
        .change(id, |workspace| workspace.abilities = abilities)
        .unwrap();
}

#[test]
fn a_bar_may_ask_only_what_the_shown_workspace_offers() {
    let mut workspaces = Workspaces::new();
    able(
        &mut workspaces,
        ONE,
        Abilities {
            activate: true,
            assign: true,
            ..Abilities::default()
        },
    );
    assert!(!workspaces.ask(Asked::Activate(ONE)));
    workspaces.apply();
    assert!(workspaces.ask(Asked::Activate(ONE)));
    assert!(!workspaces.ask(Asked::Deactivate(ONE)));
    assert!(!workspaces.ask(Asked::Remove(ONE)));
    assert!(workspaces.ask(Asked::Assign(ONE, PlaceId(2))));
    assert!(!workspaces.ask(Asked::Activate(TWO)));
    assert_eq!(
        workspaces.asks(),
        [Asked::Activate(ONE), Asked::Assign(ONE, PlaceId(2))]
    );
    assert!(workspaces.asks().is_empty());
}

#[test]
fn every_ability_lets_its_own_ask_through() {
    let mut workspaces = Workspaces::new();
    able(
        &mut workspaces,
        ONE,
        Abilities {
            deactivate: true,
            remove: true,
            ..Abilities::default()
        },
    );
    workspaces.apply();
    assert!(!workspaces.ask(Asked::Activate(ONE)));
    assert!(workspaces.ask(Asked::Deactivate(ONE)));
    assert!(workspaces.ask(Asked::Remove(ONE)));
    assert!(!workspaces.ask(Asked::Assign(ONE, PlaceId(1))));
}

#[test]
fn a_new_workspace_may_be_asked_for_only_once_making_is_offered_and_shown() {
    let mut workspaces = Workspaces::new();
    let asked = || Asked::Make(PlaceId(1), "new".to_string());
    assert!(!workspaces.ask(asked()));
    workspaces.offer_making(true);
    assert!(!workspaces.making());
    assert!(!workspaces.ask(asked()));
    assert!(workspaces.apply());
    assert!(workspaces.making());
    assert!(workspaces.ask(asked()));
    assert!(!workspaces.ask(Asked::Make(PlaceId(1), "n".repeat(NAME_BYTES + 1))));
    assert!(workspaces.ask(Asked::Make(PlaceId(1), "n".repeat(NAME_BYTES))));
    workspaces.offer_making(true);
    assert!(!workspaces.apply());
    workspaces.offer_making(false);
    assert!(workspaces.apply());
    assert!(!workspaces.ask(asked()));
}

#[test]
fn no_more_asks_than_the_limit_wait_and_a_drop_forgets_them_and_making() {
    let mut workspaces = Workspaces::new();
    workspaces.offer_making(true);
    workspaces.apply();
    for _ in 0..ASKS {
        assert!(workspaces.ask(Asked::Make(PlaceId(1), String::new())));
    }
    assert!(!workspaces.ask(Asked::Make(PlaceId(1), String::new())));
    assert!(workspaces.clear());
    assert!(!workspaces.making());
    assert!(workspaces.asks().is_empty());
    assert!(!workspaces.clear());
}

#[test]
fn bars_are_told_each_workspace_abilities() {
    let mut workspaces = Workspaces::new();
    let abilities = Abilities {
        remove: true,
        ..Abilities::default()
    };
    able(&mut workspaces, ONE, abilities);
    workspaces.apply();
    assert_eq!(
        workspaces
            .listed(&[])
            .get(&ONE)
            .map(|listed| listed.abilities),
        Some(abilities)
    );
}

#[test]
fn asks_naming_a_screen_no_longer_lit_are_forgotten_and_the_rest_wait() {
    let mut workspaces = Workspaces::new();
    able(
        &mut workspaces,
        ONE,
        Abilities {
            activate: true,
            assign: true,
            ..Abilities::default()
        },
    );
    workspaces.offer_making(true);
    workspaces.apply();
    assert!(workspaces.ask(Asked::Assign(ONE, PlaceId(2))));
    assert!(workspaces.ask(Asked::Make(PlaceId(2), "gone".to_string())));
    assert!(workspaces.ask(Asked::Activate(ONE)));
    assert!(workspaces.ask(Asked::Assign(ONE, PlaceId(1))));
    assert!(workspaces.ask(Asked::Make(PlaceId(1), "kept".to_string())));
    workspaces.asks_on(&[PlaceId(1)]);
    assert_eq!(
        workspaces.asks(),
        [
            Asked::Activate(ONE),
            Asked::Assign(ONE, PlaceId(1)),
            Asked::Make(PlaceId(1), "kept".to_string()),
        ]
    );
}

#[test]
fn a_window_joins_a_workspace_once_the_round_is_shown_and_is_on_one_at_most() {
    let first = WindowId(1);
    let second = WindowId(2);
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    workspaces.make(TWO).unwrap();
    workspaces.put(first, Some(ONE));
    workspaces.put(second, Some(ONE));
    assert_eq!(workspaces.on(first), None);
    workspaces.apply();
    assert_eq!(workspaces.on(first), Some(ONE));
    assert_eq!(workspaces.windows_on(ONE), [first, second]);
    workspaces.put(first, Some(TWO));
    workspaces.put(second, None);
    assert_eq!(workspaces.windows_on(ONE), [first, second]);
    assert!(!workspaces.apply());
    assert_eq!(workspaces.windows_on(ONE), []);
    assert_eq!(workspaces.windows_on(TWO), [first]);
    assert_eq!(workspaces.on(second), None);
}

#[test]
fn a_window_on_a_workspace_that_goes_or_never_came_is_on_none() {
    let window = WindowId(1);
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    workspaces.put(window, Some(ONE));
    workspaces.apply();
    workspaces.remove(ONE);
    workspaces.apply();
    assert_eq!(workspaces.on(window), None);
    workspaces.make(TWO).unwrap();
    workspaces.put(window, Some(TWO));
    workspaces.remove(TWO);
    workspaces.put(WindowId(2), Some(THREE));
    workspaces.apply();
    assert_eq!(workspaces.on(window), None);
    assert_eq!(workspaces.on(WindowId(2)), None);
    workspaces.make(THREE).unwrap();
    workspaces.apply();
    assert_eq!(workspaces.windows_on(THREE), []);
}

#[test]
fn a_closed_window_and_a_drop_forget_where_windows_were() {
    let window = WindowId(1);
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    workspaces.put(window, Some(ONE));
    workspaces.put(WindowId(2), Some(ONE));
    workspaces.apply();
    workspaces.put(window, Some(ONE));
    assert!(workspaces.closed(window));
    assert!(!workspaces.closed(window));
    workspaces.apply();
    assert_eq!(workspaces.windows_on(ONE), [WindowId(2)]);
    workspaces.put(WindowId(3), Some(ONE));
    workspaces.clear();
    workspaces.make(ONE).unwrap();
    workspaces.apply();
    assert_eq!(workspaces.windows_on(ONE), []);
}

#[test]
fn a_screen_shows_cards_only_while_its_active_workspace_has_one() {
    let (one, other) = (WorkspaceId(1), WorkspaceId(2));
    let mut workspaces = Workspaces::default();
    for id in [one, other] {
        workspaces.make(id).unwrap();
        let change = |workspace: &mut Workspace| {
            workspace.screen = Some(PlaceId(1));
            workspace.states.active = id == one;
        };
        workspaces.change(id, change).unwrap();
    }
    let card = Some(Card {
        at: Point { x: 0, y: 0 },
        width: 100,
    });
    let shows = |workspaces: &mut Workspaces| {
        workspaces.apply();
        [1, 2].map(|place| workspaces.shows_cards(PlaceId(place)))
    };
    workspaces.lay(other, card).unwrap();
    assert_eq!(shows(&mut workspaces), [false, false]);
    workspaces.lay(one, card).unwrap();
    assert_eq!(shows(&mut workspaces), [true, false]);
    workspaces.lay(one, None).unwrap();
    assert_eq!(shows(&mut workspaces), [false, false]);
}

#[test]
fn the_look_of_a_card_is_taken_up_to_its_bounds() {
    let mut workspaces = Workspaces::new();
    let look = |corners, frame| CardLook {
        corners,
        frame,
        color: 7,
    };
    workspaces.make(ONE).unwrap();
    for (corners, frame) in [(CARD_CORNERS_MOST + 1, 0), (0, CARD_FRAME_MOST + 1)] {
        let refused = workspaces.frame(ONE, look(corners, frame));
        assert_eq!(refused, Err(Refused::CardLook));
    }
    let most = look(CARD_CORNERS_MOST, CARD_FRAME_MOST);
    assert_eq!(workspaces.frame(ONE, most), Ok(()));
    assert_eq!(workspaces.frame(TWO, most), Err(Refused::Unknown));
    workspaces.apply();
    assert_eq!(workspaces.shown()[&ONE].look, most);
}

#[test]
fn the_label_of_a_window_is_seen_with_its_round_and_goes_with_the_window() {
    let mut workspaces = Workspaces::new();
    let label = |id| Label {
        picture: LabelId(id),
        at: Point { x: 2, y: -3 },
    };
    let (first, second) = (WindowId(1), WindowId(2));
    let on = PlaceId(4);
    workspaces.make(ONE).unwrap();
    let changed = workspaces.change(ONE, |workspace| {
        workspace.screen = Some(on);
        workspace.label = Some(label(1));
    });
    changed.unwrap();
    workspaces.put(first, Some(ONE));
    workspaces.label(first, Some(label(2)));
    workspaces.label(second, Some(label(3)));
    assert_eq!(workspaces.label_of(first), None);
    let windows = Windows::new();
    assert!(workspaces.labels_on(&windows).is_empty());
    workspaces.apply();
    assert_eq!(workspaces.label_of(first), Some(label(2)));
    let seen = [1, 2].map(|id| (LabelId(id), BTreeSet::from([on])));
    assert_eq!(workspaces.labels_on(&windows), BTreeMap::from(seen));
    workspaces.label(first, None);
    workspaces.closed(second);
    workspaces.apply();
    assert_eq!(
        (workspaces.label_of(first), workspaces.label_of(second)),
        (None, None)
    );
    workspaces.label(first, Some(label(2)));
    workspaces.closed(first);
    workspaces.apply();
    assert_eq!(workspaces.label_of(first), None);
    workspaces.label(first, Some(label(2)));
    workspaces.apply();
    workspaces.clear();
    assert_eq!(workspaces.label_of(first), None);
}

#[test]
fn a_label_is_on_every_screen_that_shows_a_window_it_was_given_to() {
    let lit = [(1, 0), (2, 100)].map(|(place, x)| Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size {
            width: 100,
            height: 100,
        },
    });
    let [left, right] = [lit[0].place, lit[1].place];
    let ids = [1, 2, 3].map(WindowId);
    let [loose, kept, homely] = ids;
    let mut windows = Windows::new();
    windows.screens(&lit);
    let size = Size {
        width: 40,
        height: 40,
    };
    for id in ids {
        windows.open(id).unwrap();
        windows.sized(id, Some(size)).unwrap();
    }
    windows.lay(Laid {
        at: ids.map(|id| (id, Point { x: 110, y: 10 })).into(),
        only_on: BTreeMap::from([(kept, right)]),
        ..Laid::default()
    });
    let mut workspaces = Workspaces::new();
    workspaces.make(ONE).unwrap();
    let stands = workspaces.change(ONE, |workspace| workspace.screen = Some(left));
    stands.unwrap();
    for (window, label) in [(loose, 1), (kept, 2), (homely, 3)] {
        workspaces.label(
            window,
            Some(Label {
                picture: LabelId(label),
                at: Point { x: 0, y: 0 },
            }),
        );
    }
    for window in [kept, homely] {
        workspaces.put(window, Some(ONE));
    }
    workspaces.apply();
    let wanted = [(1, right), (2, right), (3, left)];
    let wanted = wanted.map(|(id, on)| (LabelId(id), BTreeSet::from([on])));
    assert_eq!(workspaces.labels_on(&windows), BTreeMap::from(wanted));
}

#[test]
fn a_mark_comes_with_its_round_and_goes_when_it_is_empty_or_its_window_closes() {
    let mut workspaces = Workspaces::new();
    let mark = |width| Mark {
        at: Point { x: 1, y: 2 },
        width,
        height: 4,
        color: 5,
    };
    let [first, second] = [1, 2].map(WindowId);
    workspaces.mark(first, mark(3));
    workspaces.mark(second, mark(6));
    assert_eq!(workspaces.mark_of(first), None);
    workspaces.apply();
    assert_eq!(workspaces.mark_of(first), Some(mark(3)));
    workspaces.mark(first, mark(0));
    workspaces.closed(second);
    workspaces.apply();
    assert_eq!(workspaces.mark_of(first), None);
    assert_eq!(workspaces.mark_of(second), None);
    workspaces.mark(first, mark(3));
    workspaces.clear();
    workspaces.apply();
    assert_eq!(workspaces.mark_of(first), None);
}

#[test]
fn a_window_has_two_lights_that_come_with_their_round_and_go_with_it() {
    let mut workspaces = Workspaces::new();
    let light = |width| Mark {
        at: Point { x: 1, y: 2 },
        width,
        height: 4,
        color: 5,
    };
    let seen = |workspaces: &Workspaces| -> Vec<u32> {
        let lights = workspaces.lights_of(WindowId(1));
        lights.map(|light| light.width).collect()
    };
    let window = WindowId(1);
    workspaces.light(window, Line::Second, light(6));
    workspaces.light(window, Line::First, light(3));
    assert_eq!(seen(&workspaces), []);
    workspaces.apply();
    assert_eq!(seen(&workspaces), [3, 6]);
    assert_eq!(workspaces.lights_of(WindowId(2)).count(), 0);
    workspaces.light(window, Line::First, light(0));
    workspaces.apply();
    assert_eq!(seen(&workspaces), [6]);
    workspaces.light(window, Line::First, light(3));
    workspaces.closed(window);
    workspaces.apply();
    assert_eq!(seen(&workspaces), []);
    workspaces.light(window, Line::First, light(3));
    workspaces.clear();
    workspaces.apply();
    assert_eq!(seen(&workspaces), []);
}
