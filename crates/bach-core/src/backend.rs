mod alarms;
mod beneath;
mod beside;
mod button;
pub mod capture;
mod carried;
mod devices;
mod dumb;
mod falling;
mod fetched;
pub mod gpu;
mod idle;
mod inputs;
mod kms;
mod lid;
pub(crate) mod logind;
mod logins;
mod mouse;
pub mod nested;
mod power;
mod released;
mod remode;
mod rights;
mod scan;
mod showing;
pub mod stage;
mod stages;
mod switching;
#[cfg(test)]
pub(crate) mod test_bus;
mod timelines;
mod touchpad;
mod trial;
pub mod tty;
mod window;

use std::fmt::Display;

use bach_model::Turn;
use smithay::backend::renderer::{Color32F, Frame};
use smithay::utils::{Physical, Rectangle, Size};

use crate::counter;
use crate::padlock::{self, Help, Mark};
use crate::wayland::{Drawn, Imported, Onto, Rounds, before_the_pointer, shows, standing};

const BACKGROUND: Color32F = Color32F::new(0.10, 0.14, 0.26, 1.0);
const INK: Color32F = Color32F::new(0.96, 0.84, 0.52, 1.0);
const BARS: Color32F = Color32F::new(0.0, 0.0, 0.0, 1.0);
const PADLOCK: [f32; 3] = [0.80, 0.84, 0.96];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ground {
    #[default]
    Numbered,
    Black,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Shown {
    pub place: Option<u64>,
    pub turn: Turn,
    pub flipped: bool,
    pub copied: Option<bach_model::Size>,
    pub ground: Ground,
    pub padlock: u8,
    pub help: Option<Help>,
    pub dim: u8,
}

pub type Placed<'a, T> = Option<(&'a [Imported<T>], Onto)>;

pub fn composed<R>(
    frame: &mut R::Frame<'_, '_>,
    (frames, shown, size): (u64, Shown, Size<i32, Physical>),
    windows: Placed<'_, R::TextureId>,
) -> Result<(Drawn, Mark), String>
where
    R: Rounds,
    R::Error: Display,
{
    let picture = undimmed::<R>(frame, (frames, shown, size), windows)?;
    if shown.dim > 0 {
        let whole = Rectangle::from_size(size);
        let veil = Color32F::new(0.0, 0.0, 0.0, f32::from(shown.dim) / 255.0);
        frame
            .draw_solid(whole, &[whole], veil)
            .map_err(|e| format!("cannot make the frame darker: {e}"))?;
    }
    Ok(picture)
}

fn undimmed<R>(
    frame: &mut R::Frame<'_, '_>,
    (frames, shown, size): (u64, Shown, Size<i32, Physical>),
    windows: Placed<'_, R::TextureId>,
) -> Result<(Drawn, Mark), String>
where
    R: Rounds,
    R::Error: Display,
{
    if let Some((ready, onto)) = &windows
        && let Some(only) = onto.only
    {
        return parted::<R>(frame, only, ready, *onto).map(|drawn| (drawn, Mark::None));
    }
    paint(frame, frames, shown, size)?;
    let Some((ready, onto)) = windows else {
        return Ok((Drawn::default(), padlocked(frame, shown, size)?));
    };
    if shown.padlock == 0 {
        return Ok((shows::<R>(frame, ready, onto)?, Mark::None));
    }
    let (pictures, pointer) = before_the_pointer(ready);
    let drawn = shows::<R>(frame, pictures, onto)?;
    let mark = if drawn.pictures == 0 {
        padlocked(frame, shown, size)?
    } else {
        Mark::None
    };
    Ok((drawn.with(shows::<R>(frame, pointer, onto)?), mark))
}

fn parted<R>(
    frame: &mut R::Frame<'_, '_>,
    only: Rectangle<i32, Physical>,
    ready: &[Imported<R::TextureId>],
    onto: Onto,
) -> Result<Drawn, String>
where
    R: Rounds,
    R::Error: Display,
{
    let mut drawn = Drawn::default();
    if !only.is_empty() {
        frame
            .clear(Color32F::BLACK, &[only])
            .map_err(|e| format!("cannot clear a part of the frame: {e}"))?;
        drawn = shows::<R>(frame, ready, onto)?;
    }
    drawn.read_an_app |= ready.iter().any(Imported::was_read);
    let whole_screen = onto.everywhere();
    drawn.stands(standing(ready, &whole_screen));
    Ok(drawn)
}

