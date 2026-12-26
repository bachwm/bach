use super::*;
use crate::geometry::Dir;
use crate::keys::{Action, Bindings, CTRL, LOGO, SHIFT};
use crate::{Render, Settings};

const SCREEN: Rect = Rect::new(0, 0, 1000, 800);
const AREA: Rect = Rect::new(10, 10, 980, 780);

fn w(id: u64) -> WindowId {
    WindowId(id)
}

fn settings(layout: Layout) -> Settings {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = 0;
    settings.gaps_inner = 10;
    settings.gaps_outer = 10;
    settings.layout = layout;
    settings
}

fn screen(wm: &mut Wm, id: u64, x: i32) {
    wm.output_added(OutputId(id));
    wm.output_position(OutputId(id), x, 0);
    wm.output_dimensions(OutputId(id), SCREEN.width, SCREEN.height);
    wm.output_identity(OutputId(id), format!("screen {id}"));
}

fn scrolling() -> Wm {
    let mut wm = Wm::new(settings(Layout::Scrolling));
    screen(&mut wm, 1, 0);
    round(&mut wm);
    wm
}

fn round(wm: &mut Wm) -> Render {
    wm.manage();
    let render = wm.render();
    assert_eq!(wm.broken(), None);
    render
}

fn open(wm: &mut Wm, ids: impl IntoIterator<Item = u64>) {
    for id in ids {
        wm.window_opened(w(id));
        wm.window_identified(w(id), id + 100);
        round(wm);
    }
}

fn with(ids: std::ops::RangeInclusive<u64>) -> Wm {
    let mut wm = scrolling();
    open(&mut wm, ids);
    wm
}

fn act(wm: &mut Wm, action: Action) {
    wm.act(action);
    round(wm);
}

fn walks(wm: &mut Wm, dir: Dir) -> Option<WindowId> {
    act(wm, Action::Focus(dir));
    wm.focused_window()
}

fn xs(wm: &Wm) -> Vec<(u64, i32, i32)> {
    let output = wm.focused_output().unwrap();
    let number = wm.outputs[&output].shown.unwrap();
    let windows = wm.tiled_windows(number).into_iter();
    windows
        .map(|id| {
            let rect = wm.placement(id).unwrap();
            assert_eq!((rect.y, rect.height), (10, 780));
            (id.0, rect.x, rect.width)
        })
        .collect()
}

#[test]
fn columns_stand_side_by_side_at_full_height_and_the_first_two_fill_the_screen() {
    let mut wm = with(1..=1);
    assert_eq!(xs(&wm), [(1, 257, 485)]);
    open(&mut wm, 2..=2);
    assert_eq!(xs(&wm), [(1, 10, 485), (2, 505, 485)]);
    open(&mut wm, 3..=3);
    assert_eq!(xs(&wm), [(1, -485, 485), (2, 10, 485), (3, 505, 485)]);
}

#[test]
fn a_new_window_opens_right_of_the_one_with_the_focus_and_comes_into_view() {
    let mut wm = with(1..=3);
    walks(&mut wm, Dir::Left);
    open(&mut wm, 4..=4);
    let order: Vec<u64> = xs(&wm).iter().map(|(id, ..)| *id).collect();
    assert_eq!(order, [1, 2, 4, 3]);
    let four = wm.placement(w(4)).unwrap();
    assert!(four.x >= AREA.x && four.right() <= AREA.right());
}

#[test]
fn the_strip_moves_only_as_far_as_the_window_with_the_focus_and_a_piece_of_the_next_need() {
    let mut wm = with(1..=3);
    assert_eq!(walks(&mut wm, Dir::Left), Some(w(2)));
    assert_eq!(xs(&wm), [(1, -405, 485), (2, 90, 485), (3, 585, 485)]);
    assert_eq!(walks(&mut wm, Dir::Left), Some(w(1)));
    assert_eq!(xs(&wm), [(1, 10, 485), (2, 505, 485), (3, 1000, 485)]);
    assert_eq!(walks(&mut wm, Dir::Right), Some(w(2)));
    assert_eq!(xs(&wm), [(1, -70, 485), (2, 425, 485), (3, 920, 485)]);
    assert_eq!(walks(&mut wm, Dir::Right), Some(w(3)));
    assert_eq!(walks(&mut wm, Dir::Right), Some(w(3)));
    assert_eq!(xs(&wm), [(1, -485, 485), (2, 10, 485), (3, 505, 485)]);
}

