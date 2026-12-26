use super::tests::{Dice, sound};
use super::*;

fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

fn point(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn spot(place: u64, x: i32, y: i32, width: u32, height: u32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: point(x, y),
        size: size(width, height),
    }
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        at: point(x, y),
        size: size(width, height),
    }
}

fn with(lit: &[Spot]) -> Windows {
    let mut windows = Windows::new();
    windows.screens(lit);
    windows
}

fn shows(windows: &mut Windows, id: u64, width: u32, height: u32) {
    windows.open(WindowId(id)).unwrap();
    windows
        .sized(WindowId(id), Some(size(width, height)))
        .unwrap();
}

fn drawn(windows: &Windows, id: u64) -> Option<(u64, i32, i32, u32, u32)> {
    windows
        .drawn()
        .into_iter()
        .find(|drawn| drawn.part == Part::Window(WindowId(id)))
        .map(|drawn| {
            (
                drawn.on.0,
                drawn.at.x,
                drawn.at.y,
                drawn.size.width,
                drawn.size.height,
            )
        })
}

fn order(windows: &Windows) -> Vec<u64> {
    windows.stack().iter().map(|window| window.id.0).collect()
}

fn laid(stack: &[u64], at: &[(u64, i32, i32)]) -> Laid {
    Laid {
        stack: stack.iter().map(|id| WindowId(*id)).collect(),
        at: at
            .iter()
            .map(|(id, x, y)| (WindowId(*id), point(*x, *y)))
            .collect(),
        ..Laid::default()
    }
}

const W1: Part = Part::Window(WindowId(1));

