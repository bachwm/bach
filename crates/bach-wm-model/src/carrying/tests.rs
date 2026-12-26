use super::*;
use crate::Stage;
use crate::keys::{Act, Action, Drag};
use crate::tests::{add_output, o, open, round, w, wm};
use crate::{Manage, Render};

const SHARE: f64 = 0.28;

fn full(layout: Layout) -> Wm {
    let mut wm = wm();
    open(&mut wm, 1);
    wm.act(Action::Workspace(2));
    wm.act(Action::Layout(layout));
    for id in [2, 3] {
        open(&mut wm, id);
    }
    wm.act(Action::Workspace(1));
    wm.act(Action::Overview);
    round(&mut wm);
    wm
}

fn on_card(wm: &Wm, number: u32, (x, y): (i32, i32)) -> (i32, i32) {
    let output = wm.workspaces.get(&number).and_then(|one| one.output);
    let spare = wm.on_a_spare(number);
    let output = output.or(spare).unwrap();
    let screen = wm.outputs[&output].rect;
    let cards = wm.cards_on(output, &wm.outputs[&output], 0.0);
    let (_, card) = cards.into_iter().find(|(one, _)| *one == number).unwrap();
    let along = |at: i32| (f64::from(at) * SHARE).round() as i32;
    (screen.x + card.x + along(x), screen.y + card.y + along(y))
}

fn takes(wm: &mut Wm, at: (i32, i32)) {
    let buttons = wm.settings().bindings.buttons();
    let pick = buttons.iter().position(|one| one.drag == Drag::Pick);
    wm.button_pressed(pick.unwrap());
    round(wm);
    wm.drag_at(at.0, at.1);
    wm.drag_moved(0, 0);
}

fn carries(wm: &mut Wm, from: (i32, i32), to: (i32, i32)) -> (Manage, Render) {
    wm.drag_at(to.0, to.1);
    wm.drag_moved(to.0 - from.0, to.1 - from.1);
    round(wm)
}

fn lets_go(wm: &mut Wm) -> (Manage, Render) {
    wm.drag_released();
    round(wm)
}

fn first(wm: &mut Wm) -> (i32, i32) {
    let from = on_card(wm, 1, (500, 500));
    takes(wm, from);
    from
}

fn marked(render: &Render) -> Option<Rect> {
    let mark = render.marks.last().and_then(|(_, mark)| *mark);
    mark.map(|mark| mark.rect)
}

fn held_at(wm: &Wm, number: u32, to: (i32, i32), grip: i32) -> (i32, i32) {
    let card = wm.overview.cards[&number];
    let screen = wm.outputs[&o(1)].rect;
    off(seen_through(card, screen, to), (grip, grip))
}

fn apart((x, y): (i32, i32), other: (i32, i32)) -> i32 {
    (x - other.0).abs().max((y - other.1).abs())
}

fn near(one: Rect, other: Rect) -> bool {
    let apart = |a: i32, b: i32| (a - b).abs() <= 4;
    let edges = apart(one.x, other.x) && apart(one.y, other.y);
    edges && apart(one.right(), other.right()) && apart(one.bottom(), other.bottom())
}

#[test]
fn a_window_follows_the_hand_over_the_cards_and_tiles_where_it_is_let_go() {
    let mut wm = full(Layout::Dwindle);
    let stood = wm.spots();
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (1700, 300));
    let (manage, render) = carries(&mut wm, from, to);
    assert!(manage.sizes.is_empty() && manage.focus.is_none());
    let (id, x, y) = render.positions[0];
    assert_eq!((render.positions.len(), id), (1, w(1)));
    assert!(apart((x, y), held_at(&wm, 2, to, 490)) <= 4, "{x} {y}");
    assert_eq!(render.window_workspaces, [(w(1), Some(2))]);
    assert_eq!(render.kept, [(w(1), Some(o(1)))]);
    assert_eq!(wm.stack_sent.last(), Some(&w(1)));
    assert_eq!(render.opacities.len(), 1);
    let right = stood[&w(3)].rect.unwrap();
    let half = Rect::new(right.x, right.y, right.width, right.height / 2);
    assert!(near(marked(&render).unwrap(), half), "{:?}", render.marks);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    let (manage, render) = lets_go(&mut wm);
    assert_eq!(manage.drag, [false]);
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert_eq!(render.marks, [(w(1), None)]);
    assert_eq!(render.kept, [(w(1), None)]);
    assert_eq!(wm.tiled_windows(2), [w(2), w(1), w(3)]);
    assert!(near(wm.placement(w(1)).unwrap(), half));
    assert_eq!(wm.shown_workspace(o(1)), Some(2));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(wm.is_open());
}

