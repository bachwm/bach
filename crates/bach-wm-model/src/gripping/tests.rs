use crate::geometry::{Dir, Rect};
use crate::keys::{Action, Drag};
use crate::{Layout, OutputId, Settings, WindowId, Wm};

fn w(id: u64) -> WindowId {
    WindowId(id)
}

fn round(wm: &mut Wm) {
    for (id, width, height) in wm.manage().sizes {
        wm.window_dimensions(id, width, height);
    }
    wm.render();
    assert_eq!(wm.broken(), None);
}

fn act(wm: &mut Wm, action: Action) {
    wm.act(action);
    round(wm);
}

fn open(wm: &mut Wm, id: u64) {
    wm.window_opened(w(id));
    wm.window_identified(w(id), id + 100);
    round(wm);
}

fn spaced(layout: Layout, windows: u64, (gap, border): (i32, u32)) -> Wm {
    let mut settings = Settings::i3(vec!["kitty".to_string()]);
    settings.look.border.width = border;
    settings.gaps_outer = 0;
    settings.gaps_inner = gap;
    settings.layout = layout;
    let mut wm = Wm::new(settings);
    let output = OutputId(1);
    wm.output_added(output);
    wm.output_position(output, 0, 0);
    wm.output_dimensions(output, 1000, 800);
    round(&mut wm);
    for id in 1..=windows {
        open(&mut wm, id);
    }
    wm
}

fn with(layout: Layout, windows: u64) -> Wm {
    spaced(layout, windows, (0, 0))
}

fn grab(wm: &mut Wm, id: u64, (x, y): (i32, i32)) {
    wm.pointer_entered(Some(w(id)));
    wm.pointer_moved();
    wm.drag_wanted(Drag::Resize);
    round(wm);
    wm.pointer_entered(None);
    wm.drag_at(x, y);
    round(wm);
}

fn pull(wm: &mut Wm, (x, y): (i32, i32), (dx, dy): (i32, i32)) {
    wm.drag_at(x + dx, y + dy);
    wm.drag_moved(dx, dy);
    round(wm);
}

fn all(wm: &Wm) -> Vec<[i32; 4]> {
    let rects = (1..).map_while(|id| wm.placement(w(id)));
    rects.map(|at| [at.x, at.y, at.width, at.height]).collect()
}

#[test]
fn in_dwindle_the_nearest_edges_follow_the_hand_and_the_neighbours_give_the_room() {
    let start = [[0, 0, 500, 800], [500, 0, 500, 400], [500, 400, 500, 400]];
    let cases = [
        (1, (400, 700), 400),
        (1, (50, 50), 400),
        (2, (510, 390), 420),
        (2, (990, 10), 420),
        (3, (990, 790), 420),
    ];
    for (id, from, high) in cases {
        let rest = 800 - high;
        let wanted = [
            [0, 0, 470, 800],
            [470, 0, 530, high],
            [470, high, 530, rest],
        ];
        let mut wm = with(Layout::Dwindle, 3);
        assert_eq!(all(&wm), start);
        grab(&mut wm, id, from);
        assert_eq!(all(&wm), start);
        pull(&mut wm, from, (100, -100));
        pull(&mut wm, from, (-30, 20));
        assert_eq!(all(&wm), wanted, "{id} {from:?}");
        assert!(!wm.is_floating(w(id)));
        wm.drag_released();
        round(&mut wm);
        assert_eq!(all(&wm), wanted);
        assert_eq!(wm.focused_window(), Some(w(id)));
    }
}

#[test]
fn a_hand_that_comes_back_leaves_everything_as_it_was() {
    for layout in [Layout::Dwindle, Layout::Master, Layout::Scrolling] {
        let mut wm = with(layout, 3);
        grab(&mut wm, 2, (510, 390));
        let before = all(&wm);
        for by in [(-2000, -2000), (2000, 2000), (0, 0)] {
            pull(&mut wm, (510, 390), by);
        }
        assert_eq!(all(&wm), before);
    }
}

#[test]
fn a_split_keeps_its_direction_when_its_area_becomes_higher_than_wide() {
    let mut wm = with(Layout::Dwindle, 4);
    let [.., third, fourth] = all(&wm)[..] else {
        panic!("four windows")
    };
    assert_eq!(
        [third, fourth],
        [[500, 400, 250, 400], [750, 400, 250, 400]]
    );
    grab(&mut wm, 1, (400, 700));
    pull(&mut wm, (400, 700), (200, 0));
    let narrow = [
        [700, 0, 300, 400],
        [700, 400, 150, 400],
        [850, 400, 150, 400],
    ];
    assert_eq!(all(&wm)[1..], narrow);
    pull(&mut wm, (400, 700), (0, 0));
    assert_eq!(all(&wm)[2..], [third, fourth]);
}

#[test]
fn an_edge_stands_right_at_the_hand_on_a_wide_screen() {
    let mut wm = with(Layout::Dwindle, 2);
    wm.output_dimensions(OutputId(1), 5120, 1440);
    round(&mut wm);
    grab(&mut wm, 1, (2000, 700));
    for by in [1, 2, 3, 7, 401, -1, -3, -950] {
        pull(&mut wm, (2000, 700), (by, 0));
        assert_eq!(all(&wm)[1][0], 2560 + by);
    }
}