#[test]
fn a_column_takes_its_neighbours_place_and_carries_its_width_along() {
    let mut wm = with(1..=3);
    act(&mut wm, Action::NextWidth);
    act(&mut wm, Action::Move(Dir::Left));
    let order: Vec<(u64, i32)> = xs(&wm).iter().map(|(id, _, wide)| (*id, *wide)).collect();
    assert_eq!(order, [(1, 485), (3, 650), (2, 485)]);
    assert_eq!(wm.focused_window(), Some(w(3)));
}

#[test]
fn a_key_takes_the_next_width_and_the_neighbours_keep_theirs() {
    let mut wm = with(1..=2);
    let wide = |wm: &Wm| xs(wm).iter().map(|(.., wide)| *wide).collect::<Vec<i32>>();
    for next in [650, 980, 319, 485] {
        act(&mut wm, Action::NextWidth);
        assert_eq!(wide(&wm), [485, next]);
    }
    act(&mut wm, Action::Resize(Dir::Right));
    assert_eq!(wide(&wm), [485, 525]);
    for next in [485, 445] {
        act(&mut wm, Action::Resize(Dir::Left));
        assert_eq!(wide(&wm), [485, next]);
    }
    for _ in 0..60 {
        act(&mut wm, Action::Resize(Dir::Right));
    }
    assert_eq!(wide(&wm), [485, 980]);
    act(&mut wm, Action::Resize(Dir::Up));
    act(&mut wm, Action::FlipSplit);
    act(&mut wm, Action::SwapMaster);
    assert_eq!(wide(&wm), [485, 980]);
}

#[test]
fn a_width_changed_by_hand_and_back_is_the_one_the_next_width_goes_on_from() {
    let mut wm = scrolling();
    wm.settings.gaps_inner = 5;
    wm.output_dimensions(OutputId(1), 1920, 1080);
    open(&mut wm, 1..=2);
    let wide = |wm: &Wm| wm.placement(w(2)).unwrap().width;
    assert_eq!(wide(&wm), 947);
    for (action, width) in [
        (Action::Resize(Dir::Right), 987),
        (Action::Resize(Dir::Left), 947),
        (Action::NextWidth, 1265),
    ] {
        act(&mut wm, action);
        assert_eq!(wide(&wm), width);
    }
}

#[test]
fn a_column_as_wide_as_the_screen_shows_nothing_of_its_neighbours() {
    let mut wm = with(1..=3);
    walks(&mut wm, Dir::Left);
    for _ in 0..60 {
        act(&mut wm, Action::Resize(Dir::Right));
    }
    assert_eq!(xs(&wm), [(1, -485, 485), (2, 10, 980), (3, 1000, 485)]);
}

#[test]
fn nothing_is_seen_beside_a_column_as_wide_as_the_screen_whatever_the_gaps_are() {
    for (inner, outer, between) in [(5, 10, 10), (5, 5, 5), (0, 0, 0), (20, 5, 20)] {
        let mut wm = scrolling();
        wm.settings.gaps_inner = inner;
        wm.settings.gaps_outer = outer;
        open(&mut wm, 1..=3);
        walks(&mut wm, Dir::Left);
        act(&mut wm, Action::NextWidth);
        act(&mut wm, Action::NextWidth);
        let rects = [1, 2, 3].map(|id| wm.placement(w(id)).unwrap());
        assert_eq!((rects[1].x, rects[1].right()), (outer, 1000 - outer));
        assert_eq!(rects[0].right(), outer - between);
        assert_eq!(rects[2].x, 1000 - outer + between);
        assert!(rects[0].right() <= 0 && rects[2].x >= 1000);
    }
}