#[test]
fn a_window_is_put_into_a_row_between_two_others() {
    let mut wm = full(Layout::Scrolling);
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (900, 500));
    let (_, render) = carries(&mut wm, from, to);
    let mark = marked(&render).unwrap();
    assert!(mark.width < 60 && mark.height > 900);
    let spots = wm.spots();
    let [left, right] = [w(2), w(3)].map(|id| spots[&id].rect.unwrap());
    let (middle, _) = mark.centre();
    assert!(left.right() <= middle && middle <= right.x);
    lets_go(&mut wm);
    assert_eq!(wm.tiled_windows(2), [w(2), w(1), w(3)]);
}

#[test]
fn a_window_over_the_big_one_of_the_master_layout_takes_its_place() {
    let mut wm = full(Layout::Master);
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (300, 900));
    let (_, render) = carries(&mut wm, from, to);
    let master = wm.spots()[&w(2)].rect.unwrap();
    assert!(near(marked(&render).unwrap(), master));
    lets_go(&mut wm);
    assert_eq!(wm.tiled_windows(2), [w(1), w(2), w(3)]);
}

#[test]
fn a_window_let_go_over_the_empty_card_gets_a_workspace_of_its_own() {
    for outer in [None, Some(0), Some(80)] {
        for layout in [Layout::Dwindle, Layout::Master] {
            let mut wm = full(Layout::Dwindle);
            let mut settings = wm.settings().clone();
            settings.gaps_outer = outer.unwrap_or(settings.gaps_outer);
            settings.layout = layout;
            wm.settings_changed(settings);
            wm.act(Action::Workspace(2));
            round(&mut wm);
            let from = on_card(&wm, 2, (1500, 500));
            takes(&mut wm, from);
            let to = on_card(&wm, 3, (1000, 500));
            let (_, render) = carries(&mut wm, from, to);
            assert_eq!(render.window_workspaces, [(w(3), Some(3))]);
            let mark = marked(&render).unwrap();
            lets_go(&mut wm);
            assert_eq!(wm.tiled_windows(3), [w(3)]);
            assert!(near(wm.placement(w(3)).unwrap(), mark), "{mark:?}");
            assert_eq!(wm.spares()[&o(1)], 4);
        }
    }
}

#[test]
fn what_is_put_back_or_let_go_over_its_own_place_stays_as_it_was() {
    let mut wm = full(Layout::Dwindle);
    let from = first(&mut wm);
    let (_, render) = carries(&mut wm, from, (from.0 + 20, from.1));
    assert!(near(marked(&render).unwrap(), wm.placement(w(1)).unwrap()));
    lets_go(&mut wm);
    assert_eq!((wm.tiled_windows(1), wm.is_open()), (vec![w(1)], true));
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (1700, 300));
    carries(&mut wm, from, to);
    assert!(wm.act(Act::OverviewBack).is_empty() && wm.is_open());
    let (_, render) = round(&mut wm);
    assert_eq!(render.marks, [(w(1), None)]);
    assert_eq!(render.window_workspaces, [(w(1), Some(1))]);
    assert_eq!(carries(&mut wm, from, to).1.positions, []);
    lets_go(&mut wm);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
    let from = first(&mut wm);
    carries(&mut wm, from, to);
    wm.act(Action::Overview);
    let (_, render) = round(&mut wm);
    assert_eq!(
        render.positions,
        [(w(1), 0, 0)].map(|(id, _, _)| {
            let rect = wm.placement(id).unwrap();
            (id, rect.x, rect.y)
        })
    );
    lets_go(&mut wm);
    assert_eq!(wm.window_workspace(w(1)), Some(1));
}

#[test]
fn a_floating_window_stands_where_the_hand_leaves_it() {
    let mut wm = full(Layout::Dwindle);
    wm.act(Action::Float);
    round(&mut wm);
    let stood = wm.placement(w(1)).unwrap();
    let start = (stood.x + 100, stood.y + 100);
    let from = on_card(&wm, 1, start);
    takes(&mut wm, from);
    let to = on_card(&wm, 2, (600, 500));
    let (_, render) = carries(&mut wm, from, to);
    assert_eq!(render.marks, []);
    let held = held_at(&wm, 2, to, 100);
    lets_go(&mut wm);
    let stands = wm.placement(w(1)).unwrap();
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert!(apart((stands.x, stands.y), held) <= 4, "{stands:?}");
    assert_eq!(stands.width, stood.width);
}

