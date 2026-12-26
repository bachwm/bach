use crate::run::{LEAD, bit};
use crate::score::{EIGHTHS_A_SECOND, Sounding, Voice, both_voices};

pub const RATE: u32 = 48_000;
pub const BLOCK: usize = 480;
const RATE_F: f64 = RATE as f64;
const EIGHTH: i64 = (RATE_F / EIGHTHS_A_SECOND) as i64;
const PARTIALS: usize = 4;
const LOUDNESS: f32 = 0.17;
const SEA: f32 = 0.05;
const ROOM: f32 = 0.22;
const ATTACK: f32 = 0.014;
const RELEASE: f32 = 0.16;
const CUT: f32 = 0.05;
const QUIET: f32 = 0.0002;
const VOICES_MOST: usize = 24;
const WALLS: [usize; 4] = [1687, 1931, 2203, 2521];
const BETWEEN_EARS: usize = 41;

pub type Pair = [f32; 2];

pub fn first_sample() -> i64 {
    -((LEAD * RATE_F / EIGHTHS_A_SECOND) as i64)
}

struct Tone {
    angle: [f32; PARTIALS],
    step: [f32; PARTIALS],
    level: [f32; PARTIALS],
    fade: [f32; PARTIALS],
    age: f32,
    left: i64,
    gate: f32,
    theme: Option<usize>,
    side: Pair,
}

impl Tone {
    fn new(sounding: &Sounding) -> Tone {
        let semitones = f32::from(sounding.note.pitch) - 69.0;
        let pitch = 440.0 * (semitones / 12.0).exp2();
        let (levels, lasts, side) = match sounding.voice {
            Voice::First => ([1.0, 0.34, 0.12, 0.05], 1.5, [0.9, 0.5]),
            Voice::Second => ([1.0, 0.16, 0.22, 0.03], 1.2, [0.5, 0.9]),
        };
        let mut number = 0.0;
        let step = [(); PARTIALS].map(|()| {
            number += 1.0;
            std::f32::consts::TAU * pitch * number / RATE as f32
        });
        let mut number = 0.0;
        let fade = [(); PARTIALS].map(|()| {
            number += 1.0;
            (-number / (lasts * RATE as f32)).exp()
        });
        Tone {
            angle: [0.0; PARTIALS],
            step,
            level: levels,
            fade,
            age: 0.0,
            left: i64::from(sounding.note.length) * EIGHTH,
            gate: 1.0,
            theme: sounding.theme,
            side,
        }
    }

    fn next(&mut self, cut: bool) -> f32 {
        let parts = self
            .angle
            .iter_mut()
            .zip(&self.step)
            .zip(self.level.iter_mut().zip(&self.fade));
        let mut sum = 0.0;
        for ((angle, step), (level, fade)) in parts {
            sum += angle.sin() * *level;
            *angle = (*angle + step) % std::f32::consts::TAU;
            *level *= fade;
        }
        self.age += 1.0 / RATE as f32;
        self.left = self.left.saturating_sub(1);
        if cut {
            self.gate *= (-1.0 / (CUT * RATE as f32)).exp();
        } else if self.left <= 0 {
            self.gate *= (-1.0 / (RELEASE * RATE as f32)).exp();
        }
        sum * (self.age / ATTACK).min(1.0) * self.gate
    }
}

struct Wall {
    held: Vec<f32>,
    at: usize,
    dull: f32,
}

impl Wall {
    fn new(length: usize) -> Wall {
        Wall {
            held: vec![0.0; length],
            at: 0,
            dull: 0.0,
        }
    }

    fn echo(&mut self, given: f32) -> f32 {
        let length = self.held.len();
        let Some(slot) = self.held.get_mut(self.at) else {
            return 0.0;
        };
        let back = *slot;
        self.dull += (back - self.dull) * 0.35;
        *slot = given + self.dull * 0.82;
        self.at = self.at.saturating_add(1);
        if self.at >= length {
            self.at = 0;
        }
        back
    }
}

struct Sea {
    seed: u32,
    low: f32,
    lower: f32,
    age: f32,
}

impl Sea {
    fn next(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let noise = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        self.age += 1.0 / RATE as f32;
        let swell = 0.5 + 0.5 * (self.age * std::f32::consts::TAU / 7.5).sin();
        self.low += (noise - self.low) * (0.02 + 0.05 * swell);
        self.lower += (self.low - self.lower) * 0.004;
        (self.low - self.lower) * (0.25 + 0.75 * swell * swell)
    }
}

pub struct Music {
    notes: Vec<Sounding>,
    next: usize,
    at: Option<i64>,
    tones: Vec<Tone>,
    left: [Wall; 4],
    right: [Wall; 4],
    sea: Sea,
}

impl Default for Music {
    fn default() -> Music {
        Music {
            notes: both_voices(),
            next: 0,
            at: None,
            tones: Vec::new(),
            left: WALLS.map(Wall::new),
            right: WALLS.map(|length| Wall::new(length.saturating_add(BETWEEN_EARS))),
            sea: Sea {
                seed: 0x1747_1079,
                low: 0.0,
                lower: 0.0,
                age: 0.0,
            },
        }
    }
}

