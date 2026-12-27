use super::*;
use crate::Stage;
use crate::keys::{Action, KEY_0, LOGO};
use crate::tests::{o, open, press, round, w, wm};
use crate::{Motion, Toast, Wm};

fn on_two() -> Wm {
    let mut wm = wm();
    for number in 1..=2 {
        press(&mut wm, KEY_0 + number, LOGO);
        open(&mut wm, u64::from(number));
    }
    wm
}

fn look(frame: u32, color: u32) -> CardLook {
    CardLook {
        corners: CARD_CORNERS,
        frame,
        color,
    }
}

fn shown(tags: &Tags) -> Vec<(u32, bool, bool)> {
    let cards = tags.cards.iter();
    cards.map(|tag| (tag.number, tag.empty, tag.here)).collect()
}

#[test]
fn a_new_layout_is_told_once_and_not_while_the_overview_shows_it() {
    let mut wm = on_two();
    assert_eq!(wm.toast(), None);
    for layout in [Layout::Scrolling, Layout::Master, Layout::Master] {
        wm.act(Action::Layout(layout));
        let news = wm.toast().unwrap();
        assert_eq!((news.toast, news.layout), (Toast::USUAL, layout));
        assert_eq!(Some(news.on), wm.focused_output());
        assert_eq!(wm.toast(), None);
    }
    wm.act(Action::Layout(Layout::Scrolling));
    wm.act(Action::Overview);
    round(&mut wm);
    assert_eq!(wm.toast(), None);
    wm.act(Action::Layout(Layout::Dwindle));
    assert_eq!(wm.toast(), None);
    wm.act(Action::Overview);
    round(&mut wm);
    wm.settings.toast = None;
    wm.act(Action::Layout(Layout::Scrolling));
    assert_eq!(wm.toast(), None);
    wm.settings.toast = Some(Toast::USUAL);
    assert_eq!(wm.toast(), None);
}

#[test]
fn tags_are_there_only_while_the_overview_is_seen() {
    let mut wm = on_two();
    assert_eq!(wm.tags(), None);
    wm.act(Action::Overview);
    round(&mut wm);
    assert!(wm.tags().is_some());
    wm.act(Action::Overview);
    round(&mut wm);
    assert_eq!(wm.tags(), None);
}

#[test]
fn every_workspace_and_every_window_on_a_card_has_a_tag_with_the_one_in_view_first() {
    let mut wm = on_two();
    open(&mut wm, 3);
    wm.window_app_id(w(1), Some("kitty".to_string()));
    wm.window_title(w(1), Some("vim".to_string()));
    wm.window_process(w(1), 77, Vec::new());
    wm.names_given(&[(1, "mail".to_string())].into());
    wm.act(Action::Overview);
    round(&mut wm);
    let tags = wm.tags().unwrap();
    let cards = [(1, false, false), (2, false, true), (3, true, false)];
    assert_eq!(shown(&tags), cards);
    assert_eq!(tags.cards[0].name.as_deref(), Some("mail"));
    let order: Vec<_> = tags.windows.iter().map(|tag| tag.window).collect();
    assert_eq!(order, [w(2), w(3), w(1)]);
    let one = &tags.windows[2];
    assert_eq!((one.app_id.as_str(), one.title.as_str()), ("kitty", "vim"));
    assert_eq!((one.process, one.here), (Some(77), false));
    assert!((520..=538).contains(&one.width), "{}", one.width);
    assert!((250..=269).contains(&tags.windows[0].width));
    assert!(tags.windows[1].here);
}

#[test]
fn a_new_workspace_is_told_as_empty_until_a_window_opens_there() {
    let mut wm = on_two();
    wm.act(Action::Overview);
    round(&mut wm);
    assert_eq!(shown(&wm.tags().unwrap())[2], (3, true, false));
    wm.act(Action::Workspace(3));
    let (_, render) = round(&mut wm);
    assert_eq!(shown(&wm.tags().unwrap())[2..], [(3, true, true)]);
    assert_eq!(
        render.card_looks,
        [(3, look(CARD_FRAME, Stage::DARK.in_view))]
    );
    open(&mut wm, 3);
    let cards = [(3, false, true), (4, true, false)];
    assert_eq!(shown(&wm.tags().unwrap())[2..], cards);
}

#[test]
fn a_card_has_round_corners_and_a_row_a_frame_that_is_brighter_in_view() {
    let mut wm = on_two();
    wm.act(Action::Layout(Layout::Scrolling));
    wm.act(Action::Overview);
    let (_, render) = round(&mut wm);
    let bright = look(CARD_FRAME, Stage::DARK.in_view);
    let empty = look(CARD_FRAME, Stage::DARK.empty);
    assert_eq!(
        render.card_looks,
        [(1, look(0, 0)), (2, bright), (3, empty)]
    );
    wm.act(Action::Workspace(1));
    let (_, render) = round(&mut wm);
    let dark = look(CARD_FRAME, Stage::DARK.out_of_view);
    assert_eq!(render.card_looks, [(2, dark)]);
    assert_eq!(wm.shown_workspace(o(1)), Some(1));
}

#[test]
fn a_hand_that_opens_it_shows_the_tags_from_its_first_step_on() {
    let mut wm = on_two();
    assert_eq!(wm.settings().motion, Motion::Full);
    wm.overview_swipe_began();
    wm.swipe_passed(wm.now, 0.0, -10.0);
    wm.swipe_passed(wm.now, 0.0, -60.0);
    round(&mut wm);
    assert_eq!(wm.tags().unwrap().cards.len(), 3);
}