#[test]
fn a_window_kept_on_a_screen_stands_there_wherever_it_is_put_and_waits_while_it_is_dark() {
    let screens = [spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 500, 400)];
    let mut windows = with(&screens);
    shows(&mut windows, 1, 600, 500);
    let mut said = laid(&[1], &[(1, 1000, 0)]);
    said.keyboard = Some(WindowId(1));
    windows.lay(said.clone());
    assert_eq!(drawn(&windows, 1), Some((2, 1000, 0, 600, 500)));
    said.only_on.insert(WindowId(1), PlaceId(1));
    windows.lay(said);
    windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    let on: Vec<(PlaceId, bool)> = windows
        .drawn()
        .iter()
        .map(|drawn| (drawn.on, drawn.confined))
        .collect();
    assert_eq!(on, [(PlaceId(1), true); 2]);
    assert_eq!(drawn(&windows, 1), Some((1, 1000, 0, 600, 500)));
    assert_eq!(windows.in_sight(), []);
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    let told = windows.screens(&screens[1..]);
    assert_eq!(told.dismissed, [PopupId(1)]);
    assert_eq!((windows.drawn(), windows.keyboard()), (Vec::new(), None));
    assert_eq!(windows.broken(), None);
    windows.screens(&screens);
    assert_eq!(drawn(&windows, 1), Some((1, 1000, 0, 600, 500)));
    windows.screens(&screens[1..]);
    windows.unlay();
    assert!(drawn(&windows, 1).is_some());
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_stands_where_the_window_manager_put_it_on_the_screen_that_shows_most_of_it() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 500, 400)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 200, 100);
    let told = windows.lay(laid(&[2, 1], &[(1, 900, 100), (2, 5000, 5000)]));
    assert_eq!(told, Told::default());
    assert_eq!(order(&windows), [2, 1]);
    assert_eq!(drawn(&windows, 1), Some((2, 900, 100, 400, 300)));
    assert_eq!(drawn(&windows, 2), Some((1, 5000, 5000, 200, 100)));
    assert_eq!(windows.get(WindowId(1)).unwrap().asked, None);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_the_window_manager_hides_is_not_drawn_and_its_popups_go() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    let told = windows.lay(laid(&[1], &[(1, 10, 10)]));
    assert_eq!(told.dismissed, [PopupId(1)]);
    windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    let told = windows.lay(laid(&[1], &[(1, 10, 10)]));
    assert_eq!(told, Told::default());
    let mut hidden = laid(&[1], &[(1, 10, 10)]);
    hidden.hidden.insert(WindowId(1));
    hidden.keyboard = Some(WindowId(1));
    let told = windows.lay(hidden);
    assert_eq!(told.dismissed, [PopupId(1)]);
    assert_eq!(drawn(&windows, 1), None);
    assert_eq!(windows.keyboard(), None);
    assert_eq!(
        windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)),
        Err(Refused::Unseen)
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn while_the_window_manager_is_in_control_safe_mode_leaves_the_windows_alone() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 100, 100);
    windows.lay(laid(&[2, 1], &[(1, 900, 700), (2, 0, 0)]));
    assert_eq!(drawn(&windows, 1), Some((1, 900, 700, 400, 300)));
    let told = windows.sized(WindowId(1), Some(size(2000, 2000))).unwrap();
    assert_eq!(told, Told::default());
    assert_eq!(drawn(&windows, 1), Some((1, 900, 700, 2000, 2000)));
    let told = windows
        .bounds(WindowId(1), size(3000, 3000), size(0, 0))
        .unwrap();
    assert_eq!(told, Told::default());
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    assert_eq!(order(&windows), [2, 1]);
    assert!(!windows.raise(WindowId(2)));
    assert_eq!(windows.next_up(), None);
    assert_eq!(windows.onward(WindowId(1)), Err(Refused::Managed));
    assert_eq!(order(&windows), [2, 1]);
    windows.screens(&[spot(2, 1000, 0, 500, 400)]);
    assert_eq!(drawn(&windows, 1), Some((2, 900, 700, 2000, 2000)));
    assert_eq!(drawn(&windows, 2), Some((2, 0, 0, 100, 100)));
    assert_eq!(windows.broken(), None);
    windows.screens(&[]);
    assert_eq!(windows.drawn(), []);
    assert_eq!(windows.broken(), None);
    windows.screens(&[spot(1, 0, 0, 1000, 800)]);
    assert_eq!(drawn(&windows, 1), Some((1, 900, 700, 2000, 2000)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_new_window_waits_for_the_window_manager_and_shows_where_it_was_put() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    windows.lay(Laid::default());
    windows.open(WindowId(1)).unwrap();
    let told = windows.sized(WindowId(1), Some(size(300, 200))).unwrap();
    assert_eq!(told, Told::default());
    assert_eq!(drawn(&windows, 1), None);
    assert_eq!(windows.get(WindowId(1)).unwrap().place, None);
    assert_eq!(windows.broken(), None);
    windows.lay(laid(&[1], &[(1, 50, 60)]));
    assert_eq!(drawn(&windows, 1), Some((1, 50, 60, 300, 200)));
    windows.open(WindowId(2)).unwrap();
    windows.lay(laid(&[1, 2], &[(1, 50, 60), (2, 5, 5)]));
    assert_eq!(drawn(&windows, 2), None);
    windows.sized(WindowId(2), Some(size(100, 100))).unwrap();
    assert_eq!(drawn(&windows, 2), Some((1, 5, 5, 100, 100)));
    windows.sized(WindowId(2), None).unwrap();
    assert_eq!(drawn(&windows, 2), None);
    assert_eq!(windows.broken(), None);
}

#[test]
fn windows_stack_as_the_window_manager_says_and_new_ones_wait_on_top() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    shows(&mut windows, 3, 100, 100);
    windows.parent(WindowId(3), Some(WindowId(1))).unwrap();
    assert_eq!(order(&windows), [1, 2, 3]);
    windows.lay(laid(&[3, 1, 2], &[(1, 0, 0), (2, 0, 0), (3, 0, 0)]));
    assert_eq!(order(&windows), [3, 1, 2]);
    assert_eq!(windows.broken(), None);
    windows.open(WindowId(4)).unwrap();
    assert_eq!(order(&windows), [3, 1, 2, 4]);
    windows.lay(laid(&[9, 2, 2, 1], &[(9, 0, 0)]));
    assert_eq!(order(&windows), [2, 1, 3, 4]);
    assert_eq!(windows.laid().unwrap().stack, [WindowId(2), WindowId(1)]);
    assert!(windows.laid().unwrap().at.is_empty());
    assert_eq!(windows.drawn(), []);
    assert_eq!(windows.broken(), None);
}

