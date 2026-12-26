use bach_model::{PlaceId, Point, Scale, Size, Spot, Turn, on_the_desktop};
use smithay::utils::{Physical, Rectangle};

use crate::wayland::Lit;

pub const SCREENS: usize = 3;
const F1: u32 = 59;
const F2: u32 = 60;
const F3: u32 = 61;
const F4: u32 = 62;
const GAP: i32 = 24;
const REFRESH: i32 = 60_000;

struct Monitor {
    port: &'static str,
    called: &'static str,
    millimetres: (u32, u32),
    pixels: Option<(i32, i32, u32)>,
}

const MONITORS: [Monitor; SCREENS] = [
    Monitor {
        port: "Stage-1",
        called: "Bach Stage as large as the window",
        millimetres: (0, 0),
        pixels: None,
    },
    Monitor {
        port: "Stage-2",
        called: "Bach Stage on its side",
        millimetres: (299, 531),
        pixels: Some((1080, 1920, 120)),
    },
    Monitor {
        port: "Stage-3",
        called: "Bach Stage 4K",
        millimetres: (597, 336),
        pixels: Some((3840, 2160, 240)),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Plug(usize),
    Crash,
}

pub fn asked(key: u32) -> Option<Asked> {
    match key {
        F1 => Some(Asked::Plug(0)),
        F2 => Some(Asked::Plug(1)),
        F3 => Some(Asked::Plug(2)),
        F4 => Some(Asked::Crash),
        _ => None,
    }
}

pub const BEGINS: &str = "the stage begins";
const PRESSED: &str = "a key was pressed";

pub struct Cues {
    prepares: bool,
    pressed: bool,
}

impl Cues {
    pub fn when(prepares: bool) -> Cues {
        Cues {
            prepares,
            pressed: false,
        }
    }

    pub fn hears(&mut self, pressed: bool, locked: bool) -> bool {
        self.pressed |= pressed && !locked && !self.prepares;
        !self.prepares
    }

    pub fn locks(&mut self, prepared: bool, no_key_is_down: bool) -> Option<&'static str> {
        if self.prepares {
            self.prepares = !prepared;
            return prepared.then_some(BEGINS);
        }
        (no_key_is_down && std::mem::take(&mut self.pressed)).then_some(PRESSED)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub screen: usize,
    pub lit: Lit,
    pub seen: Rectangle<i32, Physical>,
}

impl Stand {
    pub fn spot(&self) -> Spot {
        Spot {
            place: PlaceId(self.lit.place),
            at: self.lit.at,
            size: self.lit.size,
        }
    }

    fn holds(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let seen = self.seen.to_f64();
        let (across, down) = (
            (x - seen.loc.x) / seen.size.w,
            (y - seen.loc.y) / seen.size.h,
        );
        let within = |share: f64| (0.0..1.0).contains(&share);
        (within(across) && within(down)).then(|| {
            (
                f64::from(self.lit.at.x) + across * f64::from(self.lit.size.width),
                f64::from(self.lit.at.y) + down * f64::from(self.lit.size.height),
            )
        })
    }
}

fn nearest_scale(factor: f64) -> Scale {
    let most = f64::from(Scale::MOST.in_120ths());
    let least = f64::from(Scale::ONE.in_120ths());
    let quarters = ((factor * 4.0).round() * 30.0).clamp(least, most);
    Scale::new(quarters as u32).unwrap_or_default()
}

fn lit(screen: usize, monitor: &Monitor, window: (i32, i32), factor: f64, x: i32) -> Lit {
    let (width, height, scale) = match monitor.pixels {
        Some((width, height, scale)) => (width, height, Scale::new(scale).unwrap_or_default()),
        None => (window.0.max(1), window.1.max(1), nearest_scale(factor)),
    };
    let pixels = Size {
        width: width.unsigned_abs(),
        height: height.unsigned_abs(),
    };
    Lit {
        place: u64::try_from(screen).unwrap_or(0) + 1,
        port: monitor.port.to_string(),
        called: monitor.called.to_string(),
        millimetres: monitor.millimetres,
        width,
        height,
        refresh: REFRESH,
        at: Point { x, y: 0 },
        size: on_the_desktop(pixels, scale, Turn::Upright),
        scale: scale.in_120ths(),
        turn: Turn::Upright,
        flipped: false,
    }
}

pub fn stands(plugged: [bool; SCREENS], window: (i32, i32), factor: f64) -> Vec<Stand> {
    let mut wide = 0;
    let mut stands: Vec<Stand> = Vec::with_capacity(SCREENS);
    for (screen, (monitor, _)) in (0..)
        .zip(MONITORS.iter().zip(plugged))
        .filter(|one| one.1.1)
    {
        let lit = lit(screen, monitor, window, factor, wide);
        wide += lit.size.width.cast_signed();
        stands.push(Stand {
            screen,
            lit,
            seen: Rectangle::from_size(window.into()),
        });
    }
    if let [Stand { screen: 0, .. }] | [] = stands.as_slice() {
        return stands;
    }
    let sides = stands.iter().map(|stand| stand.lit.size.height);
    let high = sides.max().unwrap_or(1).cast_signed();
    let gaps = GAP * (i32::try_from(stands.len()).unwrap_or(0) + 1);
    let across = f64::from(window.0 - gaps) / f64::from(wide);
    let down = f64::from(window.1 - 2 * GAP) / f64::from(high);
    let fit = across.min(down).max(0.0);
    let length = |side: u32| ((f64::from(side) * fit).round() as i32).max(1);
    let sides = stands.iter().map(|stand| length(stand.lit.size.width));
    let used: i32 = sides.sum::<i32>() + gaps - 2 * GAP;
    let mut left = (window.0 - used) / 2;
    for stand in &mut stands {
        let size = (length(stand.lit.size.width), length(stand.lit.size.height));
        stand.seen = Rectangle::new((left, (window.1 - size.1) / 2).into(), size.into());
        left += size.0 + GAP;
    }
    stands
}

pub fn on_a_screen(stands: &[Stand], x: f64, y: f64) -> Option<(f64, f64)> {
    stands.iter().find_map(|stand| stand.holds(x, y))
}

pub fn halves(pixels: (i32, i32), seen: (i32, i32)) -> Vec<(i32, i32)> {
    let (wide, high) = (seen.0.max(1), seen.1.max(1));
    std::iter::successors(Some(pixels), |(w, h)| Some((w / 2, h / 2)))
        .take_while(|size| *size == pixels || (size.0 >= wide && size.1 >= high))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: [(i32, i32); 7] = [
        (1280, 800),
        (640, 400),
        (3000, 300),
        (300, 2000),
        (3840, 2160),
        (90, 40),
        (1, 1),
    ];

    fn plugged() -> impl Iterator<Item = [bool; SCREENS]> {
        (0..8).map(|all| [all & 1 != 0, all & 2 != 0, all & 4 != 0])
    }

    #[test]
    fn f1_to_f3_plug_a_screen_f4_crashes_and_every_other_key_is_for_the_lock() {
        let asks = [
            (59, Asked::Plug(0)),
            (60, Asked::Plug(1)),
            (61, Asked::Plug(2)),
            (62, Asked::Crash),
        ];
        for key in 0..=767 {
            let wanted = asks.iter().find(|(asks, _)| *asks == key);
            assert_eq!(asked(key), wanted.map(|(_, asked)| *asked), "{key}");
        }
    }

    #[test]
    fn the_stage_begins_once_and_after_that_only_a_key_that_was_let_go_locks_it() {
        let mut cues = Cues::when(true);
        assert_eq!(cues.locks(false, true), None);
        assert!(!cues.hears(true, false));
        assert_eq!(cues.locks(false, false), None);
        assert!(!cues.hears(false, false));
        assert_eq!(cues.locks(false, true), None);
        assert_eq!(cues.locks(true, true), Some(BEGINS));
        assert!(cues.hears(true, true) && cues.hears(false, true));
        for prepared in [true, false, true] {
            assert_eq!(cues.locks(prepared, true), None);
        }
        assert!(cues.hears(true, false));
        assert_eq!(cues.locks(true, false), None);
        assert!(cues.hears(false, false));
        assert_eq!(cues.locks(true, true), Some(PRESSED));
        assert_eq!(cues.locks(true, true), None);
        let mut plain = Cues::when(false);
        assert!(plain.hears(true, false));
        assert_eq!(plain.locks(false, true), Some(PRESSED));
    }

    #[test]
    fn the_first_screen_alone_is_the_whole_window_dot_for_dot() {
        for (factor, scale, desktop) in [
            (1.0, 120, (1280, 800)),
            (1.25, 150, (1024, 640)),
            (1.6, 180, (853, 533)),
            (2.0, 240, (640, 400)),
            (0.5, 120, (1280, 800)),
            (9.0, 360, (427, 267)),
            (f64::NAN, 120, (1280, 800)),
        ] {
            let stands = stands([true, false, false], (1280, 800), factor);
            let [stand] = stands.as_slice() else {
                panic!("one screen");
            };
            assert_eq!(stand.seen, Rectangle::from_size((1280, 800).into()));
            assert_eq!((stand.lit.width, stand.lit.height), (1280, 800));
            assert_eq!(stand.lit.scale, scale, "{factor}");
            let size = stand.spot().size;
            assert_eq!((size.width, size.height), desktop, "{factor}");
        }
    }

    #[test]
    fn several_screens_stand_side_by_side_inside_the_window_in_their_own_shapes() {
        for (window, plugged) in WINDOWS
            .into_iter()
            .flat_map(|window| plugged().map(move |plugged| (window, plugged)))
        {
            let stands = stands(plugged, window, 1.0);
            let screens: Vec<usize> = stands.iter().map(|stand| stand.screen).collect();
            let wanted: Vec<usize> = (0..SCREENS).filter(|at| plugged[*at]).collect();
            assert_eq!(screens, wanted);
            if wanted.is_empty() || wanted == [0] {
                continue;
            }
            for pair in stands.windows(2) {
                let ends = pair[0].lit.at.x + pair[0].lit.size.width.cast_signed();
                assert_eq!(pair[1].lit.at, Point { x: ends, y: 0 });
                assert_eq!(
                    pair[1].seen.loc.x - GAP,
                    pair[0].seen.loc.x + pair[0].seen.size.w
                );
            }
            if window.0 < 300 || window.1 < 300 {
                continue;
            }
            let whole = Rectangle::from_size(window.into());
            for stand in &stands {
                assert!(whole.contains_rect(stand.seen), "{window:?} {stand:?}");
                let (seen, lit) = (stand.seen.size, (stand.lit.width, stand.lit.height));
                let skew =
                    i64::from(seen.w) * i64::from(lit.1) - i64::from(seen.h) * i64::from(lit.0);
                assert!(
                    skew.abs() <= i64::from(lit.0.max(lit.1)),
                    "{window:?} {stand:?}"
                );
            }
        }
    }

    #[test]
    fn the_pointer_is_on_the_screen_it_is_seen_on() {
        let stands = stands([true, true, true], (1280, 800), 1.0);
        for stand in &stands {
            let (seen, spot) = (stand.seen.to_f64(), stand.spot());
            let (left, top) = (f64::from(spot.at.x), f64::from(spot.at.y));
            let middle = (
                left + f64::from(spot.size.width) / 2.0,
                top + f64::from(spot.size.height) / 2.0,
            );
            let at = |across: f64, down: f64| {
                on_a_screen(
                    &stands,
                    seen.loc.x + across * seen.size.w,
                    seen.loc.y + down * seen.size.h,
                )
            };
            assert_eq!(at(0.0, 0.0), Some((left, top)));
            let (x, y) = at(0.5, 0.5).expect("the middle");
            assert!((x - middle.0).abs() < 0.001 && (y - middle.1).abs() < 0.001);
            for (across, down) in [(-0.01, 0.5), (1.0, 0.5), (0.5, -0.01), (0.5, 1.0)] {
                assert_eq!(at(across, down), None);
            }
        }
    }

    #[test]
    fn a_picture_is_halved_only_while_it_stays_as_large_as_it_is_seen() {
        for (seen, wanted) in [
            ((3840, 2160), vec![(3840, 2160)]),
            ((1921, 1080), vec![(3840, 2160)]),
            ((1920, 1080), vec![(3840, 2160), (1920, 1080)]),
            ((700, 393), vec![(3840, 2160), (1920, 1080), (960, 540)]),
            ((5000, 5000), vec![(3840, 2160)]),
        ] {
            assert_eq!(halves((3840, 2160), seen), wanted);
        }
        assert_eq!(halves((3, 2), (0, 0)), [(3, 2), (1, 1)]);
    }
}
