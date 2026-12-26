use crate::layout::Size;
use crate::places::PlaceId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked<'a> {
    pub place: PlaceId,
    pub name: &'a str,
    pub mirror: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    Own,
    Copy(PlaceId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fitted {
    pub left: u32,
    pub top: u32,
    pub size: Size,
}

pub fn shows(asked: &[Asked<'_>]) -> Vec<(PlaceId, Shows)> {
    asked
        .iter()
        .map(|one| {
            let copied = one.mirror.and_then(|wanted| {
                asked
                    .iter()
                    .filter(|other| other.mirror.is_none() && other.name == wanted)
                    .map(|other| other.place)
                    .min()
            });
            (one.place, copied.map_or(Shows::Own, Shows::Copy))
        })
        .collect()
}

fn nearest(times: u128, by: u128, most: u32) -> u32 {
    let side = ((2 * times + by) / (2 * by)).max(1);
    u32::try_from(side).unwrap_or(most)
}

pub fn fitted(picture: Size, screen: Size) -> Option<Fitted> {
    if picture.width == 0 || picture.height == 0 || screen.width == 0 || screen.height == 0 {
        return None;
    }
    let (wide, high) = (u128::from(picture.width), u128::from(picture.height));
    let (across, down) = (u128::from(screen.width), u128::from(screen.height));
    let size = if wide * down >= high * across {
        Size {
            width: screen.width,
            height: nearest(high * across, wide, screen.height),
        }
    } else {
        Size {
            width: nearest(wide * down, high, screen.width),
            height: screen.height,
        }
    };
    Some(Fitted {
        left: (screen.width - size.width) / 2,
        top: (screen.height - size.height) / 2,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> Size {
        Size { width, height }
    }

    fn own(place: u64, name: &str) -> Asked<'_> {
        Asked {
            place: PlaceId(place),
            name,
            mirror: None,
        }
    }

    fn mirror<'a>(place: u64, name: &'a str, copied: &'a str) -> Asked<'a> {
        Asked {
            place: PlaceId(place),
            name,
            mirror: Some(copied),
        }
    }

    fn copy(place: u64, of: u64) -> (PlaceId, Shows) {
        (PlaceId(place), Shows::Copy(PlaceId(of)))
    }

    fn itself(place: u64) -> (PlaceId, Shows) {
        (PlaceId(place), Shows::Own)
    }

    fn fit(picture: (u32, u32), screen: (u32, u32)) -> (u32, u32, u32, u32) {
        let fitted = fitted(size(picture.0, picture.1), size(screen.0, screen.1)).unwrap();
        (
            fitted.left,
            fitted.top,
            fitted.size.width,
            fitted.size.height,
        )
    }

    #[test]
    fn a_monitor_that_asks_shows_the_picture_of_the_monitor_it_names() {
        assert_eq!(
            shows(&[own(1, "laptop"), mirror(2, "projector", "laptop")]),
            [itself(1), copy(2, 1)]
        );
        assert_eq!(
            shows(&[mirror(1, "projector", "laptop"), own(2, "laptop")]),
            [copy(1, 2), itself(2)]
        );
        assert_eq!(shows(&[]), []);
        assert_eq!(
            shows(&[own(1, "a"), own(2, "b"), own(3, "c")]),
            [itself(1), itself(2), itself(3)]
        );
    }

    #[test]
    fn several_monitors_may_show_the_picture_of_one() {
        assert_eq!(
            shows(&[
                mirror(1, "left", "laptop"),
                own(2, "laptop"),
                mirror(3, "right", "laptop"),
                own(4, "other")
            ]),
            [copy(1, 2), itself(2), copy(3, 2), itself(4)]
        );
        assert_eq!(
            shows(&[
                mirror(1, "twin", "laptop"),
                mirror(2, "twin", "laptop"),
                own(3, "laptop")
            ]),
            [copy(1, 3), copy(2, 3), itself(3)]
        );
    }

    #[test]
    fn a_mirror_whose_monitor_is_not_there_shows_its_own_picture() {
        assert_eq!(shows(&[mirror(1, "projector", "laptop")]), [itself(1)]);
        assert_eq!(
            shows(&[mirror(1, "projector", "laptop"), own(2, "Laptop")]),
            [itself(1), itself(2)]
        );
        assert_eq!(
            shows(&[mirror(1, "projector", "laptop"), own(2, "laptop ")]),
            [itself(1), itself(2)]
        );
        assert_eq!(
            shows(&[
                mirror(1, "projector", "laptop"),
                mirror(2, "beamer", "desk"),
                own(3, "desk")
            ]),
            [itself(1), copy(2, 3), itself(3)]
        );
        assert_eq!(
            shows(&[
                own(1, "laptop"),
                own(2, "desk"),
                mirror(3, "projector", "desk")
            ]),
            [itself(1), itself(2), copy(3, 2)]
        );
    }

    #[test]
    fn of_several_monitors_with_the_name_the_lowest_place_is_copied() {
        assert_eq!(
            shows(&[
                own(5, "desk"),
                own(3, "desk"),
                mirror(1, "projector", "desk"),
                own(4, "desk")
            ]),
            [itself(5), itself(3), copy(1, 3), itself(4)]
        );
        assert_eq!(
            shows(&[
                own(3, "desk"),
                own(5, "desk"),
                mirror(9, "projector", "desk")
            ]),
            [itself(3), itself(5), copy(9, 3)]
        );
    }

    #[test]
    fn a_monitor_that_asks_to_mirror_is_never_copied() {
        assert_eq!(
            shows(&[mirror(1, "a", "b"), mirror(2, "b", "c"), own(3, "c")]),
            [itself(1), copy(2, 3), itself(3)]
        );
        assert_eq!(
            shows(&[mirror(1, "a", "b"), mirror(2, "b", "c")]),
            [itself(1), itself(2)]
        );
        assert_eq!(
            shows(&[mirror(1, "a", "b"), mirror(2, "b", "a")]),
            [itself(1), itself(2)]
        );
        assert_eq!(shows(&[mirror(1, "a", "a")]), [itself(1)]);
        assert_eq!(
            shows(&[mirror(1, "a", "a"), mirror(2, "a", "a")]),
            [itself(1), itself(2)]
        );
        assert_eq!(
            shows(&[mirror(1, "a", "b"), mirror(2, "b", "c"), own(3, "b")]),
            [copy(1, 3), itself(2), itself(3)]
        );
    }

    #[test]
    fn nobody_copies_a_copy_and_everyone_is_answered_once_in_the_order_asked() {
        let names = ["a", "b", "c"];
        for code in 0..4_u32.pow(6) {
            let asked: Vec<Asked<'_>> = (0..3)
                .map(|index| {
                    let digits = code / 16_u32.pow(index) % 16;
                    let wanted = digits / 4;
                    Asked {
                        place: PlaceId(u64::from(index) + 1),
                        name: names[(digits % 4 % 3) as usize],
                        mirror: (wanted < 3).then(|| names[wanted as usize]),
                    }
                })
                .collect();
            let answer = shows(&asked);
            assert_eq!(
                answer.iter().map(|(place, _)| *place).collect::<Vec<_>>(),
                asked.iter().map(|one| one.place).collect::<Vec<_>>()
            );
            for (one, (_, shown)) in asked.iter().zip(&answer) {
                let could: Vec<PlaceId> = asked
                    .iter()
                    .filter(|other| other.mirror.is_none() && Some(other.name) == one.mirror)
                    .map(|other| other.place)
                    .collect();
                let Shows::Copy(copied) = shown else {
                    assert_eq!(could, [], "{asked:?} {answer:?}");
                    continue;
                };
                assert!(could.contains(copied), "{asked:?} {answer:?}");
                assert!(
                    could.iter().all(|place| place >= copied),
                    "{asked:?} {answer:?}"
                );
                assert!(
                    answer.contains(&(*copied, Shows::Own)),
                    "{asked:?} {answer:?}"
                );
            }
        }
    }

    #[test]
    fn a_picture_of_the_screens_shape_fills_the_screen() {
        assert_eq!(fit((1920, 1080), (1920, 1080)), (0, 0, 1920, 1080));
        assert_eq!(fit((2560, 1440), (1920, 1080)), (0, 0, 1920, 1080));
        assert_eq!(fit((1280, 720), (3840, 2160)), (0, 0, 3840, 2160));
        assert_eq!(fit((1, 1), (7, 7)), (0, 0, 7, 7));
    }

    #[test]
    fn a_picture_of_another_shape_is_fitted_whole_with_bars_on_two_sides() {
        assert_eq!(fit((1920, 1200), (1920, 1080)), (96, 0, 1728, 1080));
        assert_eq!(fit((1920, 1080), (1920, 1200)), (0, 60, 1920, 1080));
        assert_eq!(fit((1024, 768), (768, 1024)), (0, 224, 768, 576));
        assert_eq!(fit((768, 1024), (1024, 768)), (224, 0, 576, 768));
        assert_eq!(fit((3440, 1440), (1920, 1080)), (0, 138, 1920, 804));
        assert_eq!(fit((1280, 1024), (3840, 2160)), (570, 0, 2700, 2160));
    }

    #[test]
    fn a_side_goes_to_the_nearest_pixel_and_an_odd_bar_is_wider_on_the_far_side() {
        assert_eq!(fit((3, 2), (10, 10)), (0, 1, 10, 7));
        assert_eq!(fit((2, 3), (10, 10)), (1, 0, 7, 10));
        assert_eq!(fit((4, 3), (10, 10)), (0, 1, 10, 8));
        assert_eq!(fit((7, 3), (10, 10)), (0, 3, 10, 4));
        assert_eq!(fit((2, 1), (5, 5)), (0, 1, 5, 3));
        assert_eq!(fit((4, 1), (10, 5)), (0, 1, 10, 3));
    }

    #[test]
    fn a_fitted_picture_is_never_empty_and_never_larger_than_the_screen() {
        assert_eq!(fit((1000, 1), (10, 10)), (0, 4, 10, 1));
        assert_eq!(fit((1, 1000), (10, 10)), (4, 0, 1, 10));
        assert_eq!(fit((u32::MAX, 1), (u32::MAX, u32::MAX)).3, 1);
        assert_eq!(
            fit((u32::MAX, u32::MAX), (u32::MAX, 1)),
            ((u32::MAX - 1) / 2, 0, 1, 1)
        );
        assert_eq!(
            fit((1, u32::MAX), (u32::MAX, u32::MAX)),
            ((u32::MAX - 1) / 2, 0, 1, u32::MAX)
        );
        assert_eq!(
            fit((u32::MAX, u32::MAX - 1), (u32::MAX, u32::MAX)),
            (0, 0, u32::MAX, u32::MAX - 1)
        );
    }

    #[test]
    fn nothing_is_fitted_from_or_onto_a_side_of_nothing() {
        for (picture, screen) in [
            ((0, 5), (5, 5)),
            ((5, 0), (5, 5)),
            ((5, 5), (0, 5)),
            ((5, 5), (5, 0)),
            ((0, 0), (0, 0)),
        ] {
            assert_eq!(
                fitted(size(picture.0, picture.1), size(screen.0, screen.1)),
                None
            );
        }
    }

    #[test]
    fn every_small_picture_is_fitted_whole_centred_and_in_its_shape() {
        for wide in 1..=24_u32 {
            for high in 1..=24_u32 {
                for across in 1..=24_u32 {
                    for down in 1..=24_u32 {
                        let (left, top, width, height) = fit((wide, high), (across, down));
                        let told = format!("{wide}x{high} onto {across}x{down}");
                        assert!(width >= 1 && height >= 1, "{told}");
                        assert!(left + width <= across && top + height <= down, "{told}");
                        assert!(width == across || height == down, "{told}");
                        let (right, bottom) = (across - left - width, down - top - height);
                        assert!(right == left || right == left + 1, "{told}");
                        assert!(bottom == top || bottom == top + 1, "{told}");
                        let (exact_width, exact_height) = (
                            f64::from(wide) * f64::from(down) / f64::from(high),
                            f64::from(high) * f64::from(across) / f64::from(wide),
                        );
                        assert_eq!(
                            (f64::from(width), f64::from(height)),
                            (
                                exact_width.round().clamp(1.0, f64::from(across)),
                                exact_height.round().clamp(1.0, f64::from(down)),
                            ),
                            "{told}"
                        );
                        assert_eq!(
                            fit((wide * 3, high * 3), (across, down)),
                            (left, top, width, height),
                            "{told}"
                        );
                    }
                }
            }
        }
    }
}