#[test]
fn a_piece_of_a_column_as_wide_as_the_screen_is_seen_beside_the_next_also_next_to_a_side_bar() {
    let mut wm = scrolling();
    wm.settings.gaps_inner = 5;
    wm.output_free(OutputId(1), Rect::new(0, 0, 860, 600));
    open(&mut wm, 1..=3);
    walks(&mut wm, Dir::Left);
    walks(&mut wm, Dir::Left);
    act(&mut wm, Action::NextWidth);
    act(&mut wm, Action::NextWidth);
    let first = wm.placement(w(1)).unwrap();
    assert_eq!((first.x, first.right()), (10, 850));
    assert!(wm.placement(w(2)).unwrap().x >= 1000);
    walks(&mut wm, Dir::Right);
    walks(&mut wm, Dir::Right);
    assert!(wm.placement(w(1)).unwrap().right() <= 0);
    walks(&mut wm, Dir::Left);
    let [first, middle, last] = [1, 2, 3].map(|id| wm.placement(w(id)).unwrap());
    assert_eq!(middle.x - first.right(), 150);
    assert_eq!(first.right(), 10 + 70);
    assert_eq!(last.x - middle.right(), 5);
    assert!(last.x + 70 <= 850);
}

#[test]
fn a_column_that_closes_leaves_the_one_that_gets_the_focus_where_it_is_when_that_is_in_view() {
    let mut wm = with(1..=4);
    walks(&mut wm, Dir::Left);
    let before = wm.placement(w(3)).unwrap();
    walks(&mut wm, Dir::Left);
    walks(&mut wm, Dir::Right);
    let three = wm.placement(w(3)).unwrap();
    wm.window_closed(w(1));
    round(&mut wm);
    assert_eq!(wm.placement(w(3)), Some(three));
    assert!(before.width == three.width);
    wm.window_closed(w(2));
    round(&mut wm);
    assert_eq!(xs(&wm), [(3, 10, 485), (4, 505, 485)]);
}

#[test]
fn the_pointer_gives_the_focus_without_moving_the_strip_and_a_click_moves_it() {
    let mut wm = with(1..=3);
    walks(&mut wm, Dir::Left);
    let before = xs(&wm);
    points_at(&mut wm, 1);
    round(&mut wm);
    round(&mut wm);
    assert_eq!((wm.focused_window(), xs(&wm)), (Some(w(1)), before.clone()));
    goes_away_and_back(&mut wm);
    assert_eq!(xs(&wm), before);
    wm.pointer_entered(None);
    round(&mut wm);
    points_at(&mut wm, 1);
    round(&mut wm);
    assert_eq!(xs(&wm), before);
    wm.clicked(w(1));
    round(&mut wm);
    assert_eq!(xs(&wm)[0], (1, 10, 485));
}

#[test]
fn the_pointer_that_passes_over_a_floating_window_leaves_the_strip_where_it_is() {
    let mut wm = with(1..=4);
    act(&mut wm, Action::Float);
    wm.clicked(w(3));
    walks(&mut wm, Dir::Left);
    let before = xs(&wm);
    for id in [1, 4, 1, 4] {
        points_at(&mut wm, id);
        round(&mut wm);
        assert_eq!(
            (wm.focused_window(), xs(&wm)),
            (Some(w(id)), before.clone())
        );
    }
    act(&mut wm, Action::CenterWindow);
    round(&mut wm);
    assert_eq!((wm.focused_window(), xs(&wm)), (Some(w(4)), before));
}

#[test]
fn where_a_column_comes_into_view_depends_on_where_the_view_stood_before() {
    let windows: Vec<(WindowId, i32)> = (1..=5).map(|id| (w(id), DEFAULT_WIDTH)).collect();
    let strip = Strip::new(&windows, AREA, SCREEN, 10);
    let shows = |at| {
        let eye = Eye {
            at,
            ..Eye::default()
        };
        let eye = strip.followed(eye, Some(w(3)));
        strip.tiles(eye.at)[2].rect
    };
    let column = |x| Rect::new(x, 10, 485, 780);
    assert_eq!((shows(0), shows(1485)), (column(425), column(90)));
    for x in [90, 425] {
        assert_eq!(column(x).within(AREA), column(x));
    }
}