#[test]
fn the_keyboard_goes_where_the_window_manager_says_and_only_to_a_drawn_window() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    let mut said = laid(&[1, 2], &[(1, 0, 0), (2, 0, 0)]);
    said.keyboard = Some(WindowId(1));
    windows.lay(said.clone());
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    said.at.remove(&WindowId(1));
    windows.lay(said.clone());
    assert_eq!(windows.keyboard(), None);
    said.keyboard = Some(WindowId(7));
    windows.lay(said.clone());
    assert_eq!(windows.laid().unwrap().keyboard, None);
    said.keyboard = None;
    windows.lay(said.clone());
    assert_eq!(windows.keyboard(), None);
    windows.unlay();
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    said.at.insert(WindowId(1), point(0, 0));
    said.keyboard = Some(WindowId(1));
    windows.lay(said);
    assert_eq!(order(&windows), [1, 2]);
    windows.unlay();
    assert_eq!(order(&windows), [2, 1]);
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
}

#[test]
fn when_the_window_manager_goes_safe_mode_keeps_its_layout_and_hidden_windows_stay_hidden() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 500, 400)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 200, 100);
    shows(&mut windows, 3, 300, 200);
    windows.parent(WindowId(3), Some(WindowId(1))).unwrap();
    shows(&mut windows, 4, 100, 100);
    windows.open(WindowId(5)).unwrap();
    let mut said = laid(
        &[3, 1, 2, 4, 5],
        &[(1, 1100, 50), (2, 950, 10), (3, 10, 10)],
    );
    said.size = [
        (1, size(400, 300)),
        (2, size(200, 100)),
        (3, size(600, 900)),
    ]
    .into_iter()
    .map(|(id, size)| (WindowId(id), size))
    .collect();
    said.hidden.insert(WindowId(4));
    said.keyboard = Some(WindowId(2));
    windows.lay(said);
    assert_eq!(drawn(&windows, 2), Some((2, 950, 10, 200, 100)));
    assert_eq!(drawn(&windows, 4), None);
    assert_eq!(windows.broken(), None);
    let told = windows.unlay();
    assert_eq!(
        told.asks,
        [Ask {
            window: WindowId(3),
            size: size(600, 800)
        }]
    );
    assert_eq!(told.dismissed, []);
    assert_eq!(windows.laid(), None);
    assert_eq!(order(&windows), [1, 3, 2, 4, 5]);
    assert_eq!(drawn(&windows, 1), Some((2, 1100, 50, 400, 300)));
    assert_eq!(drawn(&windows, 2), Some((2, 1150, 10, 200, 100)));
    assert_eq!(drawn(&windows, 3), Some((1, 10, 10, 300, 200)));
    assert_eq!(drawn(&windows, 4), None);
    let four = windows.get(WindowId(4)).unwrap();
    assert_eq!(
        (four.place, four.hidden),
        (Some((PlaceId(1), point(450, 350))), true)
    );
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    sound(&windows, "after the window manager went");
    assert_eq!(windows.next_up(), Some(WindowId(1)));
    assert_eq!(order(&windows), [2, 4, 5, 1, 3]);
    assert_eq!(windows.next_up(), Some(WindowId(2)));
    assert_eq!(windows.next_up(), Some(WindowId(4)));
    assert_eq!(order(&windows), [5, 1, 3, 2, 4]);
    assert_eq!(drawn(&windows, 4), Some((1, 450, 350, 100, 100)));
    sound(&windows, "after the hidden window came up");
    assert_eq!(windows.unlay(), Told::default());
}

