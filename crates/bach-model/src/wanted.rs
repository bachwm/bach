use std::cmp::Reverse;

use crate::contract::Mode;
use crate::places::PlaceId;

pub const NEAR_MHZ: u32 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    AsWanted,
    OtherRate,
    OtherSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub mode: Mode,
    pub fit: Fit,
}

pub fn closest(wanted: Wanted, modes: &[Mode]) -> Option<Chosen> {
    let best = *modes.first()?;
    let sized = |mode: &Mode| (mode.width, mode.height) == (wanted.width, wanted.height);
    let of_size = || modes.iter().copied().filter(sized);
    let chosen = |mode: Mode, fit: Fit| Some(Chosen { mode, fit });
    let Some(rate) = wanted.refresh_mhz else {
        if sized(&best) {
            return chosen(best, Fit::AsWanted);
        }
        return match of_size().max_by_key(|mode| mode.refresh_mhz) {
            Some(fastest) => chosen(fastest, Fit::AsWanted),
            None => chosen(best, Fit::OtherSize),
        };
    };
    let away = |mode: &Mode| mode.refresh_mhz.abs_diff(rate);
    match of_size().min_by_key(|mode| (away(mode), Reverse(mode.refresh_mhz))) {
        Some(nearest) if away(&nearest) < NEAR_MHZ => chosen(nearest, Fit::AsWanted),
        Some(nearest) => chosen(nearest, Fit::OtherRate),
        None => chosen(best, Fit::OtherSize),
    }
}