#[test]
fn in_master_only_the_line_beside_the_big_window_moves() {
    for (id, from) in [(1, (100, 100)), (2, (900, 100)), (3, (510, 790))] {
        let mut wm = with(Layout::Master, 3);
        grab(&mut wm, id, from);
        pull(&mut wm, from, (-100, 60));
        let wanted = [[0, 0, 400, 800], [400, 0, 600, 400], [400, 400, 600, 400]];
        assert_eq!(all(&wm), wanted);
    }
}

#[test]
fn in_a_row_only_the_held_window_changes_and_its_other_edge_stands_still() {
    let mut wm = with(Layout::Scrolling, 3);
    let before = all(&wm);
    assert_eq!(before[1..], [[0, 0, 500, 800], [500, 0, 500, 800]]);
    grab(&mut wm, 2, (400, 10));
    assert_eq!(all(&wm), before);
    pull(&mut wm, (400, 10), (200, 90));
    let wider = [[-500, 0, 500, 800], [0, 0, 700, 800], [700, 0, 500, 800]];
    assert_eq!(all(&wm), wider);
    pull(&mut wm, (400, 10), (-200, 0));
    let narrower = [[-500, 0, 500, 800], [0, 0, 300, 800], [300, 0, 500, 800]];
    assert_eq!(all(&wm), narrower);
    wm.drag_released();
    round(&mut wm);
    let rests = [[-300, 0, 500, 800], [200, 0, 300, 800], [500, 0, 500, 800]];
    assert_eq!(all(&wm), rests);

    let mut wm = with(Layout::Scrolling, 3);
    grab(&mut wm, 2, (100, 10));
    pull(&mut wm, (100, 10), (-100, 0));
    let wider = [[-600, 0, 500, 800], [-100, 0, 600, 800], [500, 0, 500, 800]];
    assert_eq!(all(&wm), wider);
}

#[test]
fn an_edge_of_a_row_that_is_out_of_sight_is_never_taken() {
    let mut wm = with(Layout::Scrolling, 3);
    act(&mut wm, Action::Focus(Dir::Left));
    act(&mut wm, Action::Focus(Dir::Left));
    act(&mut wm, Action::NextWidth);
    let before = all(&wm);
    let [_, second, _] = before[..] else {
        panic!("three windows")
    };
    assert!(second[0] < 1000 && second[0] + second[2] > 1000);
    grab(&mut wm, 2, (990, 10));
    pull(&mut wm, (990, 10), (-40, 0));
    let after = all(&wm);
    assert_eq!(after[1][0], second[0] - 40);
    assert_eq!(after[1][0] + after[1][2], second[0] + second[2]);
}

#[test]
fn a_tile_alone_and_a_maximized_one_have_no_edge_to_take() {
    for layout in [Layout::Dwindle, Layout::Master] {
        let mut wm = with(layout, 1);
        grab(&mut wm, 1, (900, 700));
        pull(&mut wm, (900, 700), (-300, -300));
        assert_eq!(all(&wm), [[0, 0, 1000, 800]]);
        assert!(!wm.is_floating(w(1)));
    }
    let mut wm = with(Layout::Dwindle, 2);
    act(&mut wm, Action::Maximize);
    let before = all(&wm);
    grab(&mut wm, 2, (900, 700));
    pull(&mut wm, (900, 700), (-300, -300));
    assert_eq!(all(&wm), before);
    assert!(wm.is_maximized(w(2)) && !wm.is_floating(w(2)));
}

#[test]
fn what_changes_the_tiles_meanwhile_ends_the_resize() {
    let changes: [fn(&mut Wm); 5] = [
        |wm| open(wm, 9),
        |wm| wm.window_closed(w(1)),
        |wm| act(wm, Action::Float),
        |wm| act(wm, Action::Layout(Layout::Master)),
        |wm| act(wm, Action::Maximize),
    ];
    for change in changes {
        let mut wm = with(Layout::Dwindle, 3);
        grab(&mut wm, 2, (510, 390));
        pull(&mut wm, (510, 390), (-30, 20));
        change(&mut wm);
        round(&mut wm);
        let before = all(&wm);
        pull(&mut wm, (510, 390), (60, 60));
        assert_eq!(all(&wm), before);
        wm.drag_released();
        round(&mut wm);
        assert_eq!(all(&wm), before);
    }
}

#[test]
fn gaps_and_borders_move_along() {
    for layout in [Layout::Dwindle, Layout::Master, Layout::Scrolling] {
        let mut wm = spaced(layout, 2, (10, 3));
        let before = all(&wm);
        grab(&mut wm, 1, (450, 700));
        pull(&mut wm, (450, 700), (50, 0));
        let after = all(&wm);
        assert_eq!(after[0], [3, 3, before[0][2] + 50, 794], "{layout:?}");
        assert_eq!(after[1][0], before[1][0] + 50);
    }
}