#[test]
fn a_column_seen_only_in_the_outer_gap_gets_the_focus_without_moving_the_strip() {
    let mut wm = scrolling();
    wm.settings.gaps_inner = 5;
    open(&mut wm, 1..=3);
    let before = xs(&wm);
    let (_, x, width) = before[0];
    assert!((1..10).contains(&(x + width)), "{before:?}");
    points_at(&mut wm, 1);
    round(&mut wm);
    assert_eq!((wm.focused_window(), xs(&wm)), (Some(w(1)), before));
}

fn points_at(wm: &mut Wm, id: u64) {
    wm.pointer_entered(Some(w(id)));
    wm.pointer_moved();
}

fn goes_away_and_back(wm: &mut Wm) {
    act(wm, Action::Workspace(2));
    act(wm, Action::Workspace(1));
}

#[test]
fn a_key_that_changes_a_column_the_pointer_chose_brings_it_into_view() {
    for action in [
        Action::NextWidth,
        Action::Resize(Dir::Right),
        Action::Move(Dir::Right),
    ] {
        let mut wm = with(1..=3);
        walks(&mut wm, Dir::Left);
        points_at(&mut wm, 1);
        round(&mut wm);
        act(&mut wm, action.clone());
        let one = wm.placement(w(1)).unwrap();
        assert!(one.x >= AREA.x && one.right() <= AREA.right(), "{action:?}");
    }
}

fn two_screens() -> Wm {
    let mut wm = scrolling();
    screen(&mut wm, 2, 1000);
    round(&mut wm);
    open(&mut wm, 1..=3);
    act(&mut wm, Action::Workspace(2));
    open(&mut wm, 4..=6);
    act(&mut wm, Action::Workspace(1));
    wm
}

#[test]
fn only_at_the_end_of_the_strip_the_focus_goes_on_to_the_next_monitor() {
    let mut wm = two_screens();
    assert_eq!(wm.focused_window(), Some(w(3)));
    act(&mut wm, Action::Focus(Dir::Left));
    act(&mut wm, Action::Focus(Dir::Left));
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.extend(walks(&mut wm, Dir::Right));
    }
    assert_eq!(seen, [w(2), w(3), w(6)]);
    let mut back = Vec::new();
    for _ in 0..3 {
        back.extend(walks(&mut wm, Dir::Left));
    }
    assert_eq!(back, [w(5), w(4), w(3)]);
}

#[test]
fn only_at_the_end_of_the_strip_a_column_goes_on_to_the_next_monitor() {
    let mut wm = two_screens();
    walks(&mut wm, Dir::Left);
    act(&mut wm, Action::Move(Dir::Right));
    assert_eq!(wm.tiled_windows(1), [w(1), w(3), w(2)]);
    act(&mut wm, Action::Move(Dir::Right));
    assert_eq!(wm.tiled_windows(1), [w(1), w(3)]);
    assert_eq!(wm.tiled_windows(2), [w(2), w(4), w(5), w(6)]);
    assert_eq!(wm.focused_window(), Some(w(2)));
    assert_eq!(wm.placement(w(2)), Some(Rect::new(1010, 10, 485, 780)));
    act(&mut wm, Action::Move(Dir::Left));
    assert_eq!(wm.tiled_windows(1), [w(1), w(3), w(2)]);
    act(&mut wm, Action::Move(Dir::Right));
    act(&mut wm, Action::Move(Dir::Right));
    assert_eq!(wm.tiled_windows(2), [w(4), w(2), w(5), w(6)]);
}

