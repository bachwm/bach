use crate::score::{LENGTH, Note, TURN, theme};

pub const UNITS_AN_EIGHTH: f64 = 10.0;
pub const LEAD: f64 = 3.0;
pub const JUMP_HEIGHT: f64 = 10.0;
const JUMP: f64 = 2.2;
const QUEUED: f64 = 0.45;
const STUMBLE: f64 = 2.0;
const TURNING: f64 = 2.0;
const FIRST_ROCK: u32 = 8;
const LAST_ROCK: u32 = 64;
const APART: u32 = 4;
const CRAB_HALF: f64 = 2.0;
const FORGIVEN: f64 = 0.8;
const STEP: f64 = 0.05;
const ALREADY_HANDED_OVER: f64 = 0.33;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rock,
    Shell,
    Urchin,
    Castle,
}

impl Kind {
    pub fn width(self) -> f64 {
        match self {
            Kind::Rock => 7.0,
            Kind::Shell | Kind::Urchin => 5.0,
            Kind::Castle => 7.0,
        }
    }

    pub fn height(self) -> f64 {
        match self {
            Kind::Rock | Kind::Shell | Kind::Urchin => 4.0,
            Kind::Castle => 5.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    pub at: u32,
    pub kind: Kind,
    met: [bool; 2],
}

pub struct Run {
    pub obstacles: Vec<Obstacle>,
    theme: Vec<Note>,
    beat: f64,
    heard: f64,
    jumped: Option<f64>,
    queued: bool,
    stumbled: Option<f64>,
    silent: u64,
}

pub fn place(beat: f64) -> f64 {
    let turn = f64::from(TURN);
    let away = (beat.clamp(0.0, f64::from(LENGTH)) - turn).abs();
    if away >= TURNING {
        turn - away
    } else {
        turn - (away * away / TURNING + TURNING) / 2.0
    }
}

struct Chance(u64);

impl Chance {
    fn below(&mut self, most: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)).checked_rem(most).unwrap_or(0)
    }
}

fn course(theme: &[Note], seed: u64) -> Vec<Obstacle> {
    let mut chance = Chance(seed);
    let mut free = FIRST_ROCK;
    let mut obstacles = Vec::new();
    for note in theme {
        let fits = (free..=LAST_ROCK).contains(&note.start);
        if !fits || chance.below(5) == 0 {
            continue;
        }
        let kind = match chance.below(4) {
            0 => Kind::Rock,
            1 => Kind::Shell,
            2 => Kind::Urchin,
            _ => Kind::Castle,
        };
        obstacles.push(Obstacle {
            at: note.start,
            kind,
            met: [false; 2],
        });
        free = note.start.saturating_add(APART);
    }
    obstacles
}

fn height_at(jumped: Option<f64>, beat: f64) -> f64 {
    let Some(from) = jumped else { return 0.0 };
    let part = ((beat - from) / JUMP).clamp(0.0, 1.0);
    JUMP_HEIGHT * 4.0 * part * (1.0 - part)
}

impl Run {
    pub fn new(seed: u64) -> Run {
        let theme = theme();
        Run {
            obstacles: course(&theme, seed),
            theme,
            beat: -LEAD,
            heard: -LEAD,
            jumped: None,
            queued: false,
            stumbled: None,
            silent: 0,
        }
    }

    pub fn theme(&self) -> &[Note] {
        &self.theme
    }

    pub fn beat(&self) -> f64 {
        self.beat
    }

    pub fn silent(&self) -> u64 {
        self.silent
    }

    pub fn is_silent(&self, number: usize) -> bool {
        self.silent & bit(number) != 0
    }

    pub fn missed(&self) -> u32 {
        self.silent.count_ones()
    }

    pub fn height(&self) -> f64 {
        height_at(self.jumped, self.beat)
    }

    pub fn stumbling(&self) -> Option<f64> {
        let part = (self.beat - self.stumbled?) / STUMBLE;
        (0.0..1.0).contains(&part).then_some(part)
    }

    pub fn is_over(&self) -> bool {
        self.beat >= f64::from(LENGTH)
    }

    pub fn jump(&mut self) {
        match self.jumped {
            None => self.jumped = Some(self.beat),
            Some(from) if self.beat - from > JUMP - QUEUED => self.queued = true,
            Some(_) => {}
        }
    }