pub fn paint<F>(
    frame: &mut F,
    frames: u64,
    shown: Shown,
    size: Size<i32, Physical>,
) -> Result<(), String>
where
    F: Frame,
    F::Error: Display,
{
    let whole = [Rectangle::from_size(size)];
    if shown.ground == Ground::Black {
        return frame
            .clear(Color32F::BLACK, &whole)
            .map_err(|e| format!("cannot clear the frame: {e}"));
    }
    let within = counter::within(shown.turn, size.w, size.h, shown.copied);
    match counter::ground(within, shown.turn, size.w, size.h) {
        None => frame
            .clear(BACKGROUND, &whole)
            .map_err(|e| format!("cannot clear the frame: {e}"))?,
        Some((x, y, w, h)) => {
            frame
                .clear(BARS, &whole)
                .map_err(|e| format!("cannot clear the frame: {e}"))?;
            let rect = Rectangle::new((x, y).into(), (w, h).into());
            frame
                .draw_solid(rect, &[Rectangle::from_size(rect.size)], BACKGROUND)
                .map_err(|e| format!("cannot draw the copied picture's ground: {e}"))?;
        }
    }
    let pieces = counter::picture(
        frames,
        shown.place,
        size.w,
        size.h,
        shown.turn,
        shown.flipped,
        within,
    );
    for (x, y, w, h) in pieces {
        let rect = Rectangle::new((x, y).into(), (w, h).into());
        frame
            .draw_solid(rect, &[Rectangle::from_size(rect.size)], INK)
            .map_err(|e| format!("cannot draw the counter: {e}"))?;
    }
    Ok(())
}

fn padlocked<F>(frame: &mut F, shown: Shown, size: Size<i32, Physical>) -> Result<Mark, String>
where
    F: Frame,
    F::Error: Display,
{
    let within = counter::within(shown.turn, size.w, size.h, shown.copied);
    let (_, _, wide, high) = within;
    if shown.padlock == 0 || !padlock::fits(wide, high) {
        return Ok(Mark::None);
    }
    let strength = f32::from(shown.padlock) / 255.0;
    let mut runs = padlock::padlock(wide, high);
    let help = shown.help.map(|help| padlock::help(help, wide, high));
    let mark = match help.filter(|lines| !lines.is_empty()) {
        Some(lines) => {
            runs.extend_from_slice(&lines);
            Mark::WithHelp
        }
        None => Mark::Padlock,
    };
    for level in 1..=padlock::LEVELS {
        let pieces: Vec<Rectangle<i32, Physical>> = runs
            .iter()
            .filter(|(_, drawn)| *drawn == level)
            .map(|(piece, _)| {
                let facing = (shown.turn, shown.flipped);
                let (x, y, w, h) = counter::laid(*piece, within, facing, size.w, size.h);
                Rectangle::new((x, y).into(), (w, h).into())
            })
            .collect();
        let light = f32::from(level) / f32::from(padlock::LEVELS) * strength;
        let [red, green, blue] = PADLOCK.map(|part| part * light);
        let color = Color32F::new(red, green, blue, 1.0);
        frame
            .draw_solid(Rectangle::from_size(size), &pieces, color)
            .map_err(|e| format!("cannot draw the padlock: {e}"))?;
    }
    Ok(mark)
}

#[cfg(test)]
mod tests {
    use smithay::backend::allocator::Fourcc;
    use smithay::backend::renderer::pixman::PixmanRenderer;
    use smithay::backend::renderer::{Bind, ExportMem, Offscreen, Renderer};
    use smithay::utils::{Buffer, Transform};

    use super::*;
    use crate::padlock::{Reached, Take};

    const WIDE: i32 = 640;
    const HIGH: i32 = 480;

    fn painted(shown: Shown) -> Vec<[u8; 4]> {
        composed_alone(shown).0
    }