pub fn stays_lit(asked: &[(PlaceId, bool)]) -> Option<PlaceId> {
    if asked.iter().any(|(_, off)| !off) {
        return None;
    }
    asked.iter().map(|(place, _)| *place).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, refresh_mhz: u32) -> Mode {
        Mode {
            width,
            height,
            refresh_mhz,
        }
    }

    fn sized(width: u32, height: u32) -> Wanted {
        Wanted {
            width,
            height,
            refresh_mhz: None,
        }
    }

    fn timed(width: u32, height: u32, refresh_mhz: u32) -> Wanted {
        Wanted {
            width,
            height,
            refresh_mhz: Some(refresh_mhz),
        }
    }

    fn gaming() -> Vec<Mode> {
        vec![
            mode(2560, 1440, 59_951),
            mode(2560, 1440, 143_998),
            mode(2560, 1440, 120_000),
            mode(1920, 1080, 60_000),
            mode(1920, 1080, 119_880),
            mode(1920, 1080, 50_000),
            mode(1280, 720, 60_000),
        ]
    }

    fn chosen(wanted: Wanted, modes: &[Mode]) -> (Mode, Fit) {
        let chosen = closest(wanted, modes).unwrap();
        (chosen.mode, chosen.fit)
    }

    #[test]
    fn a_size_and_a_rate_the_monitor_has_are_taken() {
        let modes = gaming();
        assert_eq!(
            chosen(timed(2560, 1440, 120_000), &modes),
            (mode(2560, 1440, 120_000), Fit::AsWanted)
        );
        assert_eq!(
            chosen(timed(1920, 1080, 50_000), &modes),
            (mode(1920, 1080, 50_000), Fit::AsWanted)
        );
        assert_eq!(
            chosen(timed(1280, 720, 60_000), &modes),
            (mode(1280, 720, 60_000), Fit::AsWanted)
        );
    }

    #[test]
    fn a_rate_within_half_a_hertz_is_the_wanted_one() {
        let modes = gaming();
        assert_eq!(
            chosen(timed(2560, 1440, 144_000), &modes),
            (mode(2560, 1440, 143_998), Fit::AsWanted)
        );
        assert_eq!(
            chosen(timed(2560, 1440, 60_000), &modes),
            (mode(2560, 1440, 59_951), Fit::AsWanted)
        );
        assert_eq!(
            chosen(timed(1920, 1080, 120_000), &modes),
            (mode(1920, 1080, 119_880), Fit::AsWanted)
        );
        let edge = [mode(800, 600, 60_499), mode(800, 600, 75_000)];
        assert_eq!(
            chosen(timed(800, 600, 60_000), &edge),
            (mode(800, 600, 60_499), Fit::AsWanted)
        );
        let edge = [mode(800, 600, 60_500), mode(800, 600, 75_000)];
        assert_eq!(
            chosen(timed(800, 600, 60_000), &edge),
            (mode(800, 600, 60_500), Fit::OtherRate)
        );
        let edge = [mode(800, 600, 59_500), mode(800, 600, 75_000)];
        assert_eq!(
            chosen(timed(800, 600, 60_000), &edge),
            (mode(800, 600, 59_500), Fit::OtherRate)
        );
    }

    #[test]
    fn of_two_rates_at_the_size_the_nearer_one_wins_and_not_the_first() {
        let modes = [
            mode(1920, 1080, 60_000),
            mode(1920, 1080, 59_940),
            mode(1920, 1080, 50_000),
        ];
        assert_eq!(
            chosen(timed(1920, 1080, 59_940), &modes),
            (mode(1920, 1080, 59_940), Fit::AsWanted)
        );
        assert_eq!(
            chosen(timed(1920, 1080, 60_000), &modes),
            (mode(1920, 1080, 60_000), Fit::AsWanted)
        );
        assert_eq!(
            chosen(timed(1920, 1080, 50_100), &modes),
            (mode(1920, 1080, 50_000), Fit::AsWanted)
        );
    }

    #[test]
    fn a_rate_the_monitor_lacks_gives_the_nearest_at_that_size_and_says_so() {
        let modes = gaming();
        assert_eq!(
            chosen(timed(2560, 1440, 100_000), &modes),
            (mode(2560, 1440, 120_000), Fit::OtherRate)
        );
        assert_eq!(
            chosen(timed(2560, 1440, 240_000), &modes),
            (mode(2560, 1440, 143_998), Fit::OtherRate)
        );
        assert_eq!(
            chosen(timed(2560, 1440, 30_000), &modes),
            (mode(2560, 1440, 59_951), Fit::OtherRate)
        );
        assert_eq!(
            chosen(timed(1280, 720, 144_000), &modes),
            (mode(1280, 720, 60_000), Fit::OtherRate)
        );
    }

    #[test]
    fn of_two_rates_as_near_the_faster_one_is_taken() {
        let slow_first = [mode(1024, 768, 50_000), mode(1024, 768, 70_000)];
        let fast_first = [mode(1024, 768, 70_000), mode(1024, 768, 50_000)];
        for modes in [slow_first, fast_first] {
            assert_eq!(
                chosen(timed(1024, 768, 60_000), &modes),
                (mode(1024, 768, 70_000), Fit::OtherRate)
            );
        }
    }

    #[test]
    fn a_size_alone_takes_the_monitors_best_mode_when_that_has_the_size() {
        let modes = gaming();
        assert_eq!(
            chosen(sized(2560, 1440), &modes),
            (mode(2560, 1440, 59_951), Fit::AsWanted)
        );
    }

    #[test]
    fn a_size_alone_that_is_not_the_best_modes_takes_the_fastest_at_that_size() {
        let modes = gaming();
        assert_eq!(
            chosen(sized(1920, 1080), &modes),
            (mode(1920, 1080, 119_880), Fit::AsWanted)
        );
        assert_eq!(
            chosen(sized(1280, 720), &modes),
            (mode(1280, 720, 60_000), Fit::AsWanted)
        );
    }

    #[test]
    fn a_size_the_monitor_lacks_gives_its_best_mode_and_says_so() {
        let modes = gaming();
        let best = mode(2560, 1440, 59_951);
        assert_eq!(chosen(sized(3840, 2160), &modes), (best, Fit::OtherSize));
        assert_eq!(
            chosen(timed(3840, 2160, 143_998), &modes),
            (best, Fit::OtherSize)
        );
        assert_eq!(
            chosen(timed(1440, 2560, 59_951), &modes),
            (best, Fit::OtherSize)
        );
        assert_eq!(
            chosen(timed(2560, 1080, 60_000), &modes),
            (best, Fit::OtherSize)
        );
    }

    #[test]
    fn a_monitor_without_modes_has_no_answer() {
        assert_eq!(closest(sized(1920, 1080), &[]), None);
        assert_eq!(closest(timed(1920, 1080, 60_000), &[]), None);
    }

    #[test]
    fn only_the_first_place_in_the_list_counts_and_not_the_order_of_the_rest() {
        let modes = gaming();
        let mut turned = modes.clone();
        turned[1..].reverse();
        let wishes = [
            sized(2560, 1440),
            sized(1920, 1080),
            sized(640, 480),
            timed(2560, 1440, 100_000),
            timed(1920, 1080, 85_000),
            timed(1280, 720, 1_000),
        ];
        for wanted in wishes {
            assert_eq!(closest(wanted, &modes), closest(wanted, &turned));
        }
    }

    #[test]
    fn whatever_is_wanted_the_answer_is_one_of_the_monitors_modes_and_the_nearest() {
        let modes = gaming();
        let sizes = [(2560, 1440), (1920, 1080), (1280, 720), (640, 480)];
        let rates = (0..=300).map(|step| Some(step * 1_000 + 17));
        for (width, height) in sizes {
            for refresh_mhz in rates.clone().chain([None]) {
                let wanted = Wanted {
                    width,
                    height,
                    refresh_mhz,
                };
                let Chosen { mode: taken, fit } = closest(wanted, &modes).unwrap();
                assert!(modes.contains(&taken));
                let same: Vec<Mode> = modes
                    .iter()
                    .copied()
                    .filter(|one| (one.width, one.height) == (width, height))
                    .collect();
                if same.is_empty() {
                    assert_eq!((taken, fit), (modes[0], Fit::OtherSize));
                    continue;
                }
                assert!(same.contains(&taken), "{wanted:?} gave {taken:?}");
                let Some(rate) = refresh_mhz else {
                    assert_eq!(fit, Fit::AsWanted);
                    continue;
                };
                let away = taken.refresh_mhz.abs_diff(rate);
                assert!(
                    same.iter()
                        .all(|one| one.refresh_mhz.abs_diff(rate) >= away)
                );
                assert_eq!(fit == Fit::AsWanted, away < NEAR_MHZ);
            }
        }
    }

    #[test]
    fn the_file_never_switches_off_the_last_screen() {
        let place = PlaceId;
        assert_eq!(stays_lit(&[]), None);
        assert_eq!(stays_lit(&[(place(1), false)]), None);
        assert_eq!(stays_lit(&[(place(1), true)]), Some(place(1)));
        assert_eq!(stays_lit(&[(place(1), true), (place(2), false)]), None);
        assert_eq!(stays_lit(&[(place(1), false), (place(2), true)]), None);
        assert_eq!(
            stays_lit(&[(place(3), true), (place(2), true), (place(5), true)]),
            Some(place(2))
        );
        assert_eq!(
            stays_lit(&[(place(2), true), (place(3), true), (place(1), false)]),
            None
        );
    }
}