    pub fn hears(&mut self, beat: f64) {
        self.heard = beat;
    }

    pub fn reaches(&mut self, beat: f64) {
        while self.beat < beat {
            self.beat = (self.beat + STEP).min(beat);
            self.lands();
            self.meets(beat.max(self.heard));
        }
    }

    fn lands(&mut self) {
        if self.jumped.is_some_and(|from| self.beat - from >= JUMP) {
            self.jumped = self.queued.then_some(self.beat);
            self.queued = false;
        }
    }

    fn meets(&mut self, now: f64) {
        if !(0.0..f64::from(LENGTH)).contains(&self.beat) {
            return;
        }
        let back = self.beat >= f64::from(TURN);
        let here = place(self.beat);
        let height = self.height();
        let mut hit = false;
        for obstacle in &mut self.obstacles {
            let [there, again] = &mut obstacle.met;
            let met = if back { again } else { there };
            let reach = (obstacle.kind.width() / 2.0 + CRAB_HALF) / UNITS_AN_EIGHTH;
            let close = (here - f64::from(obstacle.at)).abs() < reach;
            if close && !*met && height < obstacle.kind.height() * FORGIVEN {
                *met = true;
                hit = true;
            }
        }
        if hit {
            self.stumbled = Some(self.beat);
            if let Some(number) = self.next_note(now) {
                self.silent |= bit(number);
            }
        }
    }

    fn next_note(&self, now: f64) -> Option<usize> {
        let soonest = now + ALREADY_HANDED_OVER;
        let back = now >= f64::from(TURN);
        let begins = |note: &Note| {
            let played = if back { note.backwards() } else { *note };
            f64::from(played.start)
        };
        self.theme
            .iter()
            .zip(0_usize..)
            .filter(|(note, number)| begins(note) >= soonest && !self.is_silent(*number))
            .min_by(|(one, _), (other, _)| begins(one).total_cmp(&begins(other)))
            .map(|(_, number)| number)
    }
}