impl Music {
    pub fn begin(&mut self) {
        self.at = Some(first_sample());
        self.next = 0;
        self.tones.clear();
    }

    pub fn at(&self) -> Option<i64> {
        self.at
    }

    pub fn play(&mut self, block: &mut [Pair], silent: u64, paused: bool) {
        for out in block {
            let mut sum = [0.0; 2];
            if !paused {
                self.strikes(silent);
                for tone in &mut self.tones {
                    let cut = tone.theme.is_some_and(|number| silent & bit(number) != 0);
                    let sound = tone.next(cut) * LOUDNESS;
                    for (sum, side) in sum.iter_mut().zip(tone.side) {
                        *sum += sound * side;
                    }
                }
            }
            let sea = self.sea.next() * SEA;
            let [left, right] = sum;
            let echo = |walls: &mut [Wall; 4], given: f32| -> f32 {
                walls.iter_mut().map(|wall| wall.echo(given)).sum()
            };
            *out = [
                (left + echo(&mut self.left, left) * ROOM + sea).tanh(),
                (right + echo(&mut self.right, right) * ROOM + sea).tanh(),
            ];
        }
        self.tones
            .retain(|tone| tone.gate > QUIET && tone.level.iter().any(|level| *level > QUIET));
    }

    fn strikes(&mut self, silent: u64) {
        let Some(at) = self.at.as_mut() else { return };
        while let Some(sounding) = self
            .notes
            .get(self.next)
            .filter(|sounding| i64::from(sounding.note.start) * EIGHTH <= *at)
        {
            let heard = sounding
                .theme
                .is_none_or(|number| silent & bit(number) == 0);
            if heard && self.tones.len() < VOICES_MOST {
                self.tones.push(Tone::new(sounding));
            }
            self.next = self.next.saturating_add(1);
        }
        *at = at.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::{LENGTH, theme};

    fn whole(silent: u64) -> (Music, Vec<Pair>) {
        let mut music = Music::default();
        music.begin();
        let samples = usize::try_from(i64::from(LENGTH) * EIGHTH - first_sample()).unwrap();
        let mut heard = vec![[0.0; 2]; samples];
        for block in heard.chunks_mut(BLOCK) {
            music.play(block, silent, false);
        }
        (music, heard)
    }

    fn strength(heard: &[Pair], eighth: i64, pitch: u8) -> f32 {
        let from = usize::try_from(eighth * EIGHTH - first_sample()).unwrap();
        let step =
            std::f32::consts::TAU * 440.0 * ((f32::from(pitch) - 69.0) / 12.0).exp2() / RATE as f32;
        let (mut sine, mut cosine) = (0.0_f32, 0.0_f32);
        let part = &heard[from..from + usize::try_from(EIGHTH).unwrap()];
        for (at, [left, right]) in part.iter().enumerate() {
            let angle = step * at as f32;
            sine += (left + right) * angle.sin();
            cosine += (left + right) * angle.cos();
        }
        sine.hypot(cosine) / part.len() as f32
    }

    #[test]
    fn an_eighth_is_a_whole_number_of_samples_and_the_piece_a_minute() {
        assert_eq!(EIGHTH, 20_000);
        assert_eq!(EIGHTH * i64::from(LENGTH), i64::from(RATE) * 60);
    }

    #[test]
    fn a_silenced_note_is_gone_in_both_voices_and_its_neighbours_stay() {
        let (_, all) = whole(0);
        let (_, without) = whole(bit(2));
        let note = theme()[2];
        for start in [note.start, note.backwards().start] {
            let start = i64::from(start);
            let (before, after) = (
                strength(&all, start, note.pitch),
                strength(&without, start, note.pitch),
            );
            assert!(after < before * 0.5, "{start} {before} {after}");
        }
        let kept = theme()[3];
        let start = i64::from(kept.start);
        let (before, after) = (
            strength(&all, start, kept.pitch),
            strength(&without, start, kept.pitch),
        );
        assert!((after - before).abs() < before * 0.2, "{before} {after}");
    }

    #[test]
    fn the_sound_never_comes_near_the_limit_and_dies_away() {
        let (mut music, heard) = whole(0);
        let loudest = heard
            .iter()
            .flatten()
            .fold(0.0_f32, |most, s| most.max(s.abs()));
        assert!((0.2..0.9).contains(&loudest), "{loudest}");
        let mut after = vec![[0.0; 2]; 6 * RATE as usize];
        music.play(&mut after, 0, false);
        assert!(music.tones.is_empty());
        let end = after.iter().rev().take(RATE as usize).flatten();
        assert!(end.fold(0.0_f32, |most, s| most.max(s.abs())) < 0.06);
    }

    #[test]
    fn a_pause_holds_the_music_where_it_is() {
        let mut music = Music::default();
        assert_eq!(music.at(), None);
        music.begin();
        let mut block = [[0.0; 2]; BLOCK];
        music.play(&mut block, 0, false);
        let at = music.at();
        music.play(&mut block, 0, true);
        assert_eq!(music.at(), at);
    }
}