#[test]
fn columns_are_kept_on_their_screen_and_say_so_once() {
    let mut wm = scrolling();
    wm.window_opened(w(1));
    let kept = |wm: &mut Wm| round(wm).kept;
    assert_eq!(kept(&mut wm), [(w(1), Some(OutputId(1)))]);
    assert_eq!(kept(&mut wm), []);
    wm.act(Action::Layout(Layout::Dwindle));
    assert_eq!(kept(&mut wm), [(w(1), None)]);
    wm.act(Action::Layout(Layout::Scrolling));
    assert_eq!(kept(&mut wm), [(w(1), Some(OutputId(1)))]);
    wm.act(Action::Fullscreen);
    assert_eq!(kept(&mut wm), []);
    wm.act(Action::Fullscreen);
    wm.act(Action::Float);
    assert_eq!(kept(&mut wm), [(w(1), None)]);
}

#[test]
fn the_layout_changes_for_one_workspace_and_keeps_the_order_of_its_windows() {
    let mut wm = Wm::new(settings(Layout::Dwindle));
    screen(&mut wm, 1, 0);
    round(&mut wm);
    open(&mut wm, 1..=3);
    let order = wm.tiled_windows(1);
    act(&mut wm, Action::Layout(Layout::Scrolling));
    assert_eq!(wm.tiled_windows(1), order);
    assert_eq!(xs(&wm).len(), 3);
    act(&mut wm, Action::Workspace(2));
    assert_eq!(wm.layout_of(2), Layout::Dwindle);
    act(&mut wm, Action::Workspace(1));
    act(&mut wm, Action::Layout(Layout::Dwindle));
    assert_eq!(wm.tiled_windows(1), order);
    let three = wm.placement(w(3)).unwrap();
    assert!(three.within(AREA) == three);
}

#[test]
fn a_workspace_starts_with_the_layout_the_settings_give_it() {
    let mut settings = settings(Layout::Dwindle);
    settings.layouts = [(1, Layout::Scrolling), (3, Layout::Master)].into();
    let mut wm = Wm::new(settings);
    screen(&mut wm, 1, 0);
    round(&mut wm);
    let layouts = [1, 2, 3].map(|number| wm.layout_of(number));
    let given = [Layout::Scrolling, Layout::Dwindle, Layout::Master];
    assert_eq!(layouts, given);
    act(&mut wm, Action::Layout(Layout::Master));
    assert_eq!(wm.layout_of(1), Layout::Master);
}

#[test]
fn a_restart_finds_the_widths_and_the_place_of_the_strip_again() {
    let mut wm = with(1..=4);
    act(&mut wm, Action::Layout(Layout::Scrolling));
    act(&mut wm, Action::NextWidth);
    walks(&mut wm, Dir::Left);
    walks(&mut wm, Dir::Left);
    points_at(&mut wm, 1);
    round(&mut wm);
    let note = wm.note();
    let mut next = Wm::new(settings(Layout::Dwindle));
    screen(&mut next, 1, 0);
    for id in 1..=4 {
        next.window_opened(w(id + 50));
        next.window_identified(w(id + 50), id + 100);
    }
    next.note_read(&note);
    round(&mut next);
    round(&mut next);
    let stands = |wm: &Wm, by: u64| -> Vec<Option<Rect>> {
        (1..=4).map(|id| wm.placement(w(id + by))).collect()
    };
    assert_eq!(stands(&next, 50), stands(&wm, 0));
    assert_eq!(next.focused_window(), Some(w(51)));
}

#[test]
fn a_fullscreen_or_maximized_column_covers_the_strip_and_goes_back_to_its_place() {
    let mut wm = with(1..=3);
    walks(&mut wm, Dir::Left);
    let before = xs(&wm);
    for (action, over) in [(Action::Fullscreen, SCREEN), (Action::Maximize, AREA)] {
        act(&mut wm, action.clone());
        assert_eq!(wm.placement(w(2)), Some(over));
        act(&mut wm, Action::NextWidth);
        act(&mut wm, action);
        assert_eq!(xs(&wm), before);
    }
}