    fn composed_alone(shown: Shown) -> (Vec<[u8; 4]>, Mark) {
        let mut renderer = PixmanRenderer::new().unwrap();
        let mut image = renderer
            .create_buffer(Fourcc::Argb8888, Size::<i32, Buffer>::from((WIDE, HIGH)))
            .unwrap();
        let mut target = renderer.bind(&mut image).unwrap();
        let size = Size::from((WIDE, HIGH));
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .unwrap();
        let (drawn, padlock) =
            composed::<PixmanRenderer>(&mut frame, (1234, shown, size), None).unwrap();
        assert_eq!(drawn.pictures, 0);
        let _sync = frame.finish().unwrap();
        let mapping = renderer
            .copy_framebuffer(
                &target,
                Rectangle::from_size((WIDE, HIGH).into()),
                Fourcc::Argb8888,
            )
            .unwrap();
        let bytes = renderer.map_texture(&mapping).unwrap();
        let pixels = bytes
            .chunks_exact(4)
            .map(|pixel| pixel.try_into().unwrap())
            .collect();
        (pixels, padlock)
    }

    #[test]
    fn a_plain_screen_is_black_with_no_number_on_it() {
        let copied = Some(bach_model::Size {
            width: 300,
            height: 900,
        });
        for copied in [None, copied] {
            let numbered = Shown {
                place: Some(2),
                copied,
                ..Shown::default()
            };
            let plain = Shown {
                ground: Ground::Black,
                ..numbered
            };
            assert!(painted(plain).iter().all(|pixel| *pixel == [0, 0, 0, 255]));
            let mut colours = painted(numbered);
            colours.sort_unstable();
            colours.dedup();
            assert_eq!(colours.len(), if copied.is_some() { 3 } else { 2 });
        }
    }

    #[test]
    fn a_dim_screen_shows_the_same_picture_darker() {
        let shown = |dim| {
            painted(Shown {
                dim,
                ..Shown::default()
            })
        };
        for (bright, dim) in shown(0).into_iter().zip(shown(128)) {
            let [parts @ .., opaque] = bright;
            let half = |part: u8| i16::from(part) / 2;
            let near = |(part, dim): (u8, u8)| (half(part) - i16::from(dim)).abs() <= 1;
            assert!(parts.into_iter().zip(dim).all(near), "{bright:?}, {dim:?}");
            assert_eq!(dim[3], opaque);
        }
    }

    #[test]
    fn the_padlock_is_alone_on_black_and_upright_in_the_middle_whatever_the_turn() {
        let copied = Some(bach_model::Size {
            width: 900,
            height: 900,
        });
        for (turn, body) in [
            (Turn::Upright, (0, 1)),
            (Turn::Right, (1, 0)),
            (Turn::UpsideDown, (0, -1)),
            (Turn::Left, (-1, 0)),
        ] {
            for (flipped, copied) in [(false, None), (true, None), (false, copied), (true, copied)]
            {
                let picture = painted(Shown {
                    place: Some(2),
                    turn,
                    flipped,
                    copied,
                    ground: Ground::Black,
                    padlock: 255,
                    help: None,
                    dim: 0,
                });
                let lit: Vec<(i32, i32)> = (0..HIGH)
                    .flat_map(|y| (0..WIDE).map(move |x| (x, y)))
                    .zip(&picture)
                    .filter(|(_, pixel)| **pixel != [0, 0, 0, 255])
                    .map(|(at, _)| at)
                    .collect();
                let twice = |side: fn(&(i32, i32)) -> i32| {
                    let (least, most) = (lit.iter().map(side).min(), lit.iter().map(side).max());
                    least.unwrap() + most.unwrap() + 1
                };
                let middle = (twice(|at| at.0), twice(|at| at.1));
                assert!((middle.0 - WIDE).abs() <= 2 && (middle.1 - HIGH).abs() <= 2);
                let heavier = |at: i32, middle: i32| (2 * at + 1 - middle).signum();
                let leans = (
                    lit.iter().map(|at| heavier(at.0, middle.0)).sum::<i32>(),
                    lit.iter().map(|at| heavier(at.1, middle.1)).sum::<i32>(),
                );
                assert_eq!((leans.0.signum(), leans.1.signum()), body, "{turn:?}");
            }
        }
    }