#[test]
fn a_note_of_a_bach_wm_that_kept_thousandths_is_still_read() {
    use crate::dwindle::Dwindle;
    let read = |words: &[&str]| Dwindle::read(words, &mut |id| Some(w(id))).unwrap();
    let area = Rect::new(0, 0, 1000, 800);
    let old = read(&["s", "250", "0", "1", "2"]);
    assert_eq!(old.layout(area, 0)[0].rect.width, 250);
    let words = old.written(&|id| Some(id.0));
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    assert_eq!(read(&words), old);
}

#[test]
fn the_edges_are_those_nearest_to_the_press_when_the_hand_moved_before_it_was_told() {
    let mut wm = with(Layout::Scrolling, 2);
    act(&mut wm, Action::Focus(Dir::Left));
    assert_eq!(all(&wm), [[0, 0, 500, 800], [500, 0, 500, 800]]);
    wm.pointer_entered(Some(w(1)));
    wm.pointer_moved();
    wm.drag_wanted(Drag::Resize);
    round(&mut wm);
    pull(&mut wm, (240, 400), (30, 0));
    assert_eq!(all(&wm), [[30, 0, 470, 800], [500, 0, 500, 800]]);
    pull(&mut wm, (240, 400), (0, 0));
    pull(&mut wm, (240, 400), (300, 0));
    assert_eq!(all(&wm)[1], [500, 0, 500, 800]);
}

#[test]
fn a_resize_that_a_change_ended_does_not_go_on_when_the_change_is_taken_back() {
    let start = [[0, 0, 500, 800], [500, 0, 500, 800]];
    let mut wm = with(Layout::Dwindle, 2);
    grab(&mut wm, 1, (400, 400));
    act(&mut wm, Action::Layout(Layout::Master));
    pull(&mut wm, (400, 400), (100, 0));
    assert_eq!(all(&wm), start);
    act(&mut wm, Action::Layout(Layout::Dwindle));
    pull(&mut wm, (400, 400), (200, 0));
    assert_eq!(all(&wm), start);
    act(&mut wm, Action::Float);
    let floats = all(&wm);
    pull(&mut wm, (400, 400), (300, 0));
    assert_eq!(all(&wm), floats);
}

fn lit(wm: &Wm) -> [Option<(u64, [i32; 4])>; 2] {
    wm.lights().map(|light| {
        let (id, light) = light?;
        let Rect {
            x,
            y,
            width,
            height,
        } = light.rect;
        Some((id.0, [x, y, width, height]))
    })
}

#[test]
fn the_edges_that_move_are_lit_as_long_as_the_button_is_down() {
    let mut wm = spaced(Layout::Dwindle, 3, (10, 2));
    assert_eq!(lit(&wm), [None, None]);
    grab(&mut wm, 2, (520, 380));
    assert_eq!(
        lit(&wm),
        [Some((2, [498, 0, 4, 800])), Some((2, [500, 398, 500, 4]))]
    );
    pull(&mut wm, (520, 380), (100, -50));
    assert_eq!(
        lit(&wm),
        [Some((2, [598, 0, 4, 800])), Some((2, [600, 348, 400, 4]))]
    );
    wm.drag_released();
    let plan = wm.render();
    assert_eq!(plan.lights, [(w(2), 0, None), (w(2), 1, None)]);
    assert_eq!(wm.render().lights, []);
}

#[test]
fn a_light_is_as_long_as_the_line_that_moves_and_stands_on_its_own_screen() {
    for (layout, id, from, wanted) in [
        (Layout::Dwindle, 1, (490, 20), [598, 0, 4, 800]),
        (Layout::Master, 3, (510, 790), [598, 0, 4, 800]),
        (Layout::Scrolling, 1, (490, 20), [598, 0, 4, 800]),
    ] {
        let mut wm = with(layout, 3);
        wm.output_position(OutputId(1), 3000, 200);
        if layout == Layout::Scrolling {
            act(&mut wm, Action::Focus(Dir::Left));
            act(&mut wm, Action::Focus(Dir::Left));
        }
        round(&mut wm);
        let from = (from.0 + 3000, from.1 + 200);
        grab(&mut wm, id, from);
        pull(&mut wm, from, (100, 0));
        assert_eq!(lit(&wm)[0], Some((id, wanted)), "{layout:?}");
        assert_eq!(wm.stack().last(), Some(&w(id)));
    }
}

#[test]
fn an_edge_at_the_side_of_the_screen_is_lit_there_until_it_leaves_the_screen() {
    for (id, from, at_the_side, inside, outside) in [
        (1, (20, 400), 0, (100, 93), (-100, -107)),
        (2, (980, 400), 996, (-100, 903), (100, 1103)),
    ] {
        let mut wm = spaced(Layout::Scrolling, 2, (10, 3));
        grab(&mut wm, id, from);
        let mut lit_at = |by: i32, at: i32| {
            pull(&mut wm, from, (by, 0));
            assert_eq!(lit(&wm)[0], Some((id, [at, 0, 4, 800])), "{id} {by}");
        };
        lit_at(0, at_the_side);
        lit_at(inside.0, inside.1);
        lit_at(outside.0, outside.1);
    }
}