#[test]
fn a_column_is_dropped_on_the_half_of_the_column_the_pointer_is_on() {
    let strip = Strip::new(&[(w(1), 500_000), (w(2), 500_000)], AREA, SCREEN, 10);
    let dropped = |x| strip.dropped(0, None, (x, 400));
    assert_eq!(dropped(20), Some((w(1), Side::Before)));
    assert_eq!(dropped(480), Some((w(1), Side::After)));
    assert_eq!(dropped(520), Some((w(2), Side::Before)));
    assert_eq!(dropped(980), Some((w(2), Side::After)));
}

#[test]
fn the_view_stays_within_the_strip_whatever_the_numbers_are() {
    let far = |at| Eye {
        at,
        on: Some((w(1), i32::MIN)),
        ..Eye::default()
    };
    for area in [AREA, Rect::new(0, 0, 1, 1), Rect::new(0, 0, i32::MAX, 5)] {
        for gap in [-5, 0, 10, i32::MAX] {
            let windows: Vec<(WindowId, i32)> =
                (1..=5).map(|id| (w(id), i32::MAX / 6 * 5)).collect();
            let strip = Strip::new(&windows, area, SCREEN, gap);
            for at in [i32::MIN, 0, i32::MAX] {
                let eye = strip.followed(far(at), Some(w(5)));
                assert!(eye.at >= 0);
                assert_eq!(strip.followed(eye, Some(w(5))), eye);
                assert!(strip.tiles(eye.at).iter().all(|tile| tile.rect.width > 0));
            }
        }
    }
}

#[test]
fn the_keys_for_the_strip_are_mod_w_alone_with_shift_and_with_ctrl() {
    let bindings = Bindings::i3(LOGO, vec!["kitty".to_string()]);
    let action = |modifiers| {
        let mut keys = bindings.keys().map(|(_, _, key)| key);
        let key = keys.find(|key| key.keysym == u32::from(b'w') && key.modifiers == modifiers);
        key.and_then(crate::keys::tests::named)
    };
    assert_eq!(action(LOGO), Some(Action::Layout(Layout::Scrolling)));
    assert_eq!(action(LOGO | SHIFT), Some(Action::NextWidth));
    assert_eq!(action(LOGO | CTRL), Some(Action::CenterWindow));
}

#[test]
fn a_window_called_by_its_number_comes_into_view_from_anywhere() {
    let mut wm = with(1..=4);
    act(&mut wm, Action::FocusWindow(101));
    assert_eq!(wm.focused_window(), Some(w(1)));
    assert_eq!(xs(&wm)[0], (1, 10, 485));
    act(&mut wm, Action::Focus(Dir::Right));
    let rested = xs(&wm);
    points_at(&mut wm, 3);
    round(&mut wm);
    assert_eq!((wm.focused_window(), xs(&wm)), (Some(w(3)), rested.clone()));
    act(&mut wm, Action::FocusWindow(103));
    assert_ne!(xs(&wm), rested);
    let three = wm.placement(w(3)).unwrap();
    assert!(three.x >= AREA.x && three.right() <= AREA.right());
    act(&mut wm, Action::Workspace(2));
    act(&mut wm, Action::FocusWindow(100));
    assert_eq!(wm.focused_window(), None);
    act(&mut wm, Action::FocusWindow(104));
    assert_eq!(wm.focused_window(), Some(w(4)));
}

#[test]
fn a_strip_shorter_than_the_screen_stands_in_the_middle_of_it() {
    let mut wm = with(1..=1);
    for (x, width) in [(175, 650), (10, 980), (340, 319), (257, 485)] {
        act(&mut wm, Action::NextWidth);
        assert_eq!(xs(&wm), [(1, x, width)]);
    }
    open(&mut wm, 2..=2);
    for _ in 0..3 {
        act(&mut wm, Action::NextWidth);
    }
    assert_eq!(xs(&wm), [(1, 93, 485), (2, 588, 319)]);
    walks(&mut wm, Dir::Left);
    assert_eq!(xs(&wm), [(1, 93, 485), (2, 588, 319)]);
    open(&mut wm, 3..=3);
    assert_eq!(xs(&wm)[1], (3, 425, 485));
    wm.window_closed(w(3));
    wm.window_closed(w(2));
    round(&mut wm);
    assert_eq!(xs(&wm), [(1, 257, 485)]);
}

