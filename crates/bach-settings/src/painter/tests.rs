use std::time::Instant;

use bach_theme::BUILT_IN;

use super::*;
use crate::page::{List, Page, Spot, Tab, Worn};
use crate::plan::plan;
use crate::told::tests::{big, lap, read, side, told};

const SIZE: (u32, u32) = (700, 460);

fn page() -> (Page, Instant) {
    let now = Instant::now();
    let mut page = Page::default();
    page.hears(read(&told(vec![big(), side(), lap()])), now);
    (page, now)
}

fn painter() -> Painter {
    Painter::new(Rc::new(Faces::built_in().unwrap()), BUILT_IN.dark)
}

fn paints(painter: &mut Painter, page: &Page, now: Instant, scale: f32) -> Option<Dots> {
    let fitted = Fitted::new((SIZE.0 as f32 / scale, SIZE.1 as f32 / scale));
    let plan = plan(page, painter.faces(), fitted.board, now);
    painter.paint(plan, fitted, SIZE, scale)
}

fn farthest(one: &Pixmap, other: &Pixmap) -> u8 {
    let pairs = one.data().iter().zip(other.data());
    pairs
        .map(|(one, other)| one.abs_diff(*other))
        .max()
        .unwrap()
}

#[test]
fn a_changed_part_drawn_anew_gives_the_same_picture_as_all_of_it() {
    for scale in [1.0, 1.25] {
        let (mut page, now) = page();
        let mut goes_on = painter();
        let whole = paints(&mut goes_on, &page, now, scale).unwrap();
        assert_eq!((whole.width, whole.height), SIZE);
        let mut check = |page: &Page, what: &str| {
            let changed = paints(&mut goes_on, page, now, scale).expect(what);
            assert!(changed != whole, "{what}");
            let mut anew = painter();
            paints(&mut anew, page, now, scale);
            let apart = farthest(goes_on.pixmap().unwrap(), anew.pixmap().unwrap());
            assert!(apart <= 16, "{what} at {scale}: {apart}");
        };
        page.focus = Some(Spot::Lit(false));
        check(&page, "the focus");
        page.focus = None;
        page.under = Some(Spot::Opens(List::Sizes));
        check(&page, "the pointer");
        page.press(Spot::Opens(List::Percents), now);
        check(&page, "a list");
        page.scrolls(1);
        check(&page, "a scrolled list");
        page.shuts();
        page.press(Spot::Screen(5), now);
        page.grabs(5, (500.0, 100.0), now);
        page.drags((530.0, 120.0));
        check(&page, "a drag");
        page.drag = None;
        page.press(Spot::Tab(Tab::Colours), now);
        check(&page, "the other page");
        page.worn = Worn {
            themes: vec![("aurora", BUILT_IN), ("gilt", BUILT_IN)],
            ..Worn::default()
        };
        check(&page, "the themes");
        page.worn.name = "gilt".to_owned();
        check(&page, "another theme");
    }
}

#[test]
fn the_same_page_is_not_drawn_again_and_a_new_size_draws_all_of_it() {
    let (page, now) = page();
    let mut painter = painter();
    assert!(paints(&mut painter, &page, now, 1.0).is_some());
    assert_eq!(paints(&mut painter, &page, now, 1.0), None);
    assert!(paints(&mut painter, &page, now, 1.5).is_some());
    assert!(painter.kept.len() <= KEPT);
}

#[test]
fn other_colours_draw_all_of_it_anew() {
    let (page, now) = page();
    let mut goes_on = painter();
    let whole = paints(&mut goes_on, &page, now, 1.0);
    goes_on.wears(BUILT_IN.dark);
    assert_eq!(paints(&mut goes_on, &page, now, 1.0), None);
    goes_on.wears(BUILT_IN.light);
    assert_eq!(paints(&mut goes_on, &page, now, 1.0), whole);
    let mut light = Painter::new(Rc::new(Faces::built_in().unwrap()), BUILT_IN.light);
    paints(&mut light, &page, now, 1.0);
    assert!(goes_on.pixmap().unwrap() == light.pixmap().unwrap());
}

#[test]
fn a_strange_size_is_no_reason_to_fall() {
    let (page, now) = page();
    let mut painter = painter();
    for size in [(0, 0), (1, 1), (3, 700), (2000, 2)] {
        let fitted = Fitted::new((size.0 as f32, size.1 as f32));
        let plan = plan(&page, painter.faces(), fitted.board, now);
        assert_eq!(painter.paint(plan, fitted, size, 1.0).is_some(), size.0 > 0);
    }
}