#[test]
fn a_window_manager_that_takes_over_starts_from_what_stands_and_gives_it_back_unchanged() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 1200, 300);
    windows.open(WindowId(3)).unwrap();
    windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    let original = windows.clone();
    let standing = windows.standing();
    assert_eq!(standing.stack, [WindowId(1), WindowId(2), WindowId(3)]);
    assert_eq!(
        standing.at,
        [(WindowId(1), point(300, 250)), (WindowId(2), point(0, 250))].into()
    );
    assert_eq!(standing.size, [(WindowId(2), size(1000, 300))].into());
    assert_eq!(standing.keyboard, Some(WindowId(2)));
    let before = windows.drawn();
    assert_eq!(windows.lay(standing.clone()), Told::default());
    assert_eq!(windows.drawn(), before);
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    assert_eq!(windows.standing(), standing);
    assert_eq!(windows.broken(), None);
    assert_eq!(windows.unlay(), Told::default());
    assert_eq!(windows, original);
}

#[test]
fn a_window_hidden_from_capture_stays_hidden_from_it_after_the_window_manager_goes() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    windows.open(WindowId(3)).unwrap();
    windows.lay(laid(&[1, 2, 3], &[(1, 0, 0), (2, 0, 0)]));
    let before = windows.drawn();
    let mut said = laid(&[1, 2, 3], &[(1, 0, 0), (2, 0, 0)]);
    said.unseen = [WindowId(1), WindowId(3), WindowId(9)].into();
    windows.lay(said);
    assert_eq!(windows.drawn(), before);
    assert!(windows.unseen(WindowId(1)));
    assert!(!windows.unseen(WindowId(2)));
    assert!(windows.unseen(WindowId(3)));
    assert!(!windows.unseen(WindowId(9)));
    assert_eq!(windows.standing().unseen, [WindowId(1), WindowId(3)].into());
    assert_eq!(windows.broken(), None);
    windows.unlay();
    assert!(windows.unseen(WindowId(1)) && windows.unseen(WindowId(3)));
    assert_eq!(windows.standing().unseen, [WindowId(1), WindowId(3)].into());
    windows.close(WindowId(3)).unwrap();
    windows.open(WindowId(4)).unwrap();
    assert!(!windows.unseen(WindowId(4)));
    assert_eq!(windows.standing().unseen, [WindowId(1)].into());
    windows.lay(laid(&[1, 2], &[(1, 0, 0), (2, 0, 0)]));
    assert!(!windows.unseen(WindowId(1)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn only_a_shown_window_hidden_from_capture_counts_as_shown_unseen() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    windows.open(WindowId(3)).unwrap();
    let mut said = laid(&[1, 2, 3], &[(1, 0, 0), (2, 0, 0)]);
    said.unseen = [WindowId(3)].into();
    windows.lay(said.clone());
    assert!(!windows.shows_unseen());
    said.unseen = [WindowId(1)].into();
    said.hidden = [WindowId(1)].into();
    windows.lay(said.clone());
    assert!(!windows.shows_unseen());
    said.hidden.clear();
    windows.lay(said);
    assert!(windows.shows_unseen());
}

#[test]
fn a_window_rebuilt_by_safe_mode_can_be_hidden_from_capture_again() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    assert!(windows.hide_from_capture(WindowId(2)));
    assert!(!windows.hide_from_capture(WindowId(9)));
    assert!(!windows.unseen(WindowId(1)));
    assert!(windows.unseen(WindowId(2)));
    assert_eq!(windows.standing().unseen, [WindowId(2)].into());
    assert_eq!(windows.broken(), None);
    windows.lay(laid(&[1, 2], &[(1, 0, 0), (2, 0, 0)]));
    assert!(!windows.unseen(WindowId(2)));
    assert!(!windows.hide_from_capture(WindowId(1)));
    assert!(!windows.unseen(WindowId(1)));
    assert!(windows.standing().unseen.is_empty());
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_that_closes_leaves_the_layout() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    let mut said = laid(&[1, 2], &[(1, 0, 0), (2, 0, 0)]);
    said.size.insert(WindowId(1), size(10, 10));
    said.hidden.insert(WindowId(1));
    said.unseen.insert(WindowId(1));
    said.keyboard = Some(WindowId(1));
    let border = Border {
        width: 2,
        focused: Shade::plain(1),
        other: Shade::plain(2),
        angle: 0,
    };
    let halo = Halo {
        size: 4,
        ..Halo::default()
    };
    let looks = Looks {
        border,
        corners: 9,
        shadow: halo,
        glow: halo,
        opacity: Opacity {
            focused: 90,
            other: 80,
        },
        dimming: 15,
        blur: 8,
        real_blur: true,
    };
    for id in [WindowId(1), WindowId(2)] {
        said.looks.insert(id, looks);
        said.only_on.insert(id, PlaceId(1));
    }
    let first = Looks {
        corners: 8,
        ..looks
    };
    said.looks.insert(WindowId(1), first);
    windows.lay(said);
    assert_eq!(windows.looks(WindowId(1)), first);
    windows.close(WindowId(1)).unwrap();
    assert_eq!(windows.looks(WindowId(1)), Looks::default());
    assert_eq!(windows.looks(WindowId(2)), looks);
    let left = windows.laid().unwrap();
    assert_eq!(left.stack, [WindowId(2)]);
    assert_eq!(left.at.keys().copied().collect::<Vec<_>>(), [WindowId(2)]);
    assert!(left.size.is_empty() && left.hidden.is_empty() && left.unseen.is_empty());
    assert_eq!(
        left.looks.keys().copied().collect::<Vec<_>>(),
        [WindowId(2)]
    );
    assert_eq!(left.only_on.len(), 1);
    assert_eq!(left.keyboard, None);
    assert_eq!(windows.broken(), None);
}