#[test]
fn a_window_goes_to_a_workspace_of_another_screen() {
    let mut wm = full(Layout::Dwindle);
    add_output(&mut wm, 2, Rect::new(1920, 0, 1280, 800));
    round(&mut wm);
    let there = wm.shown_workspace(o(2)).unwrap();
    let from = first(&mut wm);
    let to = on_card(&wm, there, (600, 400));
    let (_, render) = carries(&mut wm, from, to);
    assert_eq!(render.kept, [(w(1), Some(o(2)))]);
    let (_, x, y) = render.positions[0];
    assert!((x - 2030).abs() <= 4 && (y + 90).abs() <= 4, "{x} {y}");
    let (manage, _) = lets_go(&mut wm);
    assert_eq!(wm.window_workspace(w(1)), Some(there));
    assert_eq!(manage.sizes.len(), 1);
    assert_eq!(wm.focused_output(), Some(o(2)));
}

#[test]
fn a_long_column_goes_along_so_that_the_hand_reaches_every_card() {
    let mut wm = wm();
    for number in 1..=9 {
        wm.act(Action::Workspace(number));
        open(&mut wm, u64::from(number));
    }
    wm.act(Action::Workspace(5));
    wm.act(Action::Overview);
    round(&mut wm);
    let from = on_card(&wm, 5, (500, 500));
    for (y, number) in [(1070, 10), (10, 1)] {
        takes(&mut wm, from);
        let (_, render) = carries(&mut wm, from, (from.0, from.1 + 9));
        let (_, card) = render.cards[0];
        carries(&mut wm, from, (from.0, from.1 + 12));
        let (_, render) = carries(&mut wm, from, (from.0, y));
        assert_ne!(render.cards[0].1.y, card.y);
        assert!(render.cards_run.is_empty());
        assert_eq!(wm.aim().unwrap().number, number);
        wm.act(Act::OverviewBack);
        let (_, render) = lets_go(&mut wm);
        assert_eq!(render.cards_run.len(), 1);
    }
}

#[test]
fn a_window_that_closes_in_the_hand_leaves_nothing_to_let_go() {
    let mut wm = full(Layout::Dwindle);
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (1700, 300));
    carries(&mut wm, from, to);
    wm.window_closed(w(1));
    let (_, render) = round(&mut wm);
    assert_eq!(render.marks, []);
    lets_go(&mut wm);
    assert_eq!(wm.tiled_windows(2), [w(2), w(3)]);
    let from = on_card(&wm, 2, (300, 500));
    takes(&mut wm, from);
    let to = on_card(&wm, 2, (1700, 900));
    let (_, render) = carries(&mut wm, from, to);
    assert!(marked(&render).is_some());
}

#[test]
fn lifting_a_window_ends_the_search_and_shows_where_it_goes_on_the_card() {
    let mut wm = full(Layout::Dwindle);
    let letter = crate::finding::Typed::Letter {
        typed: 'x',
        latin: None,
    };
    wm.typed(letter, Default::default);
    round(&mut wm);
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (1700, 300));
    carries(&mut wm, from, to);
    assert_eq!(wm.finding().unwrap().text, "");
    let tags = wm.tags().unwrap();
    let here: Vec<u32> = tags
        .cards
        .iter()
        .filter(|tag| tag.here)
        .map(|tag| tag.number)
        .collect();
    assert_eq!(here, [2]);
    assert!(!tags.windows.iter().any(|tag| tag.here));
}

#[test]
fn a_fullscreen_window_becomes_a_tile_where_it_is_let_go() {
    let mut wm = full(Layout::Dwindle);
    wm.act(Action::Fullscreen);
    round(&mut wm);
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (1700, 900));
    carries(&mut wm, from, to);
    lets_go(&mut wm);
    assert!(!wm.is_fullscreen(w(1)));
    assert_eq!(wm.tiled_windows(2), [w(2), w(3), w(1)]);
}

