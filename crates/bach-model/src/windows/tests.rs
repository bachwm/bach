use super::*;

fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

fn spot(place: u64, x: i32, y: i32, width: u32, height: u32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y },
        size: size(width, height),
    }
}

fn none() -> Size {
    size(0, 0)
}

fn with(lit: &[Spot]) -> Windows {
    let mut windows = Windows::new();
    assert_eq!(windows.screens(lit), Told::default());
    windows
}

fn shows(windows: &mut Windows, id: u64, width: u32, height: u32) -> Vec<Ask> {
    windows.open(WindowId(id)).unwrap();
    windows
        .sized(WindowId(id), Some(size(width, height)))
        .unwrap()
        .asks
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

fn asked(windows: &Windows, id: u64) -> Option<Size> {
    windows.get(WindowId(id)).unwrap().asked
}

#[test]
fn a_new_window_is_not_drawn_until_it_has_a_picture() {
    let mut windows = with(&[spot(1, 0, 0, 1920, 1080)]);
    windows.open(WindowId(7)).unwrap();
    assert_eq!(windows.drawn(), []);
    assert_eq!(windows.get(WindowId(7)).unwrap().place, None);
    assert_eq!(windows.room(WindowId(7)), Some(size(1920, 1080)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_new_window_opens_in_the_middle_of_the_screen_at_the_size_it_asks_for() {
    let mut windows = with(&[spot(1, 100, 50, 1920, 1080)]);
    assert_eq!(shows(&mut windows, 7, 800, 600), []);
    assert_eq!(drawn(&windows, 7), Some((1, 100 + 560, 50 + 240, 800, 600)));
    assert_eq!(asked(&windows, 7), None);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_bigger_than_the_screen_sits_at_its_corner_and_is_asked_to_fit() {
    let mut windows = with(&[spot(1, 100, 50, 1024, 768)]);
    assert_eq!(
        shows(&mut windows, 7, 2000, 600),
        [Ask {
            window: WindowId(7),
            size: size(1024, 600)
        }]
    );
    assert_eq!(drawn(&windows, 7), Some((1, 100, 50 + 84, 2000, 600)));
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(1024, 600)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(drawn(&windows, 7), Some((1, 100, 50 + 84, 1024, 600)));
    assert_eq!(asked(&windows, 7), Some(size(1024, 600)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn bach_goes_on_asking_the_same_and_asks_no_app_twice() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    assert_eq!(shows(&mut windows, 7, 1200, 900).len(), 1);
    for _ in 0..3 {
        assert_eq!(
            windows
                .sized(WindowId(7), Some(size(1200, 900)))
                .unwrap()
                .asks,
            []
        );
    }
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(1000, 800)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(600, 400)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(asked(&windows, 7), Some(size(1000, 800)));
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(1300, 400)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(asked(&windows, 7), Some(size(1000, 800)));
    assert_eq!(windows.screens(&[spot(1, 0, 0, 3000, 2000)]).asks, []);
    assert_eq!(asked(&windows, 7), Some(size(1000, 800)));
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(3500, 400)))
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(7),
            size: size(3000, 800)
        }]
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn the_apps_own_smallest_size_wins_over_the_screen() {
    let mut windows = with(&[spot(1, 0, 0, 800, 600)]);
    windows.open(WindowId(7)).unwrap();
    assert_eq!(
        windows
            .bounds(WindowId(7), size(1000, 0), none())
            .unwrap()
            .asks,
        []
    );
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(1200, 900)))
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(7),
            size: size(1000, 600)
        }]
    );
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(1000, 600)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(drawn(&windows, 7), Some((1, 0, 0, 1000, 600)));
    assert_eq!(
        windows
            .bounds(WindowId(7), size(1100, 0), none())
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(7),
            size: size(1100, 600)
        }]
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn an_ask_stays_under_the_apps_own_largest_size() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    windows.open(WindowId(7)).unwrap();
    windows.bounds(WindowId(7), none(), size(0, 400)).unwrap();
    assert_eq!(
        windows
            .sized(WindowId(7), Some(size(3000, 500)))
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(7),
            size: size(1000, 400)
        }]
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn bounds_that_cross_are_refused_and_change_nothing() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    windows.open(WindowId(7)).unwrap();
    windows
        .bounds(WindowId(7), size(10, 20), size(30, 40))
        .unwrap();
    assert_eq!(
        windows.bounds(WindowId(7), size(31, 0), size(30, 0)),
        Err(Refused::Bounds)
    );
    assert_eq!(
        windows.bounds(WindowId(7), size(0, 41), size(0, 40)),
        Err(Refused::Bounds)
    );
    let window = windows.get(WindowId(7)).unwrap();
    assert_eq!((window.least, window.most), (size(10, 20), size(30, 40)));
    assert_eq!(
        windows
            .bounds(WindowId(7), size(500, 500), none())
            .unwrap()
            .asks,
        []
    );
    assert_eq!(
        windows.bounds(WindowId(8), none(), none()),
        Err(Refused::Unknown)
    );
}

#[test]
fn a_new_window_opens_on_top_on_the_screen_where_the_windows_are() {
    let both = [spot(1, 0, 0, 640, 480), spot(2, 640, 0, 1000, 800)];
    let mut windows = with(&both[1..]);
    shows(&mut windows, 1, 100, 100);
    windows.screens(&both);
    assert_eq!(drawn(&windows, 1).unwrap().0, 2);
    windows.open(WindowId(3)).unwrap();
    assert_eq!(windows.room(WindowId(3)), Some(size(1000, 800)));
    assert_eq!(shows(&mut windows, 2, 700, 200), []);
    assert_eq!(drawn(&windows, 2), Some((2, 640 + 150, 300, 700, 200)));
    assert_eq!(order(&windows), [1, 3, 2]);
    windows.sized(WindowId(3), Some(size(10, 10))).unwrap();
    assert_eq!(order(&windows), [1, 2, 3]);
    assert_eq!(drawn(&windows, 3).unwrap().0, 2);
    windows.close(WindowId(1)).unwrap();
    windows.close(WindowId(2)).unwrap();
    windows.close(WindowId(3)).unwrap();
    windows.open(WindowId(4)).unwrap();
    assert_eq!(windows.room(WindowId(4)), Some(size(640, 480)));
    shows(&mut windows, 5, 100, 100);
    assert_eq!(drawn(&windows, 5).unwrap().0, 1);
    assert_eq!(windows.broken(), None);
}

#[test]
fn with_no_screen_ever_a_window_waits_within_a_fixed_size() {
    let mut windows = Windows::new();
    windows.open(WindowId(1)).unwrap();
    assert_eq!(windows.room(WindowId(1)), Some(NEVER_A_SCREEN));
    assert_eq!(
        windows
            .sized(WindowId(1), Some(size(2000, 500)))
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(1),
            size: size(1280, 500)
        }]
    );
    assert_eq!(windows.drawn(), []);
    assert_eq!(windows.get(WindowId(1)).unwrap().place, None);
    assert_eq!(windows.broken(), None);
    assert_eq!(windows.screens(&[spot(4, 10, 20, 3000, 2000)]).asks, []);
    assert_eq!(drawn(&windows, 1), Some((4, 510, 770, 2000, 500)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn when_every_screen_goes_windows_wait_and_new_ones_fit_the_screen_they_stood_on() {
    let small = spot(1, 0, 0, 800, 600);
    let big = spot(2, 800, 0, 1920, 1080);
    let mut windows = with(&[big]);
    shows(&mut windows, 1, 1600, 900);
    windows.sized(WindowId(1), Some(size(1000, 900))).unwrap();
    assert_eq!(windows.screens(&[small, big]).asks, []);
    assert_eq!(drawn(&windows, 1), Some((2, 960, 90, 1000, 900)));
    assert_eq!(windows.screens(&[]).asks, []);
    assert_eq!(windows.drawn(), []);
    assert_eq!(
        windows.get(WindowId(1)).unwrap().size,
        Some(size(1000, 900))
    );
    assert_eq!(asked(&windows, 1), None);
    assert_eq!(windows.room(WindowId(1)), Some(size(1920, 1080)));
    assert_eq!(windows.broken(), None);
    windows.open(WindowId(2)).unwrap();
    assert_eq!(windows.room(WindowId(2)), Some(size(1920, 1080)));
    assert_eq!(
        windows
            .sized(WindowId(2), Some(size(2000, 700)))
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(2),
            size: size(1920, 700)
        }]
    );
    assert_eq!(order(&windows), [1, 2]);
    assert_eq!(windows.screens(&[]).asks, []);
    assert_eq!(windows.broken(), None);
    let mut back = windows.clone();
    assert_eq!(back.screens(&[small, big]).asks, []);
    assert_eq!(drawn(&back, 1), Some((2, 960, 90, 1000, 900)));
    assert_eq!(drawn(&back, 2), Some((2, 800, 190, 2000, 700)));
    assert_eq!(back.broken(), None);
    assert_eq!(
        windows.screens(&[small]).asks,
        [
            Ask {
                window: WindowId(1),
                size: size(800, 600)
            },
            Ask {
                window: WindowId(2),
                size: size(800, 600)
            }
        ]
    );
    assert_eq!(drawn(&windows, 1), Some((1, 0, 0, 1000, 900)));
    assert_eq!(drawn(&windows, 2), Some((1, 0, 0, 2000, 700)));
    assert_eq!(windows.broken(), None);
    windows.screens(&[]);
    windows.open(WindowId(3)).unwrap();
    assert_eq!(windows.room(WindowId(3)), Some(size(800, 600)));
}