fn laid_drawn(windows: &Windows, context: &str) {
    let laid = windows.laid().unwrap();
    let mut expected = Vec::new();
    for window in windows.stack() {
        let at = laid.at.get(&window.id);
        let only = laid.only_on.get(&window.id);
        let lit = |only: &PlaceId| windows.lit().iter().any(|spot| spot.place == *only);
        let lit = only.map_or(!windows.lit().is_empty(), lit);
        let shown = lit && !laid.hidden.contains(&window.id);
        if let (Some(at), Some(size), true) = (at, window.size, shown) {
            expected.push((Part::Window(window.id), *at, size));
        }
    }
    let drawn: Vec<(Part, Point, Size)> = windows
        .drawn()
        .into_iter()
        .filter(|drawn| matches!(drawn.part, Part::Window(_)))
        .map(|drawn| (drawn.part, drawn.at, drawn.size))
        .collect();
    assert_eq!(drawn, expected, "{context}");
}

#[test]
fn whatever_the_window_manager_lays_out_every_window_keeps_to_the_rules() {
    let screens = [
        spot(1, 0, 0, 1000, 800),
        spot(2, 1000, 0, 500, 400),
        spot(3, -800, 200, 800, 600),
    ];
    let mut handovers = 0u32;
    let mut asks_after = 0u32;
    for seed in 1..=400u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut windows = with(&screens);
        let mut next = 0u64;
        let mut next_popup = 0u64;
        for step in 0..100 {
            let before = windows.clone();
            let known: Vec<WindowId> = before.stack().iter().map(|window| window.id).collect();
            let pick = |dice: &mut Dice| -> WindowId {
                if known.is_empty() || dice.roll(10) == 0 {
                    WindowId(1_000 + dice.roll(3))
                } else {
                    known[usize::try_from(dice.roll(known.len() as u64)).unwrap()]
                }
            };
            let what = dice.roll(14);
            let context = format!("seed {seed} step {step} op {what}: {before:?}");
            let managed = before.laid().is_some();
            let told = match what {
                0 | 1 => {
                    next += 1;
                    windows.open(WindowId(next)).unwrap();
                    Told::default()
                }
                2 => windows.close(pick(&mut dice)).unwrap_or_default(),
                3 | 4 => {
                    let new = match dice.roll(6) {
                        0 => None,
                        _ => Some(size(dice.length(), dice.length())),
                    };
                    windows.sized(pick(&mut dice), new).unwrap_or_default()
                }
                5 => {
                    let least = size(dice.roll(900) as u32, dice.roll(900) as u32);
                    windows
                        .bounds(pick(&mut dice), least, size(0, 0))
                        .unwrap_or_default()
                }
                6 => {
                    let parent = (dice.roll(3) != 0).then(|| pick(&mut dice));
                    let _ = windows.parent(pick(&mut dice), parent);
                    Told::default()
                }
                7 => {
                    let lit: Vec<Spot> = screens
                        .iter()
                        .filter(|_| dice.roll(3) != 0)
                        .copied()
                        .collect();
                    windows.screens(&lit)
                }
                8..=10 => {
                    let mut said = Laid::default();
                    let mut order: Vec<WindowId> =
                        (0..known.len() + 1).map(|_| pick(&mut dice)).collect();
                    order.dedup();
                    said.stack = order;
                    for _ in 0..known.len() + 1 {
                        let id = pick(&mut dice);
                        let at = point(dice.roll(3000) as i32 - 1200, dice.roll(2000) as i32 - 600);
                        said.at.insert(id, at);
                        if dice.roll(4) == 0 {
                            said.hidden.insert(id);
                        }
                        if dice.roll(5) == 0 {
                            said.unseen.insert(id);
                        }
                        if dice.roll(3) == 0 {
                            said.only_on.insert(id, PlaceId(1 + dice.roll(4)));
                        }
                        if dice.roll(3) == 0 {
                            said.size.insert(id, size(dice.length(), dice.length()));
                        }
                    }
                    said.keyboard = (dice.roll(4) != 0).then(|| pick(&mut dice));
                    windows.lay(said)
                }
                11 => {
                    let told = windows.unlay();
                    for window in before.stack() {
                        assert_eq!(windows.unseen(window.id), window.unseen, "{context}");
                    }
                    if managed {
                        handovers += 1;
                        asks_after += u32::try_from(told.asks.len()).unwrap();
                    }
                    told
                }
                12 => {
                    let id = pick(&mut dice);
                    match dice.roll(3) {
                        0 => {
                            windows.raise(id);
                        }
                        1 => {
                            windows.next_up();
                        }
                        _ => {
                            let _ = windows.onward(id);
                        }
                    }
                    if managed {
                        assert_eq!(windows, before, "{context}");
                    }
                    Told::default()
                }
                _ => {
                    next_popup += 1;
                    let id = pick(&mut dice);
                    let _ = windows.pop(PopupId(next_popup), Part::Window(id), rect(1, 1, 5, 5));
                    Told::default()
                }
            };
            assert_eq!(windows.broken(), None, "{context}");
            for popup in windows.popups() {
                let Owner::Window(window) = popup.owner else {
                    panic!("a popup of a panel: {context}");
                };
                let window = windows.get(window).unwrap();
                assert!(!window.hidden, "{context}");
            }
            match windows.laid() {
                Some(_) => {
                    if managed || what != 11 {
                        assert_eq!(told.asks, [], "{context}");
                    }
                    laid_drawn(&windows, &context);
                }
                None => sound(&windows, &context),
            }
        }
    }
    assert!(handovers > 200, "{handovers}");
    assert!(asks_after > 50, "{asks_after}");
}

