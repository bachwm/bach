use crate::layout::Size;

pub const SCALE_STEP: u32 = 30;
pub const GUESSES: [Scale; 4] = [Scale(120), Scale(150), Scale(180), Scale(240)];
pub const SMALLEST_GUESSED_DESKTOP: u64 = 800 * 480;

const MILLIMETRES_PER_INCH_TIMES_120: u128 = 3_048;
const ORDINARY_DOTS_PER_INCH: u128 = 96;
const ASPECT_AS_SIZE: [(u32, u32); 6] = [
    (1600, 900),
    (1600, 1000),
    (160, 90),
    (160, 100),
    (16, 9),
    (16, 10),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Scale(u32);

impl Scale {
    pub const ONE: Scale = Scale(120);
    pub const MOST: Scale = Scale(360);

    pub fn new(in_120ths: u32) -> Option<Scale> {
        let in_range = (Scale::ONE.0..=Scale::MOST.0).contains(&in_120ths);
        (in_range && in_120ths.is_multiple_of(SCALE_STEP)).then_some(Scale(in_120ths))
    }

    pub fn in_120ths(self) -> u32 {
        self.0
    }
}

impl Default for Scale {
    fn default() -> Scale {
        Scale::ONE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Turn {
    #[default]
    Upright,
    Right,
    Left,
    UpsideDown,
}

fn scaled(pixels: u32, scale: Scale) -> u32 {
    let (wide, by) = (u64::from(pixels), u64::from(scale.0));
    let units = (wide * 240 + by) / (2 * by);
    let units = units.max(u64::from(pixels > 0));
    u32::try_from(units).unwrap_or(pixels)
}

pub fn on_the_desktop(mode: Size, scale: Scale, turn: Turn) -> Size {
    let (width, height) = match turn {
        Turn::Upright | Turn::UpsideDown => (mode.width, mode.height),
        Turn::Right | Turn::Left => (mode.height, mode.width),
    };
    Size {
        width: scaled(width, scale),
        height: scaled(height, scale),
    }
}

fn squares(size: Size) -> u128 {
    let (width, height) = (u128::from(size.width), u128::from(size.height));
    width * width + height * height
}

fn dense_enough(pixels: Size, millimetres: Size, scale: Scale) -> bool {
    let wanted = ORDINARY_DOTS_PER_INCH * u128::from(scale.0);
    squares(pixels) * MILLIMETRES_PER_INCH_TIMES_120 * MILLIMETRES_PER_INCH_TIMES_120
        >= squares(millimetres) * wanted * wanted
}

fn roomy(pixels: Size, scale: Scale) -> bool {
    let desktop = on_the_desktop(pixels, scale, Turn::Upright);
    u64::from(desktop.width) * u64::from(desktop.height) >= SMALLEST_GUESSED_DESKTOP
}

pub fn believable(millimetres: Size) -> bool {
    let (width, height) = (millimetres.width, millimetres.height);
    width > 0
        && height > 0
        && !ASPECT_AS_SIZE.contains(&(width, height))
        && !ASPECT_AS_SIZE.contains(&(height, width))
}

pub fn guess(pixels: Size, millimetres: Option<Size>) -> Scale {
    let Some(millimetres) = millimetres.filter(|size| believable(*size)) else {
        return Scale::ONE;
    };
    GUESSES
        .iter()
        .rev()
        .copied()
        .find(|scale| dense_enough(pixels, millimetres, *scale) && roomy(pixels, *scale))
        .unwrap_or(Scale::ONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> Size {
        Size { width, height }
    }

    fn step(in_120ths: u32) -> Scale {
        Scale::new(in_120ths).unwrap()
    }

    fn guessed(pixels: (u32, u32), millimetres: (u32, u32)) -> u32 {
        guess(
            size(pixels.0, pixels.1),
            Some(size(millimetres.0, millimetres.1)),
        )
        .in_120ths()
    }

    #[test]
    fn a_scale_is_one_of_the_nine_quarter_steps_from_one_to_three() {
        let steps: Vec<u32> = (0..=400)
            .filter_map(Scale::new)
            .map(Scale::in_120ths)
            .collect();
        assert_eq!(steps, [120, 150, 180, 210, 240, 270, 300, 330, 360]);
        assert_eq!(Scale::new(u32::MAX), None);
        assert_eq!(Scale::default(), Scale::ONE);
        assert_eq!(
            (Scale::ONE.in_120ths(), Scale::MOST.in_120ths()),
            (120, 360)
        );
        assert!(
            GUESSES
                .iter()
                .all(|guess| Scale::new(guess.0) == Some(*guess))
        );
        assert_eq!(
            GUESSES.map(Scale::in_120ths),
            [120, 150, 180, 240],
            "the guesses are 1, 1.25, 1.5 and 2, lowest first"
        );
    }

    #[test]
    fn a_screen_at_scale_one_that_is_not_turned_is_as_big_as_its_mode() {
        for mode in [size(1920, 1080), size(1, 1), size(16_384, 16_384)] {
            assert_eq!(on_the_desktop(mode, Scale::ONE, Turn::Upright), mode);
            assert_eq!(on_the_desktop(mode, Scale::ONE, Turn::default()), mode);
        }
    }

    #[test]
    fn a_scaled_screen_is_its_mode_divided_by_the_scale() {
        let upright = |mode, scale| on_the_desktop(mode, step(scale), Turn::Upright);
        assert_eq!(upright(size(3840, 2160), 180), size(2560, 1440));
        assert_eq!(upright(size(3840, 2160), 150), size(3072, 1728));
        assert_eq!(upright(size(3840, 2160), 240), size(1920, 1080));
        assert_eq!(upright(size(2880, 1800), 240), size(1440, 900));
        assert_eq!(upright(size(3840, 2160), 360), size(1280, 720));
    }

    #[test]
    fn a_size_that_does_not_divide_evenly_goes_to_the_nearest_whole_unit() {
        let upright = |mode, scale| on_the_desktop(mode, step(scale), Turn::Upright);
        assert_eq!(upright(size(1920, 1080), 210), size(1097, 617));
        assert_eq!(upright(size(1366, 768), 180), size(911, 512));
        assert_eq!(upright(size(1366, 768), 150), size(1093, 614));
        assert_eq!(upright(size(5, 3), 240), size(3, 2));
        assert_eq!(upright(size(4, 2), 180), size(3, 1));
    }

    #[test]
    fn a_screen_never_shrinks_to_nothing_and_nothing_stays_nothing() {
        for scale in (120..=360).step_by(30) {
            assert_eq!(
                on_the_desktop(size(1, 1), step(scale), Turn::Left),
                size(1, 1)
            );
            assert_eq!(
                on_the_desktop(size(0, 7), step(scale), Turn::Upright).width,
                0
            );
        }
        let largest = on_the_desktop(size(u32::MAX, u32::MAX), Scale::ONE, Turn::Right);
        assert_eq!(largest, size(u32::MAX, u32::MAX));
    }

    #[test]
    fn a_monitor_on_its_side_swaps_width_and_height_and_one_upside_down_does_not() {
        let mode = size(1920, 1080);
        assert_eq!(
            on_the_desktop(mode, Scale::ONE, Turn::Right),
            size(1080, 1920)
        );
        assert_eq!(
            on_the_desktop(mode, Scale::ONE, Turn::Left),
            size(1080, 1920)
        );
        assert_eq!(on_the_desktop(mode, Scale::ONE, Turn::UpsideDown), mode);
        assert_eq!(
            on_the_desktop(size(3840, 2160), step(180), Turn::Right),
            size(1440, 2560)
        );
        assert_eq!(
            on_the_desktop(size(1366, 768), step(180), Turn::Left),
            size(512, 911)
        );
    }

    #[test]
    fn the_guess_for_three_usual_monitors() {
        assert_eq!(guessed((1920, 1080), (531, 299)), 120, "24 inch");
        assert_eq!(guessed((2560, 1440), (597, 336)), 120, "27 inch");
        assert_eq!(guessed((3840, 2160), (597, 336)), 180, "27 inch 4K");
        assert_eq!(guessed((1920, 1200), (302, 189)), 180, "14 inch laptop");
        assert_eq!(guessed((2880, 1800), (302, 189)), 240, "14 inch laptop");
        assert_eq!(guessed((3840, 2160), (1210, 680)), 120, "55 inch TV");
    }

    #[test]
    fn the_guess_for_some_other_real_screens() {
        assert_eq!(guessed((1920, 1080), (344, 194)), 150, "15.6 inch laptop");
        assert_eq!(guessed((1920, 1080), (294, 165)), 180, "13.3 inch laptop");
        assert_eq!(guessed((3840, 2400), (290, 180)), 240, "13.4 inch laptop");
        assert_eq!(guessed((3840, 2160), (509, 286)), 180, "23 inch 4K");
        assert_eq!(guessed((3840, 2160), (522, 294)), 180, "23.5 inch 4K");
        assert_eq!(guessed((5120, 2880), (597, 336)), 240, "27 inch 5K");
        assert_eq!(guessed((3440, 1440), (800, 335)), 120, "34 inch wide");
        assert_eq!(guessed((1366, 768), (309, 174)), 120, "14 inch, old");
    }

    #[test]
    fn the_guess_goes_down_to_the_step_below_and_never_up() {
        let pixels = size(1920, 1200);
        let diagonal = |width: u32| size(width, width * 5 / 8);
        let at = |width| guess(pixels, Some(diagonal(width))).in_120ths();
        let dots_per_inch = |width: u32| {
            let size = diagonal(width);
            let across = f64::from(size.width).hypot(f64::from(size.height)) / 25.4;
            f64::from(pixels.width).hypot(f64::from(pixels.height)) / across
        };
        let mut seen = Vec::new();
        for width in (100..=700).filter(|width| believable(diagonal(*width))) {
            let exact = dots_per_inch(width) / 96.0 * 120.0;
            let expected = [240.0, 180.0, 150.0, 120.0]
                .into_iter()
                .find(|step| exact >= *step)
                .unwrap_or(120.0);
            if (exact - expected).abs() > 0.01 {
                assert_eq!(f64::from(at(width)), expected, "{width} mm wide");
            }
            if seen.last() != Some(&at(width)) {
                seen.push(at(width));
            }
        }
        assert_eq!(seen, [240, 180, 150, 120]);
    }

    #[test]
    fn a_guess_is_always_one_of_the_four_and_follows_the_pixels_and_the_size() {
        let pixels = [
            size(0, 0),
            size(1, 1),
            size(640, 480),
            size(800, 480),
            size(1280, 800),
            size(1920, 1080),
            size(2160, 3840),
            size(7680, 4320),
            size(u32::MAX, u32::MAX),
        ];
        let sizes = [
            size(1, 1),
            size(65, 129),
            size(152, 95),
            size(302, 189),
            size(597, 336),
            size(1210, 680),
            size(u32::MAX, u32::MAX),
        ];
        for (at, dots) in pixels.iter().enumerate() {
            for (of, millimetres) in sizes.iter().enumerate() {
                let here = guess(*dots, Some(*millimetres));
                assert!(GUESSES.contains(&here), "{dots:?} on {millimetres:?}");
                let turned = guess(
                    size(dots.height, dots.width),
                    Some(size(millimetres.height, millimetres.width)),
                );
                assert_eq!(here, turned, "{dots:?} on {millimetres:?}, on its side");
                if let Some(larger) = sizes.get(of + 1) {
                    assert!(guess(*dots, Some(*larger)) <= here);
                }
                if let Some(more) = pixels.get(at + 1).filter(|_| at != 5 && at != 6) {
                    assert!(guess(*more, Some(*millimetres)) >= here);
                }
            }
        }
    }

    #[test]
    fn a_monitor_exactly_as_dense_as_a_step_gets_that_step() {
        assert_eq!(guessed((1920, 960), (254, 127)), 240);
        assert_eq!(guessed((1919, 960), (254, 127)), 180);
        assert_eq!(guessed((1440, 720), (254, 127)), 180);
        assert_eq!(guessed((1439, 720), (254, 127)), 150);
        assert_eq!(guessed((1200, 600), (254, 127)), 150);
        assert_eq!(guessed((1199, 600), (254, 127)), 120);
    }

    #[test]
    fn a_guess_leaves_a_small_screen_room_to_work_on() {
        assert_eq!(SMALLEST_GUESSED_DESKTOP, 384_000);
        assert_eq!(guessed((1280, 800), (152, 95)), 180, "a 7 inch handheld");
        assert_eq!(guessed((720, 1440), (65, 129)), 180, "a phone");
        assert_eq!(guessed((800, 480), (60, 36)), 120);
        assert_eq!(guessed((1000, 600), (60, 36)), 150);
        assert_eq!(guessed((1200, 720), (60, 36)), 180);
        assert_eq!(guessed((1600, 960), (60, 36)), 240);
        assert_eq!(guessed((1598, 960), (60, 36)), 180);
    }

    #[test]
    fn a_monitor_that_tells_no_size_or_a_size_that_is_a_shape_gets_scale_one() {
        let dense = size(3840, 2160);
        assert_eq!(guess(dense, None), Scale::ONE);
        for lie in [
            (0, 0),
            (0, 336),
            (597, 0),
            (1600, 900),
            (1600, 1000),
            (160, 90),
            (160, 100),
            (16, 9),
            (16, 10),
            (90, 160),
            (9, 16),
        ] {
            assert!(!believable(size(lie.0, lie.1)), "{lie:?}");
            assert_eq!(
                guess(dense, Some(size(lie.0, lie.1))),
                Scale::ONE,
                "{lie:?}"
            );
        }
        assert!(believable(size(161, 90)));
        assert_eq!(guessed((3840, 2160), (161, 90)), 240);
    }
}