pub fn bit(number: usize) -> u64 {
    u32::try_from(number)
        .ok()
        .and_then(|number| 1_u64.checked_shl(number))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(seed: u64, offset: f64, frame: f64) -> Run {
        let mut run = Run::new(seed);
        run.reaches(-1.0);
        let mut presses: Vec<f64> = run
            .obstacles
            .iter()
            .flat_map(|obstacle| {
                let at = f64::from(obstacle.at);
                [at, f64::from(LENGTH) - at]
            })
            .map(|at| at - JUMP / 2.0 + offset)
            .collect();
        presses.sort_by(f64::total_cmp);
        let mut presses = presses.into_iter().peekable();
        let mut beat = -1.0;
        while !run.is_over() {
            beat += frame;
            run.reaches(beat);
            while presses.next_if(|at| *at <= beat).is_some() {
                run.jump();
            }
        }
        run
    }

    #[test]
    fn the_way_back_is_the_way_there_in_reverse() {
        for step in 0..=1440 {
            let beat = f64::from(step) / 10.0;
            assert!((place(beat) - place(f64::from(LENGTH) - beat)).abs() < 1e-9);
        }
        assert_eq!(place(0.0), 0.0);
        assert_eq!(place(144.0), 0.0);
        assert_eq!(place(40.0), 40.0);
        let mut last = place(0.0);
        for step in 1..=720 {
            let next = place(f64::from(step) / 10.0);
            assert!(next >= last && next - last < 0.1001);
            last = next;
        }
    }

    #[test]
    fn every_course_can_be_run_without_a_stumble_also_a_little_early_or_late() {
        for seed in 0..200 {
            for offset in [-0.3, 0.0, 0.3] {
                assert_eq!(played(seed, offset, 0.05).missed(), 0, "{seed} {offset}");
            }
        }
    }

    #[test]
    fn obstacles_stand_on_notes_with_room_between_them() {
        for seed in 0..200 {
            let run = Run::new(seed);
            assert!(run.obstacles.len() >= 5, "{seed}");
            for pair in run.obstacles.windows(2) {
                assert!(pair[1].at - pair[0].at >= APART);
            }
            for obstacle in &run.obstacles {
                assert!(run.theme.iter().any(|note| note.start == obstacle.at));
            }
        }
    }

    #[test]
    fn a_run_without_a_jump_goes_on_to_the_end_and_loses_notes() {
        let mut run = Run::new(1);
        run.reaches(-1.0);
        for frame in 0..=2880_u16 {
            run.reaches(f64::from(frame) / 20.0);
        }
        assert!(run.is_over());
        let hits = u32::try_from(run.obstacles.len()).unwrap();
        assert!(run.missed() > hits && run.missed() <= hits * 2);
    }

    #[test]
    fn a_stumble_silences_the_note_that_comes_next_before_it_begins() {
        let mut run = Run::new(1);
        run.reaches(-1.0);
        let first = run.obstacles[0].at;
        let mut beat = 0.0;
        while run.silent() == 0 {
            beat += 0.05;
            run.reaches(beat);
        }
        let number = run.theme.iter().position(|note| note.start == first);
        assert_eq!(run.silent(), bit(number.unwrap()));
        let seconds = (f64::from(first) - beat) / crate::score::EIGHTHS_A_SECOND;
        assert!(seconds > 0.15, "{seconds}");
    }

    fn until_silent(run: &mut Run, count: u32, end: f64) {
        let mut beat = run.beat();
        while run.missed() < count && beat < end {
            beat += STEP;
            run.reaches(beat);
        }
        assert_eq!(run.missed(), count);
    }

    fn with_one_at(at: u32) -> Run {
        let mut run = Run::new(3);
        run.obstacles = vec![Obstacle {
            at,
            kind: Kind::Shell,
            met: [false; 2],
        }];
        run
    }

    #[test]
    fn a_stumble_on_landing_takes_a_note_that_has_not_begun() {
        let mut run = with_one_at(8);
        run.reaches(6.2);
        run.jump();
        until_silent(&mut run, 1, 12.0);
        assert!(run.beat() > 8.0);
        assert_eq!(run.silent(), bit(3));
        assert_eq!(run.theme()[3].start, 12);
    }

    #[test]
    fn a_stumble_in_a_long_frame_takes_a_note_that_begins_after_the_frame() {
        let mut run = with_one_at(8);
        run.reaches(7.4);
        run.reaches(9.8);
        assert_eq!(run.silent(), bit(3));
        assert_eq!(run.theme()[3].start, 12);
    }

    #[test]
    fn a_stumble_while_the_picture_catches_up_takes_a_note_not_yet_heard() {
        let mut clock = crate::clock::Clock::default();
        let mut run = with_one_at(8);
        let mut heard = -LEAD / crate::score::EIGHTHS_A_SECOND;
        let mut frame = |run: &mut Run, millis: u64| {
            let passed = std::time::Duration::from_millis(millis);
            heard += passed.as_secs_f64();
            clock.goes_on(passed, Some(heard));
            run.hears(clock.heard_beat());
            run.reaches(clock.beat());
        };
        for _ in 0..200 {
            frame(&mut run, 20);
        }
        assert!((6.5..6.7).contains(&run.beat()));
        frame(&mut run, 600);
        assert!(run.beat() < 7.8);
        assert_eq!(run.silent(), bit(3));
        assert_eq!(run.theme()[3].start, 12);
    }

    #[test]
    fn a_second_stumble_on_the_way_back_takes_another_note() {
        let mut run = with_one_at(8);
        until_silent(&mut run, 1, 12.0);
        assert_eq!(run.silent(), bit(2));
        run.obstacles[0].at = 12;
        until_silent(&mut run, 2, 140.0);
        assert!(run.beat() > 130.0);
        assert_eq!(run.silent(), bit(2) | bit(1));
        let taken = run.theme()[1].backwards();
        assert!(f64::from(taken.start) > run.beat() + ALREADY_HANDED_OVER);
    }

    #[test]
    fn a_press_just_before_landing_jumps_again_and_an_earlier_one_does_not() {
        let mut run = Run::new(1);
        run.reaches(0.0);
        run.jump();
        run.reaches(1.0);
        run.jump();
        run.reaches(2.3);
        assert_eq!(run.height(), 0.0);
        run.jump();
        run.reaches(4.2);
        run.jump();
        run.reaches(5.0);
        assert!(run.height() > 1.0);
    }

    #[test]
    fn the_result_does_not_depend_on_how_often_the_screen_is_drawn() {
        let slow = played(5, 0.0, 0.2);
        let quick = played(5, 0.0, 0.01);
        assert_eq!(slow.missed(), quick.missed());
    }
}
