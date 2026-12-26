use smithay::backend::renderer::Texture;
use smithay::utils::{Physical, Rectangle};

use super::{Imported, NEARLY, Onto, Paint, Pixels, REACH, on_whole_pixels};

const MOST_PIECES: usize = 256;

type Area = Rectangle<i32, Physical>;

pub(super) struct Cover {
    whole: Area,
    clear: Vec<Area>,
}

pub(super) fn covers<T: Texture>(own: &[Imported<T>], onto: &Onto) -> Vec<Cover> {
    own.iter()
        .filter(|picture| !picture.opaque.is_empty() && picture.is_drawn_whole())
        .filter_map(|picture| picture.covers(onto))
        .collect()
}

pub(super) fn hides(area: Area, covers: &[Cover]) -> bool {
    let mut open = vec![area];
    for Cover { whole, clear } in covers {
        let mut seen: Vec<Area> = Vec::new();
        for clear in clear {
            seen.extend(open.iter().filter_map(|part| part.intersection(*clear)));
            if seen.len() > MOST_PIECES {
                return false;
            }
        }
        open = Rectangle::subtract_rects_many_in_place(open, [*whole]);
        open.append(&mut seen);
        open.retain(|part| !part.is_empty());
        if open.len() > MOST_PIECES {
            return false;
        }
    }
    open.is_empty()
}

impl Pixels {
    fn within_reach(&self) -> bool {
        let (right, bottom) = (self.left + self.wide, self.top + self.high);
        let ends = [self.left, self.top, right, bottom];
        ends.iter().all(|end| end.abs() <= REACH)
    }
}

struct Along {
    units: f64,
    texels: f64,
    pixels: f64,
}

impl Along {
    fn touched(&self, from: i32, until: i32) -> (f64, f64) {
        let texel = |units: i32| f64::from(units) / self.units * self.texels;
        let each = self.pixels / self.texels;
        let first = (((texel(from) + NEARLY).floor() - 0.5) * each - 0.5 + NEARLY).floor() + 1.0;
        let end = (((texel(until) - NEARLY).ceil() + 0.5) * each - 0.5 - NEARLY).ceil();
        (first.clamp(0.0, self.pixels), end.clamp(0.0, self.pixels))
    }
}

impl<T: Texture> Imported<T> {
    fn is_drawn_whole(&self) -> bool {
        self.weight >= 1.0 && self.cut.is_none_or(|cut| cut.opened.opacity >= 1.0)
    }

    fn covers(&self, onto: &Onto) -> Option<Cover> {
        let Paint::Texture(texture) = &self.paint else {
            return None;
        };
        let (whole, _) = onto.drawn(self.pixels(onto))?;
        let units = Rectangle::from_size(self.size.to_i32_ceil::<i32>());
        let clear = units.subtract_rects(self.opaque.iter().copied());
        let pixels = self.whole(onto);
        let src = self.part(texture);
        if !clear.is_empty() && !(on_whole_pixels(src) && pixels.within_reach()) {
            let clear = vec![whole];
            return Some(Cover { whole, clear });
        }
        let texels = self.turn.transform_size(src.size);
        let across = Along {
            units: self.size.w,
            texels: texels.w,
            pixels: pixels.wide,
        };
        let down = Along {
            units: self.size.h,
            texels: texels.h,
            pixels: pixels.high,
        };
        let more = if self.clip.is_some() { 1.0 } else { 0.0 };
        let clear = clear.into_iter().map(|part| {
            let (left, right) = across.touched(part.loc.x, part.loc.x + part.size.w);
            let (top, bottom) = down.touched(part.loc.y, part.loc.y + part.size.h);
            onto.laid(Pixels {
                left: pixels.left + left - more,
                top: pixels.top + top - more,
                wide: right - left + 2.0 * more,
                high: bottom - top + 2.0 * more,
            })
        });
        Some(Cover {
            whole,
            clear: clear
                .filter_map(|clear| clear.intersection(whole))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pixels_a_part_touches_are_those_that_take_a_share_of_it() {
        for (units, texels, pixels) in [
            (60, 60, 60),
            (60, 60, 75),
            (60, 60, 120),
            (60, 120, 60),
            (60, 75, 75),
            (48, 60, 71),
            (7, 7, 100),
            (10, 1, 13),
        ] {
            let along = Along {
                units: f64::from(units),
                texels: f64::from(texels),
                pixels: f64::from(pixels),
            };
            for from in 0..units {
                for until in from + 1..=units {
                    let part = [from, until]
                        .map(|at| f64::from(at) / f64::from(units) * f64::from(texels));
                    let touches = |pixel: &i32| {
                        let at = (f64::from(*pixel) + 0.5) * f64::from(texels) / f64::from(pixels);
                        let first = (at - 0.5).floor();
                        let share = at - 0.5 - first;
                        let most = f64::from(texels - 1);
                        [(first, 1.0 - share), (first + 1.0, share)]
                            .into_iter()
                            .filter(|(_, share)| *share > 1e-5)
                            .map(|(texel, _)| texel.clamp(0.0, most))
                            .any(|texel| texel + 1.0 > part[0] + 1e-9 && texel < part[1] - 1e-9)
                    };
                    let touched: Vec<i32> = (0..pixels).filter(touches).collect();
                    let (first, end) = along.touched(from, until);
                    let told: Vec<i32> = (first as i32..end as i32).collect();
                    assert_eq!(told, touched, "{units} {texels} {pixels} {from} {until}");
                }
            }
        }
    }
}