#[test]
fn a_key_puts_the_column_with_the_focus_into_the_middle_until_another_gets_it() {
    for id in 1..=4 {
        let mut wm = with(1..=4);
        act(&mut wm, Action::FocusWindow(100 + id));
        let rested = xs(&wm);
        act(&mut wm, Action::CenterWindow);
        let at = usize::try_from(id).unwrap() - 1;
        assert_eq!(xs(&wm)[at], (id, 257, 485));
        assert_eq!(xs(&wm)[3].1 - xs(&wm)[0].1, 3 * 495);
        round(&mut wm);
        goes_away_and_back(&mut wm);
        assert_eq!(xs(&wm)[at], (id, 257, 485));
        act(&mut wm, Action::NextWidth);
        assert_eq!(xs(&wm)[at], (id, 175, 650));
        for _ in 0..3 {
            act(&mut wm, Action::NextWidth);
        }
        act(&mut wm, Action::CenterWindow);
        if id == 1 || id == 4 {
            assert_eq!(xs(&wm), rested);
        }
        act(&mut wm, Action::CenterWindow);
        assert_eq!(xs(&wm)[at], (id, 257, 485));
        let aside = if id == 4 { Dir::Left } else { Dir::Right };
        walks(&mut wm, aside);
        let (first, last) = (xs(&wm)[0], xs(&wm)[3]);
        assert!(first.1 <= AREA.x && last.1 + last.2 >= AREA.right());
        assert_ne!(xs(&wm)[at].1, 257);
    }
}

#[test]
fn a_column_in_the_middle_takes_the_middle_along_when_it_changes_places() {
    let mut wm = with(1..=3);
    act(&mut wm, Action::CenterWindow);
    act(&mut wm, Action::Move(Dir::Left));
    assert_eq!(xs(&wm), [(1, -238, 485), (3, 257, 485), (2, 752, 485)]);
}

#[test]
fn the_pointer_leaves_a_strip_with_a_column_in_the_middle_where_it_is() {
    let mut wm = with(1..=3);
    walks(&mut wm, Dir::Left);
    walks(&mut wm, Dir::Left);
    act(&mut wm, Action::CenterWindow);
    let before = xs(&wm);
    assert_eq!(before, [(1, 257, 485), (2, 752, 485), (3, 1247, 485)]);
    for id in [2, 1, 2] {
        points_at(&mut wm, id);
        round(&mut wm);
        round(&mut wm);
        let stands = (wm.focused_window(), xs(&wm));
        assert_eq!(stands, (Some(w(id)), before.clone()));
    }
    wm.clicked(w(2));
    round(&mut wm);
    assert_eq!(xs(&wm), [(1, -70, 485), (2, 425, 485), (3, 920, 485)]);
}

#[test]
fn only_a_column_that_is_seen_on_its_strip_goes_into_the_middle() {
    let mut wm = with(1..=3);
    let before = xs(&wm);
    for action in [
        Action::Fullscreen,
        Action::Maximize,
        Action::Float,
        Action::Layout(Layout::Dwindle),
    ] {
        let back = match action {
            Action::Layout(_) => Action::Layout(Layout::Scrolling),
            _ => action.clone(),
        };
        act(&mut wm, action);
        act(&mut wm, Action::CenterWindow);
        act(&mut wm, back);
        assert_eq!(xs(&wm), before);
    }
}

#[test]
fn a_restart_finds_the_column_in_the_middle_again() {
    let mut wm = with(1..=3);
    act(&mut wm, Action::CenterWindow);
    let note = wm.note();
    let mut next = scrolling();
    for id in 1..=3 {
        next.window_opened(w(id));
        next.window_identified(w(id), id + 100);
    }
    next.note_read(&note);
    round(&mut next);
    round(&mut next);
    assert_eq!(xs(&next)[2], (3, 257, 485));
    assert_eq!(xs(&next), xs(&wm));
}