#[test]
fn a_window_let_go_over_a_fullscreen_one_is_seen_and_that_one_becomes_a_tile() {
    let mut wm = full(Layout::Dwindle);
    wm.act(Action::Overview);
    wm.act(Action::Workspace(2));
    wm.act(Action::Fullscreen);
    wm.act(Action::Workspace(1));
    wm.act(Action::Overview);
    round(&mut wm);
    let covering = [w(2), w(3)].into_iter().find(|id| wm.is_fullscreen(*id));
    let from = first(&mut wm);
    let to = on_card(&wm, 2, (1700, 500));
    let (_, render) = carries(&mut wm, from, to);
    let mark = marked(&render).unwrap();
    lets_go(&mut wm);
    assert!(covering.is_some_and(|id| !wm.is_fullscreen(id)));
    assert_eq!(wm.window_workspace(w(1)), Some(2));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert!(near(wm.placement(w(1)).unwrap(), mark), "{mark:?}");
}

#[test]
fn the_mark_is_where_the_window_stands_once_it_is_let_go() {
    for layout in [Layout::Dwindle, Layout::Master] {
        for from in [(400, 300), (1400, 200), (1400, 900)] {
            for to in [
                (200, 300),
                (700, 900),
                (1200, 100),
                (1200, 800),
                (1800, 1000),
            ] {
                for count in [1, 2, 3] {
                    let mut wm = wm();
                    wm.act(Action::Layout(layout));
                    for id in 1..=count {
                        open(&mut wm, id);
                    }
                    wm.act(Action::Overview);
                    round(&mut wm);
                    let start = on_card(&wm, 1, from);
                    let end = on_card(&wm, 1, to);
                    takes(&mut wm, start);
                    let (_, render) = carries(&mut wm, start, end);
                    let (id, mark) = render.marks.last().unwrap();
                    let mark = mark.unwrap().rect;
                    lets_go(&mut wm);
                    let stands = wm.placement(*id).unwrap();
                    assert!(near(stands, mark), "{layout:?} {from:?} {to:?} {mark:?}");
                }
            }
        }
    }
}

#[test]
fn a_floating_window_that_covers_its_screen_becomes_a_tile() {
    for covers in [Action::Fullscreen, Action::Maximize] {
        let mut wm = full(Layout::Dwindle);
        wm.act(Action::Float);
        wm.act(covers);
        round(&mut wm);
        let from = first(&mut wm);
        let to = on_card(&wm, 2, (1700, 900));
        let (_, render) = carries(&mut wm, from, to);
        let mark = marked(&render).unwrap();
        lets_go(&mut wm);
        assert!(!wm.is_floating(w(1)) && !wm.covers(w(1)));
        assert_eq!(wm.tiled_windows(2), [w(2), w(3), w(1)]);
        assert!(near(wm.placement(w(1)).unwrap(), mark));
    }
}

#[test]
fn a_window_that_covers_its_screen_keeps_that_over_its_own_card() {
    let mut wm = full(Layout::Dwindle);
    wm.act(Action::Workspace(2));
    wm.act(Action::Fullscreen);
    round(&mut wm);
    let id = wm.focused_window().unwrap();
    let from = on_card(&wm, 2, (1700, 500));
    takes(&mut wm, from);
    let to = on_card(&wm, 2, (200, 500));
    let (_, render) = carries(&mut wm, from, to);
    assert_eq!(marked(&render), Some(wm.outputs[&o(1)].rect));
    lets_go(&mut wm);
    assert!(wm.is_fullscreen(id) && wm.focused_window() == Some(id));
}

#[test]
fn the_goal_has_the_white_frame_until_the_window_is_let_go_or_put_back() {
    for layout in [Layout::Dwindle, Layout::Master, Layout::Scrolling] {
        for back in [false, true] {
            let mut wm = full(layout);
            let before = wm.overview.looks.clone();
            let from = first(&mut wm);
            let to = on_card(&wm, 2, (1700, 300));
            carries(&mut wm, from, to);
            let framed = |wm: &Wm| {
                let looks = wm.overview.looks.iter();
                let white =
                    looks.filter(|(_, look)| look.frame > 0 && look.color == Stage::DARK.in_view);
                white.map(|(number, _)| *number).collect::<Vec<u32>>()
            };
            assert_eq!(framed(&wm), [2]);
            if back {
                wm.act(Act::OverviewBack);
            }
            lets_go(&mut wm);
            if back {
                assert_eq!(wm.overview.looks, before);
            } else if layout != Layout::Scrolling {
                assert_eq!(framed(&wm), []);
            }
        }
    }
}