#[test]
fn a_hidden_child_comes_back_with_its_parent_through_the_switcher() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 100, 100);
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    let mut said = laid(&[1, 2], &[(1, 0, 0), (2, 10, 10)]);
    said.hidden.insert(WindowId(2));
    windows.lay(said);
    windows.unlay();
    assert_eq!(drawn(&windows, 2), None);
    assert_eq!(windows.next_up(), Some(WindowId(1)));
    assert_eq!(order(&windows), [1, 2]);
    assert_eq!(drawn(&windows, 2), Some((1, 10, 10, 100, 100)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_parent_with_the_keyboard_keeps_it_over_its_drawn_child_until_the_keys_move_on() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 100, 100);
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    shows(&mut windows, 3, 200, 200);
    let mut said = laid(&[1, 2, 3], &[(1, 0, 0), (2, 10, 10), (3, 500, 500)]);
    said.keyboard = Some(WindowId(1));
    windows.lay(said.clone());
    windows.unlay();
    assert_eq!(order(&windows), [3, 1, 2]);
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    sound(&windows, "the parent kept the keyboard");
    assert!(windows.raise(WindowId(3)));
    assert_eq!(windows.keyboard(), Some(WindowId(3)));
    windows.lay(said.clone());
    windows.unlay();
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    shows(&mut windows, 4, 50, 50);
    assert_eq!(windows.keyboard(), Some(WindowId(4)));
    windows.close(WindowId(4)).unwrap();
    windows.lay(said.clone());
    windows.unlay();
    windows.close(WindowId(1)).unwrap();
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    assert_eq!(windows.broken(), None);
    windows.lay(said);
    assert_eq!(windows.keyboard(), None);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_at_the_far_edges_of_the_desktop_is_drawn_exactly_where_it_was_put() {
    let mut windows = with(&[spot(1, 1000, -1000, 500, 400)]);
    shows(&mut windows, 1, 10, 10);
    shows(&mut windows, 2, 10, 10);
    windows.lay(laid(
        &[1, 2],
        &[(1, i32::MIN, i32::MAX), (2, i32::MAX, i32::MIN)],
    ));
    assert_eq!(drawn(&windows, 1), Some((1, i32::MIN, i32::MAX, 10, 10)));
    assert_eq!(drawn(&windows, 2), Some((1, i32::MAX, i32::MIN, 10, 10)));
    let mut near = Windows::new();
    near.screens(&[spot(1, 1000, -1000, 500, 400)]);
    shows(&mut near, 1, 10, 10);
    near.lay(laid(&[1], &[(1, 1100, -900)]));
    windows.lay(laid(&[1], &[(1, 1100, -900)]));
    assert_eq!(near.within(W1), Some(rect(-100, -100, 500, 400)));
    assert_eq!(windows.within(W1), near.within(W1));
    windows.lay(laid(&[1], &[(1, i32::MIN, 0)]));
    let inside = windows.within(W1).unwrap();
    assert_eq!(inside.size, size(500, 400));
    assert_eq!(windows.broken(), None);
}

#[test]
fn the_keyboard_the_window_manager_chose_moves_before_the_rest_of_its_layout() {
    let mut windows = with(&[spot(1, 0, 0, 1920, 1080)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    let mut first = laid(&[1, 2], &[(1, 0, 0), (2, 500, 0)]);
    first.keyboard = Some(WindowId(1));
    windows.lay(first);
    windows.lay_keyboard(Some(WindowId(2)));
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    assert_eq!(order(&windows), [1, 2]);
    assert_eq!(drawn(&windows, 2), Some((1, 500, 0, 400, 300)));
    windows.lay_keyboard(Some(WindowId(9)));
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    windows.lay_keyboard(None);
    assert_eq!(windows.keyboard(), None);
    assert_eq!(windows.broken(), None);
    windows.unlay();
    windows.lay_keyboard(Some(WindowId(1)));
    assert!(windows.laid().is_none());
}

#[test]
fn a_window_brought_up_comes_on_top_with_its_hidden_family_and_takes_the_keyboard() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 100, 100);
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    shows(&mut windows, 3, 200, 200);
    let mut said = laid(&[1, 2, 3], &[(1, 0, 0), (2, 10, 10), (3, 500, 500)]);
    said.hidden.insert(WindowId(1));
    said.hidden.insert(WindowId(2));
    said.keyboard = Some(WindowId(3));
    windows.lay(said);
    assert!(!windows.bring_up(WindowId(1)));
    assert_eq!(drawn(&windows, 1), None);
    windows.unlay();
    assert_eq!(windows.keyboard(), Some(WindowId(3)));
    assert!(!windows.bring_up(WindowId(9)));
    assert!(windows.bring_up(WindowId(1)));
    assert_eq!(order(&windows), [3, 1, 2]);
    assert_eq!(drawn(&windows, 1), Some((1, 0, 0, 400, 300)));
    assert_eq!(drawn(&windows, 2), Some((1, 10, 10, 100, 100)));
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    assert!(windows.bring_up(WindowId(3)));
    assert_eq!(order(&windows), [1, 2, 3]);
    assert_eq!(windows.keyboard(), Some(WindowId(3)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_brought_up_before_it_drew_takes_the_keyboard_once_it_draws() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    windows.open(WindowId(2)).unwrap();
    shows(&mut windows, 3, 200, 200);
    assert!(windows.bring_up(WindowId(2)));
    assert_eq!(order(&windows), [1, 3, 2]);
    assert_eq!(windows.keyboard(), Some(WindowId(3)));
    windows.sized(WindowId(2), Some(size(300, 300))).unwrap();
    assert_eq!(windows.keyboard(), Some(WindowId(2)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_brought_up_takes_the_keyboard_that_safe_mode_kept_for_another() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 100, 100);
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    shows(&mut windows, 3, 200, 200);
    let mut said = laid(&[3, 1, 2], &[(1, 0, 0), (2, 10, 10), (3, 500, 500)]);
    said.keyboard = Some(WindowId(1));
    windows.lay(said);
    windows.unlay();
    assert_eq!(windows.keyboard(), Some(WindowId(1)));
    assert!(windows.bring_up(WindowId(3)));
    assert_eq!(order(&windows), [1, 2, 3]);
    assert_eq!(windows.keyboard(), Some(WindowId(3)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_is_out_of_sight_when_the_ones_over_it_hide_it_together() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)]);
    for (id, width) in [(1, 1000), (2, 500), (3, 500), (4, 100)] {
        shows(&mut windows, id, width, 800);
    }
    let tiles = [(1, 0, 0), (2, 0, 0), (3, 500, 0), (4, 1950, 0)];
    windows.lay(laid(&[1, 2, 3, 4], &tiles));
    let seen = |windows: &Windows| {
        let sights = windows.in_sight().into_iter();
        sights
            .map(|sight| (sight.window.0, sight.on.0, sight.area))
            .collect::<Vec<_>>()
    };
    let (left, right) = (rect(0, 0, 500, 800), rect(500, 0, 500, 800));
    let edge = rect(1950, 0, 50, 800);
    assert_eq!(seen(&windows), [(4, 2, edge), (3, 1, right), (2, 1, left)]);
    let gap = [(1, 0, 0), (2, 0, 0), (3, 501, 0), (4, 1950, 0)];
    windows.lay(laid(&[1, 2, 3, 4], &gap));
    let right = rect(501, 0, 499, 800);
    let whole = rect(0, 0, 1000, 800);
    let all = [(4, 2, edge), (3, 1, right), (2, 1, left), (1, 1, whole)];
    assert_eq!(seen(&windows), all);
}