    #[test]
    fn a_padlock_is_said_to_be_shown_only_where_one_is_painted() {
        let side = |width, height| Some(bach_model::Size { width, height });
        for turn in [Turn::Upright, Turn::Right] {
            for (padlock, copied, shows) in [
                (255, None, true),
                (128, side(900, 900), true),
                (0, None, false),
                (255, side(4_000, 400), false),
                (255, side(400, 4_000), false),
            ] {
                let shown = Shown {
                    turn,
                    copied,
                    ground: Ground::Black,
                    padlock,
                    ..Shown::default()
                };
                let (pixels, said) = composed_alone(shown);
                let mark = if shows { Mark::Padlock } else { Mark::None };
                assert_eq!(said, mark, "{shown:?}");
                let lit = pixels.iter().any(|pixel| *pixel != [0, 0, 0, 255]);
                assert_eq!(lit, shows, "{shown:?}");
            }
        }
        assert_eq!(composed_alone(Shown::default()).1, Mark::None);
    }

    #[test]
    fn the_lines_turn_with_the_screen_and_lie_in_the_picture_a_mirror_shows() {
        let copied = Some(bach_model::Size {
            width: 900,
            height: 900,
        });
        let lit = |shown: Shown| -> Vec<(i32, i32)> {
            let (picture, mark) = composed_alone(shown);
            assert_eq!(mark, Mark::WithHelp, "{shown:?}");
            (0..HIGH)
                .flat_map(|y| (0..WIDE).map(move |x| (x, y)))
                .zip(picture)
                .filter(|(_, pixel)| *pixel != [0, 0, 0, 255])
                .map(|(at, _)| at)
                .collect()
        };
        let upright = Shown {
            ground: Ground::Black,
            padlock: 255,
            help: Some(Help {
                take: Take::Another,
                reached: Reached::OnAConsole,
            }),
            ..Shown::default()
        };
        let plain = lit(upright);
        let mut upside_down: Vec<_> = plain
            .iter()
            .map(|(x, y)| (WIDE - 1 - x, HIGH - 1 - y))
            .collect();
        upside_down.sort_unstable_by_key(|(x, y)| (*y, *x));
        let turned = Shown {
            turn: Turn::UpsideDown,
            ..upright
        };
        assert_eq!(lit(turned), upside_down);
        let mut mirrored: Vec<_> = plain.iter().map(|(x, y)| (WIDE - 1 - x, *y)).collect();
        mirrored.sort_unstable_by_key(|(x, y)| (*y, *x));
        let flipped = Shown {
            flipped: true,
            ..upright
        };
        assert_eq!(lit(flipped), mirrored);
        let bars = (WIDE - HIGH) / 2;
        for turn in [Turn::Upright, Turn::Right] {
            let inside = lit(Shown {
                turn,
                copied,
                ..upright
            });
            assert!(inside.iter().all(|(x, _)| (bars..WIDE - bars).contains(x)));
            assert!(inside.len() > plain.len() / 2);
        }
        let without = Shown {
            help: None,
            ..upright
        };
        assert_eq!(composed_alone(without).1, Mark::Padlock);
        let unrisen = Shown {
            padlock: 0,
            ..upright
        };
        assert_eq!(composed_alone(unrisen).1, Mark::None);
        let too_narrow = Shown {
            copied: Some(bach_model::Size {
                width: 400,
                height: 900,
            }),
            ..upright
        };
        assert_eq!(composed_alone(too_narrow).1, Mark::Padlock);
    }

    #[test]
    fn the_padlock_is_as_bright_as_it_has_come_up() {
        let brightest = |strength| {
            let shown = Shown {
                ground: Ground::Black,
                padlock: strength,
                ..Shown::default()
            };
            painted(shown).into_iter().max().unwrap()
        };
        let full = brightest(255);
        assert_eq!(full, [245, 215, 204, 255]);
        let half = brightest(128);
        for (full, half) in full.into_iter().zip(half).take(3) {
            assert!((full / 2).abs_diff(half) <= 1);
        }
    }
}