#[test]
fn a_window_that_waits_is_left_alone_whatever_its_picture_does() {
    let screen = spot(1, 0, 0, 800, 600);
    let mut windows = with(&[screen]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    windows.screens(&[]);
    let waiting = *windows.get(WindowId(1)).unwrap();
    assert_eq!(waiting.place, Some((PlaceId(1), Point { x: 200, y: 150 })));
    assert_eq!(
        windows
            .sized(WindowId(1), Some(size(1000, 300)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(windows.broken(), None);
    assert_eq!(
        windows
            .sized(WindowId(1), Some(size(400, 300)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(*windows.get(WindowId(1)).unwrap(), waiting);
    assert_eq!(
        windows
            .sized(WindowId(2), Some(size(1000, 300)))
            .unwrap()
            .asks,
        []
    );
    assert_eq!(
        windows
            .bounds(WindowId(2), size(0, 400), none())
            .unwrap()
            .asks,
        []
    );
    assert_eq!(windows.broken(), None);
    assert_eq!(
        windows.screens(&[screen]).asks,
        [Ask {
            window: WindowId(2),
            size: size(800, 400)
        }]
    );
    assert_eq!(drawn(&windows, 1), Some((1, 200, 150, 400, 300)));
    assert_eq!(drawn(&windows, 2), Some((1, 0, 150, 1000, 300)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_first_shown_with_no_screen_takes_the_middle_of_the_screen_that_comes() {
    let mut windows = with(&[spot(1, 0, 0, 800, 600)]);
    shows(&mut windows, 1, 400, 200);
    windows.screens(&[]);
    shows(&mut windows, 2, 400, 200);
    assert_eq!(windows.get(WindowId(2)).unwrap().place, None);
    windows.screens(&[spot(1, 0, 0, 1600, 1000)]);
    assert_eq!(drawn(&windows, 1), Some((1, 200, 200, 400, 200)));
    assert_eq!(drawn(&windows, 2), Some((1, 600, 400, 400, 200)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_first_shown_with_no_screen_joins_the_others_when_their_screen_is_back() {
    let small = spot(1, 0, 0, 800, 600);
    let big = spot(2, 800, 0, 1920, 1080);
    let mut windows = with(&[big]);
    shows(&mut windows, 1, 300, 200);
    windows.screens(&[]);
    windows.close(WindowId(1)).unwrap();
    shows(&mut windows, 2, 300, 200);
    assert_eq!(windows.get(WindowId(2)).unwrap().place, None);
    shows(&mut windows, 3, 300, 200);
    windows.screens(&[small, big]);
    assert_eq!(drawn(&windows, 2).unwrap().0, 1);
    assert_eq!(drawn(&windows, 3).unwrap().0, 1);
    let mut windows = with(&[big]);
    shows(&mut windows, 1, 300, 200);
    windows.screens(&[]);
    shows(&mut windows, 2, 500, 200);
    windows.screens(&[small, big]);
    assert_eq!(drawn(&windows, 1), Some((2, 800 + 810, 440, 300, 200)));
    assert_eq!(drawn(&windows, 2), Some((2, 800 + 710, 440, 500, 200)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_whose_screen_goes_moves_to_the_middle_of_the_first_lit_one() {
    let lit = [
        spot(5, 3000, 0, 800, 600),
        spot(2, 0, 0, 1000, 800),
        spot(3, 1000, 0, 2000, 1000),
    ];
    let mut windows = with(&lit);
    shows(&mut windows, 1, 400, 300);
    assert_eq!(drawn(&windows, 1), Some((2, 300, 250, 400, 300)));
    assert_eq!(windows.screens(&[lit[0], lit[2]]).asks, []);
    assert_eq!(drawn(&windows, 1), Some((3, 1800, 350, 400, 300)));
    assert_eq!(windows.screens(&lit), Told::default());
    assert_eq!(drawn(&windows, 1), Some((3, 1800, 350, 400, 300)));
    assert_eq!(windows.screens(&[lit[0], lit[1]]).asks, []);
    assert_eq!(drawn(&windows, 1), Some((2, 300, 250, 400, 300)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_keeps_its_spot_on_its_screen_whatever_the_screen_does() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    assert_eq!(drawn(&windows, 1), Some((1, 300, 250, 400, 300)));
    windows.screens(&[spot(1, 500, 70, 1000, 800), spot(2, 0, 0, 500, 400)]);
    assert_eq!(drawn(&windows, 1), Some((1, 800, 320, 400, 300)));
    windows.screens(&[spot(1, 0, 0, 3000, 2000)]);
    assert_eq!(drawn(&windows, 1), Some((1, 300, 250, 400, 300)));
    windows.screens(&[spot(1, 0, 0, 700, 550)]);
    assert_eq!(drawn(&windows, 1), Some((1, 300, 250, 400, 300)));
    windows.screens(&[spot(1, 0, 0, 699, 550)]);
    assert_eq!(drawn(&windows, 1), Some((1, 149, 250, 400, 300)));
    windows.screens(&[spot(1, 0, 0, 699, 549)]);
    assert_eq!(drawn(&windows, 1), Some((1, 149, 124, 400, 300)));
    assert_eq!(
        windows.screens(&[spot(1, 0, 0, 300, 549)]).asks,
        [Ask {
            window: WindowId(1),
            size: size(300, 300)
        }]
    );
    assert_eq!(drawn(&windows, 1), Some((1, 0, 124, 400, 300)));
    assert_eq!(
        windows.screens(&[spot(1, 0, 0, 200, 549)]).asks,
        [Ask {
            window: WindowId(1),
            size: size(200, 300)
        }]
    );
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_that_grows_over_the_edge_goes_back_to_the_middle() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    windows.sized(WindowId(1), Some(size(700, 550))).unwrap();
    assert_eq!(drawn(&windows, 1), Some((1, 300, 250, 700, 550)));
    windows.sized(WindowId(1), Some(size(701, 550))).unwrap();
    assert_eq!(drawn(&windows, 1), Some((1, 149, 250, 701, 550)));
    windows.sized(WindowId(1), Some(size(100, 651))).unwrap();
    assert_eq!(drawn(&windows, 1), Some((1, 149, 74, 100, 651)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_whose_picture_is_taken_away_starts_anew() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 100, 100);
    shows(&mut windows, 2, 2000, 100);
    shows(&mut windows, 3, 100, 100);
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    windows.parent(WindowId(3), Some(WindowId(2))).unwrap();
    windows
        .bounds(WindowId(2), size(1500, 0), size(0, 150))
        .unwrap();
    assert_eq!(windows.sized(WindowId(2), None).unwrap().asks, []);
    assert_eq!(drawn(&windows, 2), None);
    let window = *windows.get(WindowId(2)).unwrap();
    assert_eq!(
        (window.size, window.asked, window.place, window.parent),
        (None, None, None, None)
    );
    assert_eq!((window.least, window.most), (none(), none()));
    assert_eq!(windows.get(WindowId(3)).unwrap().parent, Some(WindowId(1)));
    assert_eq!(windows.sized(WindowId(2), None).unwrap().asks, []);
    assert_eq!(order(&windows), [1, 2, 3]);
    assert_eq!(
        windows
            .sized(WindowId(2), Some(size(1600, 200)))
            .unwrap()
            .asks,
        [Ask {
            window: WindowId(2),
            size: size(1000, 200)
        }]
    );
    assert_eq!(order(&windows), [1, 3, 2]);
    assert_eq!(drawn(&windows, 2), Some((1, 0, 300, 1600, 200)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_stands_above_its_parent() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    for id in 1..=5 {
        shows(&mut windows, id, 100, 100);
    }
    windows.parent(WindowId(2), Some(WindowId(4))).unwrap();
    assert_eq!(order(&windows), [1, 3, 4, 2, 5]);
    windows.parent(WindowId(1), Some(WindowId(2))).unwrap();
    assert_eq!(order(&windows), [3, 4, 2, 1, 5]);
    windows.parent(WindowId(5), Some(WindowId(4))).unwrap();
    assert_eq!(order(&windows), [3, 4, 2, 1, 5]);
    assert!(windows.raise(WindowId(3)));
    assert_eq!(order(&windows), [4, 2, 1, 5, 3]);
    assert!(windows.raise(WindowId(2)));
    assert_eq!(order(&windows), [4, 5, 3, 2, 1]);
    assert!(windows.raise(WindowId(4)));
    assert_eq!(order(&windows), [3, 4, 5, 2, 1]);
    windows.parent(WindowId(4), Some(WindowId(3))).unwrap();
    assert_eq!(order(&windows), [3, 4, 5, 2, 1]);
    assert!(!windows.raise(WindowId(9)));
    assert_eq!(windows.broken(), None);
    assert_eq!(
        windows.parent(WindowId(4), Some(WindowId(4))),
        Err(Refused::Loop)
    );
    assert_eq!(
        windows.parent(WindowId(3), Some(WindowId(1))),
        Err(Refused::Loop)
    );
    assert_eq!(
        windows.parent(WindowId(3), Some(WindowId(9))),
        Err(Refused::Unknown)
    );
    assert_eq!(
        windows.parent(WindowId(9), Some(WindowId(3))),
        Err(Refused::Unknown)
    );
    assert_eq!(windows.get(WindowId(3)).unwrap().parent, None);
    windows.parent(WindowId(2), None).unwrap();
    assert_eq!(order(&windows), [3, 4, 5, 2, 1]);
    assert!(windows.raise(WindowId(4)));
    assert_eq!(order(&windows), [3, 2, 1, 4, 5]);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_parent_with_no_picture_counts_as_no_parent() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    windows.open(WindowId(1)).unwrap();
    shows(&mut windows, 2, 100, 100);
    shows(&mut windows, 3, 100, 100);
    windows.parent(WindowId(3), Some(WindowId(2))).unwrap();
    assert_eq!(windows.parent(WindowId(3), Some(WindowId(1))), Ok(()));
    assert_eq!(windows.get(WindowId(3)).unwrap().parent, None);
    assert_eq!(windows.parent(WindowId(2), Some(WindowId(1))), Ok(()));
    assert_eq!(
        windows.parent(WindowId(1), Some(WindowId(1))),
        Err(Refused::Loop)
    );
    windows.parent(WindowId(1), Some(WindowId(2))).unwrap();
    assert_eq!(
        windows.parent(WindowId(1), Some(WindowId(1))),
        Err(Refused::Loop)
    );
    assert_eq!(windows.get(WindowId(1)).unwrap().parent, Some(WindowId(2)));
    windows.parent(WindowId(1), None).unwrap();
    shows(&mut windows, 4, 100, 100);
    windows.sized(WindowId(1), Some(size(100, 100))).unwrap();
    assert_eq!(order(&windows), [2, 3, 4, 1]);
    windows.screens(&[]);
    shows(&mut windows, 5, 100, 100);
    windows.parent(WindowId(1), Some(WindowId(5))).unwrap();
    assert_eq!(windows.get(WindowId(1)).unwrap().parent, Some(WindowId(5)));
    assert_eq!(order(&windows), [2, 3, 4, 5, 1]);
    assert_eq!(windows.broken(), None);
}

#[test]
fn the_longest_line_of_parents_is_walked_and_a_circle_in_it_refused() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    let count = u64::try_from(WINDOWS).unwrap();
    for id in 1..=count {
        shows(&mut windows, id, 10, 10);
    }
    for id in 2..=count {
        windows
            .parent(WindowId(id), Some(WindowId(id - 1)))
            .unwrap();
    }
    for id in [1, 2, count / 2, count - 1] {
        assert_eq!(
            windows.parent(WindowId(id), Some(WindowId(count))),
            Err(Refused::Loop)
        );
    }
    assert_eq!(
        windows.parent(WindowId(2), Some(WindowId(3))),
        Err(Refused::Loop)
    );
    windows.parent(WindowId(count), Some(WindowId(1))).unwrap();
    assert_eq!(
        windows.get(WindowId(count)).unwrap().parent,
        Some(WindowId(1))
    );
    assert_eq!(windows.stack().last().unwrap().id, WindowId(count));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_that_closes_hands_its_children_to_its_own_parent() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    for id in 1..=4 {
        shows(&mut windows, id, 100, 100);
    }
    windows.parent(WindowId(2), Some(WindowId(1))).unwrap();
    windows.parent(WindowId(3), Some(WindowId(2))).unwrap();
    windows.parent(WindowId(4), Some(WindowId(2))).unwrap();
    assert_eq!(windows.close(WindowId(2)), Ok(Told::default()));
    assert_eq!(windows.close(WindowId(2)), Err(Refused::Unknown));
    assert_eq!(order(&windows), [1, 3, 4]);
    assert_eq!(windows.get(WindowId(3)).unwrap().parent, Some(WindowId(1)));
    assert_eq!(windows.get(WindowId(4)).unwrap().parent, Some(WindowId(1)));
    windows.close(WindowId(1)).unwrap();
    assert_eq!(windows.get(WindowId(3)).unwrap().parent, None);
    assert_eq!(windows.get(WindowId(4)).unwrap().parent, None);
    assert_eq!(windows.drawn().len(), 2);
    assert_eq!(windows.broken(), None);
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    windows.open(WindowId(1)).unwrap();
    assert_eq!(windows.open(WindowId(1)), Err(Refused::Known));
    assert_eq!(
        windows.sized(WindowId(2), Some(size(1, 1))),
        Err(Refused::Unknown)
    );
    assert_eq!(windows.sized(WindowId(2), None), Err(Refused::Unknown));
    assert_eq!(
        windows.sized(WindowId(1), Some(size(0, 5))),
        Err(Refused::Empty)
    );
    assert_eq!(
        windows.sized(WindowId(1), Some(size(5, 0))),
        Err(Refused::Empty)
    );
    assert_eq!(windows.room(WindowId(2)), None);
    assert_eq!(windows.len(), 1);
    assert_eq!(windows.get(WindowId(1)).unwrap().size, None);
    for id in 2..=u64::try_from(WINDOWS).unwrap() {
        windows.open(WindowId(id)).unwrap();
    }
    assert_eq!(windows.len(), WINDOWS);
    assert_eq!(windows.open(WindowId(0)), Err(Refused::Full));
    windows.close(WindowId(9)).unwrap();
    windows.open(WindowId(0)).unwrap();
    assert!(!windows.is_empty());
    assert_eq!(windows.broken(), None);
}

#[test]
fn the_largest_sizes_and_the_farthest_screens_break_nothing() {
    let far = i32::MAX;
    let mut windows = with(&[spot(1, far, far, u32::MAX, u32::MAX)]);
    shows(&mut windows, 1, u32::MAX, 1);
    shows(&mut windows, 2, 1, u32::MAX);
    assert_eq!(drawn(&windows, 1), Some((1, far, far, u32::MAX, 1)));
    windows.screens(&[spot(1, i32::MIN, i32::MIN, 1, 1)]);
    assert_eq!(
        drawn(&windows, 2),
        Some((1, i32::MIN, i32::MIN, 1, u32::MAX))
    );
    assert_eq!(asked(&windows, 2), Some(size(1, 1)));
    assert_eq!(windows.broken(), None);
}

#[test]
fn screens_are_taken_once_each_in_the_order_of_their_places() {
    let mut lit: Vec<Spot> = (1..=20u32)
        .rev()
        .map(|n| spot(u64::from(n), 0, 0, 100 * n, 100))
        .collect();
    lit.push(spot(0, 0, 0, 0, 100));
    lit.push(spot(21, 0, 0, 100, 0));
    lit.push(spot(3, 9, 9, 9, 9));
    let mut windows = with(&lit);
    let places: Vec<u64> = windows.lit().iter().map(|spot| spot.place.0).collect();
    assert_eq!(places, (1..=16).collect::<Vec<u64>>());
    assert_eq!(windows.lit()[2].size, size(300, 100));
    shows(&mut windows, 1, 50, 50);
    assert_eq!(drawn(&windows, 1), Some((1, 25, 25, 50, 50)));
}

pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    pub(super) fn length(&mut self) -> u32 {
        let lengths = [1, 300, 640, 800, 1000, 1001, 1920, 5000];
        lengths[usize::try_from(self.roll(8)).unwrap()] + u32::try_from(self.roll(3)).unwrap()
    }

    fn bound(&mut self) -> u32 {
        match self.roll(4) {
            0 => self.length(),
            _ => 0,
        }
    }
}

fn inside(at: i32, size: u32, room: u32) -> bool {
    at >= 0 && i64::from(at) + i64::from(size) <= i64::from(room)
}

pub(super) fn sound(windows: &Windows, context: &str) {
    assert_eq!(windows.broken(), None, "{context}");
    let stack = windows.stack();
    let drawn = windows.drawn();
    let showing = stack
        .iter()
        .filter(|window| window.size.is_some() && !window.hidden)
        .count();
    if windows.lit().is_empty() {
        assert_eq!(drawn, [], "{context}");
        assert_eq!(windows.popups(), [], "{context}");
    } else {
        assert_eq!(drawn.len(), showing + windows.popups().len(), "{context}");
    }
    let mut under = None;
    let mut open = Vec::new();
    for part in drawn.iter().map(|drawn| drawn.part) {
        match part {
            Part::Window(id) => {
                under = Some(id);
                open.clear();
            }
            Part::Popup(id) => {
                let popup = windows
                    .popups()
                    .iter()
                    .find(|popup| popup.id == id)
                    .unwrap();
                assert_eq!(Some(popup.owner), under.map(Owner::Window), "{context}");
                match popup.above {
                    Part::Window(above) => assert_eq!(Some(above), under, "{context}"),
                    Part::Popup(above) => assert!(open.contains(&above), "{context}"),
                    Part::Panel(_) => panic!("a popup over a panel: {context}"),
                }
                open.push(id);
            }
            Part::Panel(_) => panic!("a panel nobody opened: {context}"),
        }
    }
    for (index, window) in stack.iter().enumerate() {
        if let Some(parent) = window.parent {
            let below = stack.iter().position(|other| other.id == parent);
            assert!(below.is_some_and(|below| below < index), "{context}");
        }
        let Some(size) = window.size else {
            assert_eq!((window.place, window.asked), (None, None), "{context}");
            continue;
        };
        if window.place.is_some() && windows.lit().is_empty() {
            continue;
        }
        let room = windows.room(window.id).unwrap();
        if let Some(parent) = window.parent {
            let parent = windows.get(parent).unwrap();
            assert!(parent.size.is_some(), "{context}");
        }
        if let Some((on, at)) = window.place {
            let screen = windows.lit().iter().find(|spot| spot.place == on);
            assert_eq!(screen.is_none(), windows.lit().is_empty(), "{context}");
            if let Some(screen) = screen {
                assert_eq!(screen.size, room, "{context}");
            }
            for (at, size, room) in [
                (at.x, size.width, room.width),
                (at.y, size.height, room.height),
            ] {
                assert!(
                    inside(at, size, room) || (size > room && at == 0),
                    "{context}: {window:?}"
                );
            }
        }
        if let Some(asked) = window.asked {
            for (asked, room, least, most) in [
                (
                    asked.width,
                    room.width,
                    window.least.width,
                    window.most.width,
                ),
                (
                    asked.height,
                    room.height,
                    window.least.height,
                    window.most.height,
                ),
            ] {
                assert!(asked >= 1 && asked >= least, "{context}: {window:?}");
                assert!(asked <= room || asked == least, "{context}: {window:?}");
                assert!(
                    most == 0 || asked <= most || asked == least,
                    "{context}: {window:?}"
                );
            }
        } else {
            let fits = size.width <= room.width && size.height <= room.height;
            assert!(fits, "{context}: {window:?}");
        }
    }
}

fn others_stay(before: &Windows, after: &Windows, touched: &[WindowId], context: &str) {
    let rest = |windows: &Windows| -> Vec<Window> {
        windows
            .stack()
            .iter()
            .filter(|window| !touched.contains(&window.id))
            .copied()
            .collect()
    };
    assert_eq!(rest(before), rest(after), "{context}");
}

fn popups_follow(before: &Windows, after: &Windows, dismissed: &[PopupId], context: &str) {
    let mut stays = Vec::new();
    let mut goes = Vec::new();
    for popup in before.popups() {
        let place = |windows: &Windows| {
            let lit = |on: PlaceId| windows.lit().iter().any(|spot| spot.place == on);
            let Owner::Window(window) = popup.owner else {
                return None;
            };
            let window = windows.get(window)?;
            Some(window.place.filter(|(on, _)| lit(*on)))
        };
        let parent_goes = matches!(popup.above, Part::Popup(above) if goes.contains(&above));
        if place(after).is_some() && place(before) == place(after) && !parent_goes {
            stays.push(*popup);
        } else {
            goes.push(popup.id);
        }
    }
    goes.sort();
    assert_eq!(after.popups(), stays, "{context}");
    assert_eq!(dismissed, goes, "{context}");
}

fn asks_are_news(before: &Windows, after: &Windows, asks: &[Ask], context: &str) {
    let mut changed = Vec::new();
    for window in after.stack() {
        let was = before.get(window.id).and_then(|window| window.asked);
        if let Some(size) = window.asked.filter(|asked| Some(*asked) != was) {
            changed.push(Ask {
                window: window.id,
                size,
            });
        }
    }
    assert_eq!(asks, changed, "{context}");
}

#[test]
fn whatever_apps_and_screens_do_every_window_keeps_to_the_rules() {
    let mut shown = 0u32;
    let mut asks_seen = 0u32;
    let mut waited = 0u32;
    let mut rescued = 0u32;
    let mut kept = 0u32;
    let mut refused = 0u32;
    let mut dismissed = 0u32;
    let mut popped = 0u32;
    let mut deep = 0u32;
    let mut cycled = 0u32;
    let mut sent = 0u32;
    for seed in 1..=600u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut windows = Windows::new();
        let mut next = 0u64;
        let mut next_popup = 0u64;
        for step in 0..120 {
            let before = windows.clone();
            let known: Vec<WindowId> = before.stack().iter().map(|window| window.id).collect();
            let pick = |dice: &mut Dice| -> WindowId {
                if known.is_empty() || dice.roll(12) == 0 {
                    WindowId(1_000 + dice.roll(3))
                } else {
                    known[usize::try_from(dice.roll(known.len() as u64)).unwrap()]
                }
            };
            let what = dice.roll(22);
            let context = format!("seed {seed} step {step} op {what}: {before:?}");
            match what {
                0..=2 => {
                    next += 1;
                    windows.open(WindowId(next)).unwrap();
                    assert_eq!(windows.open(WindowId(next)), Err(Refused::Known));
                    others_stay(&before, &windows, &[WindowId(next)], &context);
                    assert_eq!(windows.stack().last().unwrap().id, WindowId(next));
                }
                3..=6 => {
                    let id = pick(&mut dice);
                    let new = match dice.roll(8) {
                        0 => None,
                        _ => Some(size(dice.length(), dice.length())),
                    };
                    match windows.sized(id, new) {
                        Err(error) => {
                            assert_eq!(error, Refused::Unknown, "{context}");
                            assert_eq!(before, windows, "{context}");
                            refused += 1;
                        }
                        Ok(told) => {
                            let asks = told.asks;
                            popups_follow(&before, &windows, &told.dismissed, &context);
                            dismissed += u32::try_from(told.dismissed.len()).unwrap();
                            asks_seen += u32::try_from(asks.len()).unwrap();
                            asks_are_news(&before, &windows, &asks, &context);
                            let was = *before.get(id).unwrap();
                            let now = *windows.get(id).unwrap();
                            assert_eq!(now.size, new, "{context}");
                            match (was.size, new) {
                                (None, Some(_)) => {
                                    shown += 1;
                                    let family: Vec<WindowId> = windows
                                        .stack()
                                        .iter()
                                        .skip_while(|window| window.id != id)
                                        .map(|window| window.id)
                                        .collect();
                                    let mut line = vec![id];
                                    for window in before.stack() {
                                        if window.parent.is_some_and(|p| line.contains(&p)) {
                                            line.push(window.id);
                                        }
                                    }
                                    assert_eq!(family, line, "{context}");
                                    let rest = |windows: &Windows| -> Vec<Window> {
                                        windows
                                            .stack()
                                            .iter()
                                            .filter(|window| !line.contains(&window.id))
                                            .copied()
                                            .collect()
                                    };
                                    assert_eq!(rest(&before), rest(&windows), "{context}");
                                    if drawn(&windows, id.0).is_none() {
                                        waited += 1;
                                    }
                                }
                                (Some(_), Some(_))
                                    if was.place.is_some() && windows.lit().is_empty() =>
                                {
                                    assert_eq!(Window { size: new, ..was }, now, "{context}");
                                    others_stay(&before, &windows, &[id], &context);
                                }
                                (Some(old), Some(new)) => {
                                    others_stay(&before, &windows, &[id], &context);
                                    assert_eq!(order(&before), order(&windows), "{context}");
                                    let (was_at, now_at) = (was.place, now.place);
                                    assert_eq!(
                                        was_at.map(|(on, _)| on),
                                        now_at.map(|(on, _)| on),
                                        "{context}"
                                    );
                                    if let (Some((_, was_at)), Some((_, now_at))) = (was_at, now_at)
                                    {
                                        let room = windows.room(id).unwrap();
                                        if inside(was_at.x, new.width, room.width) {
                                            assert_eq!(was_at.x, now_at.x, "{context}");
                                        }
                                        if inside(was_at.y, new.height, room.height) {
                                            assert_eq!(was_at.y, now_at.y, "{context}");
                                        }
                                        if old == new {
                                            assert_eq!(was, now, "{context}");
                                        }
                                    }
                                }
                                (None, None) => assert_eq!(before, windows, "{context}"),
                                (Some(_), None) => {
                                    assert_eq!(order(&before), order(&windows), "{context}");
                                    for window in windows.stack() {
                                        assert_ne!(window.parent, Some(id), "{context}");
                                    }
                                }
                            }
                        }
                    }
                }
                7 => {
                    let id = pick(&mut dice);
                    let gone = windows.close(id);
                    assert_eq!(gone.is_ok(), before.get(id).is_some(), "{context}");
                    if let Ok(told) = gone {
                        assert_eq!(told.asks, [], "{context}");
                        popups_follow(&before, &windows, &told.dismissed, &context);
                        dismissed += u32::try_from(told.dismissed.len()).unwrap();
                    }
                    assert_eq!(windows.get(id), None, "{context}");
                    let left = |windows: &Windows| -> Vec<(WindowId, Option<Size>)> {
                        windows
                            .stack()
                            .iter()
                            .filter(|window| window.id != id)
                            .map(|window| (window.id, window.size))
                            .collect()
                    };
                    assert_eq!(left(&before), left(&windows), "{context}");
                }
                8 => {
                    let id = pick(&mut dice);
                    let least = size(dice.bound(), dice.bound());
                    let most = size(dice.bound(), dice.bound());
                    match windows.bounds(id, least, most) {
                        Err(_) => {
                            assert_eq!(before, windows, "{context}");
                            refused += 1;
                        }
                        Ok(told) => {
                            let asks = told.asks;
                            popups_follow(&before, &windows, &told.dismissed, &context);
                            dismissed += u32::try_from(told.dismissed.len()).unwrap();
                            asks_seen += u32::try_from(asks.len()).unwrap();
                            asks_are_news(&before, &windows, &asks, &context);
                            others_stay(&before, &windows, &[id], &context);
                            assert_eq!(order(&before), order(&windows), "{context}");
                        }
                    }
                }
                9 => {
                    let id = pick(&mut dice);
                    let parent = match dice.roll(5) {
                        0 => None,
                        _ => Some(pick(&mut dice)),
                    };
                    match windows.parent(id, parent) {
                        Err(_) => {
                            assert_eq!(before, windows, "{context}");
                            refused += 1;
                        }
                        Ok(()) => {
                            let parent = parent.filter(|parent| {
                                before
                                    .get(*parent)
                                    .is_some_and(|parent| parent.size.is_some())
                            });
                            assert_eq!(before.popups(), windows.popups(), "{context}");
                            assert_eq!(windows.get(id).unwrap().parent, parent, "{context}");
                            assert_eq!(windows.drawn().len(), before.drawn().len(), "{context}");
                        }
                    }
                }
                10 => {
                    let id = pick(&mut dice);
                    let raised = windows.raise(id);
                    assert_eq!(raised, before.get(id).is_some(), "{context}");
                    if raised {
                        let mut line = vec![id];
                        for window in before.stack() {
                            if window.parent.is_some_and(|p| line.contains(&p)) {
                                line.push(window.id);
                            }
                        }
                        let mut wanted: Vec<WindowId> = before
                            .stack()
                            .iter()
                            .map(|window| window.id)
                            .filter(|id| !line.contains(id))
                            .collect();
                        wanted.extend(line);
                        let got: Vec<WindowId> =
                            windows.stack().iter().map(|window| window.id).collect();
                        assert_eq!(got, wanted, "{context}");
                    }
                    let sorted = |windows: &Windows| -> Vec<Window> {
                        let mut all = windows.stack().to_vec();
                        all.sort_by_key(|window| window.id);
                        all
                    };
                    assert_eq!(sorted(&before), sorted(&windows), "{context}");
                    assert_eq!(before.popups(), windows.popups(), "{context}");
                }
                14..=16 => {
                    let above = match (before.popups().len() as u64, dice.roll(3)) {
                        (0, _) | (_, 0) => Part::Window(pick(&mut dice)),
                        (some, _) => {
                            let at = usize::try_from(dice.roll(some + 1)).unwrap();
                            Part::Popup(before.popups().get(at).map_or(PopupId(0), |p| p.id))
                        }
                    };
                    next_popup += 1;
                    let rect = Rect {
                        at: Point {
                            x: i32::try_from(dice.roll(400)).unwrap() - 200,
                            y: i32::try_from(dice.roll(400)).unwrap() - 200,
                        },
                        size: size(dice.length(), dice.length()),
                    };
                    let room = windows.within(above);
                    match windows.pop(PopupId(next_popup), above, rect) {
                        Err(error) => {
                            assert_eq!(before, windows, "{context}");
                            assert_eq!(room.is_none(), error != Refused::Full, "{context}");
                            refused += 1;
                        }
                        Ok(()) => {
                            popped += 1;
                            let room = room.unwrap();
                            assert_eq!(
                                windows.pop(PopupId(next_popup), above, rect),
                                Err(Refused::Known)
                            );
                            let new = *windows.popups().last().unwrap();
                            assert_eq!(new.id, PopupId(next_popup), "{context}");
                            assert_eq!(
                                before.popups(),
                                &windows.popups()[..before.popups().len()],
                                "{context}"
                            );
                            assert_eq!(before.stack(), windows.stack(), "{context}");
                            let find = |part: Part| {
                                windows.drawn().into_iter().find(|drawn| drawn.part == part)
                            };
                            let parent = find(above).unwrap();
                            let own = find(Part::Popup(new.id)).unwrap();
                            assert_eq!(own.size, rect.size, "{context}");
                            assert_eq!(own.at.x, parent.at.x + rect.at.x, "{context}");
                            assert_eq!(own.at.y, parent.at.y + rect.at.y, "{context}");
                            let screen = windows.lit().iter().find(|s| s.place == own.on).unwrap();
                            assert_eq!(room.size, screen.size, "{context}");
                            assert_eq!(parent.at.x + room.at.x, screen.at.x, "{context}");
                            assert_eq!(parent.at.y + room.at.y, screen.at.y, "{context}");
                            if matches!(above, Part::Popup(_)) {
                                deep += 1;
                            }
                        }
                    }
                }
                20 => {
                    let lowest = before.drawn().iter().find_map(|drawn| match drawn.part {
                        Part::Window(id) => Some(id),
                        Part::Popup(_) | Part::Panel(_) => None,
                    });
                    assert_eq!(windows.next_up(), lowest, "{context}");
                    let mut wanted = before.clone();
                    if let Some(lowest) = lowest {
                        assert!(wanted.raise(lowest), "{context}");
                        cycled += 1;
                    }
                    assert_eq!(windows, wanted, "{context}");
                }
                21 => {
                    let id = pick(&mut dice);
                    let seen = before
                        .drawn()
                        .into_iter()
                        .find(|d| d.part == Part::Window(id));
                    match (windows.onward(id), before.get(id), seen) {
                        (Err(Refused::Unknown), None, _)
                        | (Err(Refused::Unseen), Some(_), None) => {
                            assert_eq!(before, windows, "{context}");
                            refused += 1;
                        }
                        (Ok(told), Some(_), Some(seen)) => {
                            popups_follow(&before, &windows, &told.dismissed, &context);
                            dismissed += u32::try_from(told.dismissed.len()).unwrap();
                            asks_are_news(&before, &windows, &told.asks, &context);
                            assert_eq!(order(&before), order(&windows), "{context}");
                            let places: Vec<PlaceId> =
                                windows.lit().iter().map(|spot| spot.place).collect();
                            let to = places
                                .iter()
                                .find(|place| **place > seen.on)
                                .or(places.first())
                                .copied()
                                .unwrap();
                            let mut family = vec![id];
                            for window in before.stack() {
                                if window.parent.is_some_and(|p| family.contains(&p)) {
                                    family.push(window.id);
                                }
                            }
                            if to == seen.on {
                                assert_eq!(before, windows, "{context}");
                                assert_eq!(told, Told::default(), "{context}");
                            } else {
                                sent += 1;
                                others_stay(&before, &windows, &family, &context);
                                let room = windows.lit().iter().find(|s| s.place == to).unwrap();
                                for (was, now) in before.stack().iter().zip(windows.stack()) {
                                    if !family.contains(&was.id) {
                                        continue;
                                    }
                                    assert_eq!(
                                        (was.size, was.parent, was.least, was.most),
                                        (now.size, now.parent, now.least, now.most),
                                        "{context}"
                                    );
                                    let Some((on, at)) = now.place else {
                                        assert_eq!(was.place, None, "{context}");
                                        continue;
                                    };
                                    assert_eq!(on, to, "{context}");
                                    let size = now.size.unwrap();
                                    for (at, size, room) in [
                                        (at.x, size.width, room.size.width),
                                        (at.y, size.height, room.size.height),
                                    ] {
                                        let middle = if size > room {
                                            0
                                        } else {
                                            i32::try_from((room - size) / 2).unwrap()
                                        };
                                        assert_eq!(at, middle, "{context}");
                                    }
                                }
                            }
                        }
                        other => panic!("{context}: {other:?}"),
                    }
                }
                17 => {
                    let count = before.popups().len() as u64;
                    let id = match count {
                        0 => PopupId(0),
                        _ => before.popups()[usize::try_from(dice.roll(count)).unwrap()].id,
                    };
                    let rect = Rect {
                        at: Point {
                            x: i32::try_from(dice.roll(400)).unwrap() - 200,
                            y: i32::try_from(dice.roll(400)).unwrap() - 200,
                        },
                        size: size(dice.length(), dice.length()),
                    };
                    let spots = |windows: &Windows| -> Vec<(Part, Point)> {
                        windows.drawn().iter().map(|d| (d.part, d.at)).collect()
                    };
                    match windows.moved(id, rect) {
                        Err(error) => {
                            assert_eq!((error, count), (Refused::Unknown, 0), "{context}");
                            assert_eq!(before, windows, "{context}");
                        }
                        Ok(()) => {
                            assert_eq!(before.stack(), windows.stack(), "{context}");
                            let was = *before.popups().iter().find(|p| p.id == id).unwrap();
                            let by = |spots: Vec<(Part, Point)>, part: Part| {
                                spots.into_iter().find(|(p, _)| *p == part).unwrap().1
                            };
                            let parent = by(spots(&windows), was.above);
                            let own = by(spots(&windows), Part::Popup(id));
                            assert_eq!(
                                (own.x, own.y),
                                (parent.x + rect.at.x, parent.y + rect.at.y),
                                "{context}"
                            );
                            let old = by(spots(&before), Part::Popup(id));
                            let shift = (own.x - old.x, own.y - old.y);
                            let mut family = vec![id];
                            for (was, now) in before.popups().iter().zip(windows.popups()) {
                                assert_eq!(
                                    (was.id, was.above, was.owner),
                                    (now.id, now.above, now.owner),
                                    "{context}"
                                );
                                let inside =
                                    matches!(was.above, Part::Popup(a) if family.contains(&a));
                                if inside {
                                    family.push(was.id);
                                }
                                let moved = (now.at.x - was.at.x, now.at.y - was.at.y);
                                if was.id == id {
                                    assert_eq!(now.size, rect.size, "{context}");
                                } else {
                                    let wanted = if inside { shift } else { (0, 0) };
                                    assert_eq!(now.size, was.size, "{context}");
                                    assert_eq!(moved, wanted, "{context}");
                                }
                            }
                            assert_eq!(before.popups().len(), windows.popups().len());
                        }
                    }
                }
                18 => {
                    let count = before.popups().len() as u64;
                    let id = match count {
                        0 => PopupId(0),
                        _ => before.popups()[usize::try_from(dice.roll(count)).unwrap()].id,
                    };
                    match windows.closed(id) {
                        Err(error) => {
                            assert_eq!((error, count), (Refused::Unknown, 0), "{context}");
                            assert_eq!(before, windows, "{context}");
                        }
                        Ok(gone) => {
                            assert_eq!(before.stack(), windows.stack(), "{context}");
                            let mut family = vec![id];
                            for popup in before.popups() {
                                if matches!(popup.above, Part::Popup(a) if family.contains(&a)) {
                                    family.push(popup.id);
                                }
                            }
                            let left: Vec<Popup> = before
                                .popups()
                                .iter()
                                .filter(|popup| !family.contains(&popup.id))
                                .copied()
                                .collect();
                            assert_eq!(windows.popups(), left, "{context}");
                            family.retain(|one| *one != id);
                            family.sort();
                            assert_eq!(gone, family, "{context}");
                            dismissed += u32::try_from(gone.len()).unwrap();
                        }
                    }
                }
                _ => {
                    let count = dice.roll(4);
                    let lit: Vec<Spot> = (0..count)
                        .map(|_| {
                            let place = 1 + dice.roll(4);
                            spot(
                                place,
                                i32::try_from(dice.roll(4_000)).unwrap() - 2_000,
                                i32::try_from(dice.roll(4_000)).unwrap() - 2_000,
                                dice.length(),
                                dice.length(),
                            )
                        })
                        .collect();
                    let told = windows.screens(&lit);
                    let asks = told.asks;
                    popups_follow(&before, &windows, &told.dismissed, &context);
                    dismissed += u32::try_from(told.dismissed.len()).unwrap();
                    asks_seen += u32::try_from(asks.len()).unwrap();
                    asks_are_news(&before, &windows, &asks, &context);
                    assert_eq!(order(&before), order(&windows), "{context}");
                    let lit = |on: PlaceId| windows.lit().iter().find(|spot| spot.place == on);
                    let first = before
                        .stack()
                        .iter()
                        .filter_map(|window| window.place)
                        .find_map(|(on, _)| lit(on))
                        .or(windows.lit().first())
                        .copied();
                    for (was, now) in before.stack().iter().zip(windows.stack()) {
                        assert_eq!(
                            (was.size, was.parent, was.least, was.most),
                            (now.size, now.parent, now.least, now.most),
                            "{context}"
                        );
                        let Some(size) = now.size else {
                            continue;
                        };
                        let stayed = was.place.and_then(|(on, at)| {
                            let screen = windows.lit().iter().find(|spot| spot.place == on)?;
                            Some((on, at, screen.size))
                        });
                        match (stayed, first, now.place) {
                            (Some((on, at, room)), _, Some((now_on, now_at))) => {
                                assert_eq!(on, now_on, "{context}");
                                if inside(at.x, size.width, room.width) {
                                    assert_eq!(at.x, now_at.x, "{context}");
                                }
                                if inside(at.y, size.height, room.height) {
                                    assert_eq!(at.y, now_at.y, "{context}");
                                }
                                kept += 1;
                            }
                            (None, Some(first), Some((now_on, now_at))) => {
                                assert_eq!(first.place, now_on, "{context}");
                                for (at, size, room) in [
                                    (now_at.x, size.width, first.size.width),
                                    (now_at.y, size.height, first.size.height),
                                ] {
                                    let middle = if size > room {
                                        0
                                    } else {
                                        i32::try_from((room - size) / 2).unwrap()
                                    };
                                    assert_eq!(at, middle, "{context}");
                                }
                                rescued += 1;
                            }
                            (None, None, place) => assert_eq!(place, was.place, "{context}"),
                            other => panic!("{context}: {other:?}"),
                        }
                    }
                }
            }
            sound(&windows, &context);
        }
    }
    for seen in [
        shown, asks_seen, waited, rescued, kept, refused, dismissed, popped, deep, cycled, sent,
    ] {
        assert!(
            seen > 200,
            "{shown} {asks_seen} {waited} {rescued} {kept} {refused} {dismissed} {popped} {deep} {cycled} {sent}"
        );
    }
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        at: Point { x, y },
        size: size(width, height),
    }
}

fn parts(windows: &Windows) -> Vec<(Part, i32, i32, u32, u32)> {
    windows
        .drawn()
        .into_iter()
        .map(|d| (d.part, d.at.x, d.at.y, d.size.width, d.size.height))
        .collect()
}

const W1: Part = Part::Window(WindowId(1));
const W2: Part = Part::Window(WindowId(2));
const P1: Part = Part::Popup(PopupId(1));
const P2: Part = Part::Popup(PopupId(2));
const P3: Part = Part::Popup(PopupId(3));

#[test]
fn a_popup_is_drawn_above_its_window_and_below_the_next_window() {
    let mut windows = with(&[spot(1, 100, 50, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 200, 100);
    assert_eq!(windows.within(W1), Some(rect(-300, -250, 1000, 800)));
    windows.pop(PopupId(1), W1, rect(10, 20, 50, 60)).unwrap();
    assert_eq!(windows.within(P1), Some(rect(-310, -270, 1000, 800)));
    windows.pop(PopupId(2), P1, rect(50, 0, 30, 30)).unwrap();
    windows.pop(PopupId(3), W2, rect(-5, -6, 7, 8)).unwrap();
    assert_eq!(
        parts(&windows),
        [
            (W1, 400, 300, 400, 300),
            (P1, 410, 320, 50, 60),
            (P2, 460, 320, 30, 30),
            (W2, 500, 400, 200, 100),
            (P3, 495, 394, 7, 8),
        ]
    );
    windows.raise(WindowId(1));
    let order: Vec<Part> = windows.drawn().iter().map(|drawn| drawn.part).collect();
    assert_eq!(order, [W2, P3, W1, P1, P2]);
    windows.screens(&[spot(1, 0, 0, 1000, 800)]);
    assert_eq!(parts(&windows)[4], (P2, 360, 270, 30, 30));
    assert_eq!(windows.broken(), None);
}

#[test]
fn two_rectangles_share_what_lies_in_both() {
    let one = rect(-10, 0, 100, 50);
    assert_eq!(
        one.shared_with(rect(0, 10, 500, 500)),
        Some(rect(0, 10, 90, 40))
    );
    assert_eq!(one.shared_with(rect(0, 10, 5, 5)), Some(rect(0, 10, 5, 5)));
    assert_eq!(one.shared_with(rect(90, 0, 5, 5)), None);
    assert_eq!(one.shared_with(rect(0, 80, 5, 5)), None);
}

#[test]
fn what_is_left_of_a_rectangle_lies_around_the_other_one() {
    let one = rect(-10, 0, 100, 50);
    assert_eq!(one.without(rect(90, 0, 5, 5)), [one]);
    assert_eq!(one.without(rect(-20, -5, 200, 200)), []);
    let around = one.without(rect(0, 10, 20, 30));
    let parts = [
        rect(-10, 0, 100, 10),
        rect(-10, 10, 10, 30),
        rect(20, 10, 70, 30),
        rect(-10, 40, 100, 10),
    ];
    assert_eq!(around, parts);
    assert_eq!(one.without(rect(-10, 0, 60, 50)), [rect(50, 0, 40, 50)]);
}

#[test]
fn a_popup_says_where_it_lies_over_its_window() {
    let mut windows = with(&[spot(1, 100, 50, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    windows.pop(PopupId(1), W1, rect(10, 20, 50, 60)).unwrap();
    windows.pop(PopupId(2), P1, rect(50, -30, 30, 30)).unwrap();
    let over: Vec<Point> = windows
        .popups()
        .iter()
        .map(Popup::over_its_window)
        .collect();
    assert_eq!(over, [Point { x: 10, y: 20 }, Point { x: 60, y: -10 }]);
}

#[test]
fn a_popup_that_is_put_elsewhere_takes_the_popups_on_it_along() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    windows.pop(PopupId(1), W1, rect(10, 20, 50, 60)).unwrap();
    windows.pop(PopupId(2), P1, rect(50, 0, 30, 30)).unwrap();
    windows.pop(PopupId(3), W1, rect(0, 0, 5, 5)).unwrap();
    windows.moved(PopupId(1), rect(-40, 70, 51, 61)).unwrap();
    assert_eq!(
        parts(&windows)[1..],
        [
            (P1, 260, 320, 51, 61),
            (P2, 310, 320, 30, 30),
            (P3, 300, 250, 5, 5),
        ]
    );
    assert_eq!(
        windows.moved(PopupId(9), rect(0, 0, 1, 1)),
        Err(Refused::Unknown)
    );
    assert_eq!(
        windows.moved(PopupId(1), rect(0, 0, 0, 1)),
        Err(Refused::Empty)
    );
    assert_eq!(
        windows.moved(PopupId(1), rect(0, 0, 1, 0)),
        Err(Refused::Empty)
    );
    assert_eq!(parts(&windows)[1], (P1, 260, 320, 51, 61));
    assert_eq!(windows.broken(), None);
}

#[test]
fn popups_far_out_of_reach_keep_their_distance_when_they_come_back() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    let at = |windows: &Windows, popup: usize| {
        let popup = windows.popups()[popup];
        (popup.at.x, popup.at.y)
    };
    windows
        .pop(PopupId(1), W1, rect(i32::MIN, i32::MAX - 7, 50, 60))
        .unwrap();
    windows.pop(PopupId(2), P1, rect(20, 20, 30, 30)).unwrap();
    windows.pop(PopupId(3), P2, rect(-5, 9, 30, 30)).unwrap();
    assert_eq!(at(&windows, 1), (i32::MIN + 20, i32::MAX));
    assert_eq!(
        windows.within(P2).unwrap().at,
        Point {
            x: i32::MAX - 319,
            y: i32::MIN
        }
    );
    windows.moved(PopupId(1), rect(10, 0, 50, 60)).unwrap();
    assert_eq!(at(&windows, 0), (10, 0));
    assert_eq!(at(&windows, 1), (30, 20));
    assert_eq!(at(&windows, 2), (25, 29));
    assert_eq!(
        parts(&windows)[1..],
        [
            (P1, 310, 250, 50, 60),
            (P2, 330, 270, 30, 30),
            (P3, 325, 279, 30, 30),
        ]
    );
    assert_eq!(windows.within(P2).unwrap().at, Point { x: -330, y: -270 });
    windows
        .moved(PopupId(1), rect(i32::MAX, i32::MIN, 50, 60))
        .unwrap();
    windows
        .moved(PopupId(2), rect(i32::MAX, i32::MIN, 30, 30))
        .unwrap();
    assert_eq!(at(&windows, 2), (i32::MAX, i32::MIN));
    windows.moved(PopupId(2), rect(1, 2, 30, 30)).unwrap();
    windows.moved(PopupId(1), rect(0, 0, 50, 60)).unwrap();
    assert_eq!(at(&windows, 1), (1, 2));
    assert_eq!(at(&windows, 2), (-4, 11));
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_popup_that_closes_takes_the_popups_on_it_with_it() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    shows(&mut windows, 1, 400, 300);
    for (id, above) in [(1, W1), (2, P1), (3, P2), (4, W1), (5, P1)] {
        windows.pop(PopupId(id), above, rect(0, 0, 5, 5)).unwrap();
    }
    assert_eq!(windows.closed(PopupId(2)), Ok(vec![PopupId(3)]));
    assert_eq!(windows.closed(PopupId(2)), Err(Refused::Unknown));
    assert_eq!(windows.closed(PopupId(1)), Ok(vec![PopupId(5)]));
    let left: Vec<PopupId> = windows.popups().iter().map(|popup| popup.id).collect();
    assert_eq!(left, [PopupId(4)]);
    assert_eq!(windows.closed(PopupId(4)), Ok(vec![]));
    assert_eq!(windows.drawn().len(), 1);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_that_goes_or_moves_has_its_popups_dismissed() {
    let lit = [spot(1, 0, 0, 1000, 800)];
    let fresh = |count: u64| {
        let mut windows = with(&lit);
        shows(&mut windows, 1, 400, 300);
        shows(&mut windows, 2, 400, 300);
        for id in 1..=count {
            let above = [W1, P1, W2][usize::try_from(id - 1).unwrap()];
            windows.pop(PopupId(id), above, rect(0, 0, 5, 5)).unwrap();
        }
        windows
    };
    let both = vec![PopupId(1), PopupId(2)];
    let all = vec![PopupId(1), PopupId(2), PopupId(3)];
    let mut windows = fresh(3);
    assert_eq!(windows.close(WindowId(1)).unwrap().dismissed, both);
    assert_eq!(windows.popups().len(), 1);
    let mut windows = fresh(3);
    assert_eq!(windows.sized(WindowId(1), None).unwrap().dismissed, both);
    let mut windows = fresh(3);
    let told = windows.sized(WindowId(1), Some(size(700, 300))).unwrap();
    assert_eq!(told.dismissed, []);
    let told = windows.sized(WindowId(1), Some(size(701, 300))).unwrap();
    assert_eq!(told.dismissed, both);
    assert_eq!(windows.broken(), None);
    let mut windows = fresh(3);
    assert_eq!(
        windows.screens(&[spot(1, 70, 70, 2000, 2000)]).dismissed,
        []
    );
    assert_eq!(windows.screens(&[spot(1, 0, 0, 699, 2000)]).dismissed, all);
    let mut windows = fresh(3);
    let far = [spot(1, 0, 0, 1000, 800), spot(2, 0, 0, 1000, 800)];
    assert_eq!(windows.screens(&far).dismissed, []);
    assert_eq!(windows.screens(&far[1..]).dismissed, all);
    let mut windows = fresh(3);
    assert_eq!(windows.screens(&[]).dismissed, all);
    assert_eq!(windows.popups(), []);
    assert_eq!(windows.broken(), None);
    let mut windows = fresh(2);
    let told = windows.bounds(WindowId(1), size(1200, 0), none()).unwrap();
    assert_eq!(told.dismissed, []);
    windows.sized(WindowId(1), Some(size(1200, 300))).unwrap();
    assert_eq!(windows.popups(), []);
}

#[test]
fn the_next_window_is_the_lowest_one_drawn_and_it_comes_up_with_its_children() {
    let mut windows = with(&[spot(1, 0, 0, 1000, 800)]);
    assert_eq!(windows.next_up(), None);
    windows.open(WindowId(9)).unwrap();
    assert_eq!(windows.next_up(), None);
    shows(&mut windows, 1, 400, 300);
    shows(&mut windows, 2, 400, 300);
    shows(&mut windows, 3, 200, 100);
    windows.parent(WindowId(3), Some(WindowId(1))).unwrap();
    assert_eq!(order(&windows), [9, 1, 2, 3]);
    assert_eq!(windows.next_up(), Some(WindowId(1)));
    assert_eq!(order(&windows), [9, 2, 1, 3]);
    assert_eq!(windows.next_up(), Some(WindowId(2)));
    assert_eq!(order(&windows), [9, 1, 3, 2]);
    windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    assert_eq!(windows.next_up(), Some(WindowId(1)));
    assert_eq!(windows.popups().len(), 1);
    assert_eq!(
        windows.screens(&[]),
        Told {
            asks: Vec::new(),
            dismissed: vec![PopupId(1)]
        }
    );
    let still = windows.clone();
    assert_eq!(windows.next_up(), None);
    assert_eq!(windows, still);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_window_sent_onward_goes_to_the_middle_of_the_next_screen_and_back_to_the_first() {
    let lit = [
        spot(1, 0, 0, 1000, 800),
        spot(2, 1000, 0, 500, 400),
        spot(4, 0, 800, 2000, 1000),
    ];
    let mut windows = with(&lit);
    assert_eq!(windows.onward(WindowId(1)), Err(Refused::Unknown));
    windows.open(WindowId(1)).unwrap();
    assert_eq!(windows.onward(WindowId(1)), Err(Refused::Unseen));
    windows.sized(WindowId(1), Some(size(600, 300))).unwrap();
    shows(&mut windows, 2, 100, 100);
    shows(&mut windows, 3, 100, 100);
    windows.parent(WindowId(3), Some(WindowId(1))).unwrap();
    windows.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    windows.pop(PopupId(2), W2, rect(0, 0, 5, 5)).unwrap();
    let before = order(&windows);
    let told = windows.onward(WindowId(1)).unwrap();
    assert_eq!(told.dismissed, [PopupId(1)]);
    assert_eq!(
        told.asks,
        [Ask {
            window: WindowId(1),
            size: size(500, 300)
        }]
    );
    assert_eq!(order(&windows), before);
    assert_eq!(drawn(&windows, 1), Some((2, 1000, 50, 600, 300)));
    assert_eq!(drawn(&windows, 3), Some((2, 1200, 150, 100, 100)));
    assert_eq!(drawn(&windows, 2), Some((1, 450, 350, 100, 100)));
    windows.sized(WindowId(1), Some(size(500, 300))).unwrap();
    assert_eq!(drawn(&windows, 1), Some((2, 1000, 50, 500, 300)));
    let told = windows.onward(WindowId(1)).unwrap();
    assert_eq!(told, Told::default());
    assert_eq!(drawn(&windows, 1), Some((4, 750, 1150, 500, 300)));
    windows.onward(WindowId(3)).unwrap();
    assert_eq!(drawn(&windows, 3), Some((1, 450, 350, 100, 100)));
    windows.onward(WindowId(1)).unwrap();
    assert_eq!(drawn(&windows, 1), Some((1, 250, 250, 500, 300)));
    assert_eq!(drawn(&windows, 3), Some((1, 450, 350, 100, 100)));
    assert_eq!(windows.broken(), None);
    let mut alone = with(&lit[..1]);
    shows(&mut alone, 1, 400, 300);
    alone.pop(PopupId(1), W1, rect(0, 0, 5, 5)).unwrap();
    let still = alone.clone();
    assert_eq!(alone.onward(WindowId(1)), Ok(Told::default()));
    assert_eq!(alone, still);
}

#[test]
fn a_popup_needs_a_window_that_is_drawn() {
    let mut windows = Windows::new();
    windows.open(WindowId(1)).unwrap();
    let small = rect(0, 0, 5, 5);
    assert_eq!(windows.within(W1), None);
    assert_eq!(windows.pop(PopupId(1), W1, small), Err(Refused::Unseen));
    windows.sized(WindowId(1), Some(size(10, 10))).unwrap();
    assert_eq!(windows.within(W1), None);
    assert_eq!(windows.pop(PopupId(1), W1, small), Err(Refused::Unseen));
    assert_eq!(windows.pop(PopupId(1), W2, small), Err(Refused::Unknown));
    assert_eq!(windows.pop(PopupId(1), P2, small), Err(Refused::Unknown));
    assert_eq!(windows.within(W2), None);
    assert_eq!(windows.within(P2), None);
    windows.screens(&[spot(1, 0, 0, 100, 100)]);
    windows.screens(&[]);
    assert!(windows.get(WindowId(1)).unwrap().place.is_some());
    assert_eq!(windows.within(W1), None);
    assert_eq!(windows.pop(PopupId(1), W1, small), Err(Refused::Unseen));
    windows.screens(&[spot(1, 0, 0, 100, 100)]);
    assert_eq!(
        windows.pop(PopupId(1), W1, rect(0, 0, 0, 5)),
        Err(Refused::Empty)
    );
    assert_eq!(
        windows.pop(PopupId(1), W1, rect(0, 0, 5, 0)),
        Err(Refused::Empty)
    );
    windows.pop(PopupId(1), W1, small).unwrap();
    assert_eq!(windows.pop(PopupId(1), W1, small), Err(Refused::Known));
    for id in 2..=u64::try_from(POPUPS).unwrap() {
        windows.pop(PopupId(id), W1, small).unwrap();
    }
    assert_eq!(windows.pop(PopupId(0), W1, small), Err(Refused::Full));
    assert_eq!(windows.popups().len(), POPUPS);
    assert_eq!(windows.broken(), None);
    let far = rect(i32::MAX, i32::MIN, u32::MAX, u32::MAX);
    windows.closed(PopupId(2)).unwrap();
    windows.pop(PopupId(2), P1, far).unwrap();
    windows.moved(PopupId(1), far).unwrap();
    assert_eq!(windows.drawn().len(), POPUPS + 1);
    assert_eq!(windows.close(WindowId(1)).unwrap().dismissed.len(), POPUPS);
}

#[test]
fn a_window_opens_on_the_main_screen_when_no_other_window_is_there() {
    let all = [
        spot(1, 0, 0, 1000, 800),
        spot(2, 1000, 0, 1000, 800),
        spot(3, 2000, 0, 1000, 800),
    ];
    let mut windows = with(&all);
    windows.main_is(Some(PlaceId(2)));
    shows(&mut windows, 1, 200, 100);
    assert_eq!(drawn(&windows, 1).unwrap().0, 2);

    windows.main_is(Some(PlaceId(3)));
    windows.screens(&all);
    assert_eq!(drawn(&windows, 1).unwrap().0, 2);
    shows(&mut windows, 2, 200, 100);
    assert_eq!(drawn(&windows, 2).unwrap().0, 2);

    windows.main_is(Some(PlaceId(3)));
    windows.screens(&[all[0], all[2]]);
    assert_eq!(drawn(&windows, 1).unwrap().0, 3);
    assert_eq!(windows.broken(), None);
}

#[test]
fn a_panel_that_names_no_screen_opens_on_the_main_one_unless_that_is_dark() {
    let on = |windows: &Windows, id: u64| {
        let mut panels = windows.panels().iter();
        panels.find(|panel| panel.id == PanelId(id)).unwrap().on
    };
    let mut windows = with(&[spot(1, 0, 0, 1000, 800), spot(2, 1000, 0, 1000, 800)]);
    windows.main_is(Some(PlaceId(2)));
    windows.open_panel(PanelId(1), None, None).unwrap();
    assert_eq!(on(&windows, 1), Some(PlaceId(2)));
    windows
        .open_panel(PanelId(2), None, Some(PlaceId(1)))
        .unwrap();
    assert_eq!(on(&windows, 2), Some(PlaceId(1)));
    windows.dark(&[PlaceId(2)]);
    windows.open_panel(PanelId(3), None, None).unwrap();
    assert_eq!(on(&windows, 3), Some(PlaceId(1)));
}
