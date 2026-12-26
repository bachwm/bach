mod letters;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

pub use bach_status::Mark;

use crate::counter::Rect;

pub const LEVELS: u8 = 8;
const HIDDEN: Duration = Duration::from_millis(400);
const RISING: Duration = Duration::from_millis(300);
const SMALL: i32 = 180;
const NOBODY: &str = "No lock program is running.";
const ON_A_CONSOLE: &str = "Log in on another console (Ctrl+Alt+F3 or F4) and run:";
const OVER_THE_NETWORK: &str = "Log in over the network and run:";
const FAINTER: u8 = 5;
const READABLE: f64 = 1.6;
const ON_THE_SHORT_SIDE: f64 = 560.0;
const LINES: [f64; 3] = [0.0, 13.0, 28.0];
const KEPT: usize = 8;

pub type Run = (Rect, u8);

pub fn strength(bare: Option<Duration>) -> u8 {
    let risen = bare
        .unwrap_or_default()
        .saturating_sub(HIDDEN)
        .min(RISING)
        .as_millis();
    u8::try_from(risen * 255 / RISING.as_millis()).unwrap_or(u8::MAX)
}

pub fn fits(wide: i32, high: i32) -> bool {
    wide.min(high) >= SMALL
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    Again,
    Another,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    OnAConsole,
    OverTheNetwork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Help {
    pub take: Take,
    pub reached: Reached,
}

impl Help {
    fn lines(self) -> [(&'static str, u8); 3] {
        let command = match self.take {
            Take::Again => "bachctl lock take",
            Take::Another => "bachctl lock take swaylock",
        };
        let elsewhere = match self.reached {
            Reached::OnAConsole => ON_A_CONSOLE,
            Reached::OverTheNetwork => OVER_THE_NETWORK,
        };
        [(NOBODY, FAINTER), (elsewhere, FAINTER), (command, LEVELS)]
    }
}

type Kept = (Help, (i32, i32), Rc<[Run]>);

thread_local! {
    static WRITTEN: RefCell<VecDeque<Kept>> = const { RefCell::new(VecDeque::new()) };
}

pub fn help(help: Help, wide: i32, high: i32) -> Rc<[Run]> {
    WRITTEN.with_borrow_mut(|written| {
        let same = |(which, size, _): &Kept| (*which, *size) == (help, (wide, high));
        let kept = written.iter().position(same);
        let kept = kept.and_then(|at| written.remove(at));
        let (_, _, runs) =
            kept.unwrap_or_else(|| (help, (wide, high), lines_below(help, wide, high).into()));
        written.push_front((help, (wide, high), Rc::clone(&runs)));
        written.truncate(KEPT);
        runs
    })
}

fn lines_below(help: Help, wide: i32, high: i32) -> Vec<Run> {
    if !fits(wide, high) {
        return Vec::new();
    }
    let lines = help.lines();
    let widest = lines
        .iter()
        .map(|(line, _)| letters::wide(line))
        .fold(0.0, f64::max);
    let scale = (f64::from(wide.min(high)) / ON_THE_SHORT_SIDE).max(READABLE);
    let top = high / 2 + 16 * (wide.min(high) / SMALL);
    let below = LINES.into_iter().fold(0.0, f64::max) + letters::high();
    if widest * scale > f64::from(wide) * 0.94 || f64::from(top) + below * scale > f64::from(high) {
        return Vec::new();
    }
    let mut runs = Vec::new();
    for ((line, brightest), down) in lines.into_iter().zip(LINES) {
        let left = (f64::from(wide) - letters::wide(line) * scale) / 2.0;
        let at = (left.round() as i32, top + (down * scale).round() as i32);
        runs.extend(letters::written(line, at, scale, brightest));
    }
    runs
}

pub fn padlock(wide: i32, high: i32) -> Vec<Run> {
    if !fits(wide, high) {
        return Vec::new();
    }
    let unit = wide.min(high) / SMALL;
    let (arch, thick, leg) = (5 * unit, (3 * unit + 1) / 2, 2 * unit);
    let (across, down, round) = (14 * unit, 10 * unit, 2 * unit);
    let (left, top) = ((wide - across) / 2, (high - arch - leg - down) / 2);
    let (middle, body) = (left + across / 2, top + arch + leg);
    let mut runs: Vec<Run> = [
        (middle - arch, top + arch, thick, leg),
        (middle + arch - thick, top + arch, thick, leg),
        (left, body + round, across, down - 2 * round),
        (left + round, body, across - 2 * round, round),
        (left + round, body + down - round, across - 2 * round, round),
    ]
    .into_iter()
    .map(|rect| (rect, LEVELS))
    .collect();
    for ((x, y, w, h), level) in quarter(arch, arch - thick) {
        for x in [middle - arch + x, middle + arch - x - w] {
            runs.push(((x, top + y, w, h), level));
        }
    }
    for ((x, y, w, h), level) in quarter(round, 0) {
        for x in [left + x, left + across - x - w] {
            for y in [body + y, body + down - y - h] {
                runs.push(((x, y, w, h), level));
            }
        }
    }
    runs
}

fn quarter(outer: i32, inner: i32) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for y in 0..outer {
        for x in 0..outer {
            let level = covered(outer, inner, x, y);
            if level == 0 {
                continue;
            }
            match runs.last_mut() {
                Some(((from, row, wide, _), same))
                    if *row == y && *same == level && *from + *wide == x =>
                {
                    *wide += 1;
                }
                _ => runs.push(((x, y, 1, 1), level)),
            }
        }
    }
    runs
}

fn covered(outer: i32, inner: i32, x: i32, y: i32) -> u8 {
    let away = |at: i32| f64::from(outer - at) - 0.5;
    let far = away(x).hypot(away(y));
    let inside = |edge: i32| (f64::from(edge) - far + 0.5).clamp(0.0, 1.0);
    let hollow = if inner > 0 { inside(inner) } else { 0.0 };
    ((inside(outer) - hollow) * f64::from(LEVELS)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGAIN: Help = Help {
        take: Take::Again,
        reached: Reached::OnAConsole,
    };
    const ANOTHER: Help = Help {
        take: Take::Another,
        ..AGAIN
    };
    pub(super) const EVERY_HELP: [Help; 4] = [AGAIN, ANOTHER, far(AGAIN), far(ANOTHER)];

    const fn far(here: Help) -> Help {
        Help {
            reached: Reached::OverTheNetwork,
            ..here
        }
    }

    fn drawn(wide: i32, high: i32) -> Vec<Vec<u8>> {
        painted(wide, high, &padlock(wide, high))
    }

    fn painted(wide: i32, high: i32, runs: &[Run]) -> Vec<Vec<u8>> {
        let side = |length: i32| usize::try_from(length).unwrap();
        let mut picture = vec![vec![0; side(wide)]; side(high)];
        for ((x, y, w, h), level) in runs.iter().copied() {
            assert!(w > 0 && h > 0 && (1..=LEVELS).contains(&level));
            for row in y..y + h {
                for column in x..x + w {
                    let pixel = &mut picture[side(row)][side(column)];
                    assert_eq!(*pixel, 0, "{column},{row} is drawn twice");
                    *pixel = level;
                }
            }
        }
        picture
    }

    fn extent(picture: &[Vec<u8>]) -> (usize, usize, usize, usize) {
        let row = |row: &Vec<u8>| row.iter().any(|pixel| *pixel > 0);
        let column = |at: &usize| picture.iter().any(|row| row[*at] > 0);
        let columns = 0..picture[0].len();
        (
            columns.clone().find(column).unwrap(),
            picture.iter().position(row).unwrap(),
            columns.rev().find(column).unwrap() + 1,
            picture.iter().rposition(row).unwrap() + 1,
        )
    }

    #[test]
    fn the_padlock_stands_small_in_the_middle_of_the_screen() {
        for (wide, high) in [(1920, 1080), (3840, 2160), (1024, 768), (1080, 1920)] {
            let picture = drawn(wide, high);
            let (left, top, right, bottom) = extent(&picture);
            let [across, down] = [wide, high].map(|side| usize::try_from(side).unwrap());
            assert!(left.abs_diff(across - right) <= 1, "{wide}x{high}");
            assert!(top.abs_diff(down - bottom) <= 1, "{wide}x{high}");
            let small = across.min(down);
            assert!((small / 13..small / 9).contains(&(bottom - top)));
            assert!(right - left < bottom - top);
        }
    }

    #[test]
    fn the_padlock_has_a_bow_with_a_hole_over_a_round_cornered_body_and_is_its_own_mirror_picture()
    {
        let picture = drawn(1920, 1080);
        for row in &picture {
            assert!(row.iter().eq(row.iter().rev()));
        }
        let (left, top, right, bottom) = extent(&picture);
        let middle = 960;
        assert_eq!(picture[top + 1][middle], LEVELS);
        let hole = (top..bottom).filter(|row| picture[*row][middle] == 0);
        assert!(hole.clone().count() > 20);
        let below = hole.max().unwrap() + 1;
        assert!((below..bottom).all(|row| picture[row][middle] == LEVELS));
        assert_eq!(picture[below + 1][left], 0);
        assert_eq!(picture[bottom - 2][right - 1], 0);
        assert_eq!(picture[(below + bottom) / 2][left], LEVELS);
        assert_eq!(picture[(below + bottom) / 2][right - 1], LEVELS);
    }

    #[test]
    fn the_round_edges_of_the_padlock_are_softened() {
        for (wide, high) in [(1920, 1080), (3840, 2160)] {
            let picture = drawn(wide, high);
            for level in 1..LEVELS {
                assert!(
                    picture.iter().flatten().any(|pixel| *pixel == level),
                    "no pixel of {wide}x{high} is drawn at {level} of {LEVELS}"
                );
            }
            assert!(padlock(wide, high).len() < 1_000);
        }
    }

    #[test]
    fn a_screen_too_small_for_a_padlock_has_none() {
        assert!(!fits(1920, 179) && fits(180, 1920));
        assert!(padlock(1920, 179).is_empty());
        assert!(padlock(0, 0).is_empty());
        assert!(!padlock(180, 180).is_empty());
        drawn(180, 180);
        drawn(320, 200);
    }

    #[test]
    fn the_lines_stand_below_the_padlock_in_the_middle_and_inside_the_screen() {
        for (wide, high) in [
            (1920, 1080),
            (3840, 2160),
            (1024, 768),
            (640, 480),
            (1080, 1920),
            (3440, 1440),
        ] {
            for which in EVERY_HELP {
                let lines = help(which, wide, high);
                let mut both = padlock(wide, high);
                both.extend_from_slice(&lines);
                painted(wide, high, &both);
                let (_, _, _, under) = extent(&drawn(wide, high));
                let (left, top, right, bottom) = extent(&painted(wide, high, &lines));
                let [across, down] = [wide, high].map(|side| usize::try_from(side).unwrap());
                assert!(top > under + 4, "{wide}x{high}");
                assert!(left.abs_diff(across - right) <= 12, "{wide}x{high}");
                assert!(left * 40 > across && bottom * 100 < down * 95);
                assert!(lines.len() < 8_000, "{} at {wide}x{high}", lines.len());
            }
        }
    }

    #[test]
    fn the_command_is_the_brightest_line_and_names_a_program_only_when_one_is_needed() {
        let [nobody, elsewhere, again] = AGAIN.lines();
        let another = ANOTHER.lines();
        assert_eq!([nobody, elsewhere], [another[0], another[1]]);
        assert_eq!(again, ("bachctl lock take", LEVELS));
        assert_eq!(another[2], ("bachctl lock take swaylock", LEVELS));
        assert!(nobody.1 < LEVELS && elsewhere.1 < LEVELS);
        assert!(help(AGAIN, 1920, 1080) != help(ANOTHER, 1920, 1080));
    }

    #[test]
    fn the_lines_name_the_network_when_no_key_leads_to_another_console() {
        for here in [AGAIN, ANOTHER] {
            let [near, far] = [here, far(here)].map(Help::lines);
            assert_eq!([near[0], near[2]], [far[0], far[2]]);
            assert!(near[1].0.contains("Ctrl+Alt+F3"));
            assert_eq!(far[1].0, "Log in over the network and run:");
        }
    }

    #[test]
    fn a_screen_with_no_room_for_the_lines_shows_the_padlock_alone() {
        for (wide, high) in [(320, 200), (200, 1920), (1920, 179), (180, 180), (0, 0)] {
            assert!(help(ANOTHER, wide, high).is_empty());
        }
        assert!(!padlock(320, 200).is_empty());
    }

    #[test]
    fn the_lines_are_written_once_and_kept_for_the_eight_sizes_and_commands_used_last() {
        let kept = || WRITTEN.with_borrow(VecDeque::len);
        let first = help(AGAIN, 1920, 1080);
        for _ in 0..3 {
            assert!(Rc::ptr_eq(&first, &help(AGAIN, 1920, 1080)));
        }
        help(ANOTHER, 1920, 1080);
        assert_eq!(kept(), 2);
        for wide in 640..660 {
            help(AGAIN, wide, 480);
            assert!(Rc::ptr_eq(&first, &help(AGAIN, 1920, 1080)));
        }
        assert_eq!(kept(), KEPT);
        for wide in 640..648 {
            help(AGAIN, wide, 480);
        }
        let anew = help(AGAIN, 1920, 1080);
        assert!(!Rc::ptr_eq(&first, &anew) && first == anew);
    }

    #[test]
    fn the_padlock_comes_only_after_a_while_and_not_at_once() {
        let at = |milliseconds| strength(Some(Duration::from_millis(milliseconds)));
        assert_eq!([0, 399, 400].map(at), [0, 0, 0]);
        assert_eq!(at(550), 127);
        assert_eq!([700, 60_000].map(at), [255, 255]);
        assert_eq!(strength(Some(Duration::MAX)), 255);
        assert_eq!(strength(None), 0);
    }
}
