use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::sound::{BLOCK, Music, Pair, RATE};

const PIPE: usize = 16 * 1024;
const BYTES_A_PAIR: usize = 4;
const HELD_BY_THE_PLAYER: f64 = 0.04;
const TAKEN_AT_ONCE: f64 = 0.5;
const A_BLOCK: Duration = Duration::from_millis(BLOCK as u64 * 1000 / RATE as u64);
const SETTLED: Duration = Duration::from_secs(2);

const PLAYERS: [(&str, &[&str]); 3] = [
    (
        "pw-cat",
        &[
            "--playback",
            "--raw",
            "--rate",
            "48000",
            "--channels",
            "2",
            "--format",
            "s16",
            "--latency",
            "40ms",
            "-",
        ],
    ),
    (
        "pacat",
        &[
            "--playback",
            "--raw",
            "--rate=48000",
            "--channels=2",
            "--format=s16le",
            "--latency-msec=40",
        ],
    ),
    (
        "aplay",
        &[
            "-q", "-t", "raw", "-r", "48000", "-c", "2", "-f", "S16_LE", "-B", "40000",
        ],
    ),
];

const PLAYING: u8 = 1;
const NONE: u8 = 2;

#[derive(Default)]
struct Pace {
    ahead: f64,
}

impl Pace {
    fn is_too_quick(&mut self, handed: Duration, passed: Duration) -> bool {
        self.ahead = (self.ahead + handed.as_secs_f64() - passed.as_secs_f64()).max(0.0);
        self.ahead > TAKEN_AT_ONCE
    }
}

#[derive(Default)]
struct Told {
    runs: AtomicU32,
    silent: AtomicU64,
    paused: AtomicBool,
    quiet: AtomicBool,
    state: AtomicU8,
    begun: AtomicU32,
    written: AtomicI64,
}

#[derive(Default)]
pub struct Player {
    told: Arc<Told>,
}

impl Player {
    pub fn start() -> Player {
        let player = Player::default();
        let told = Arc::clone(&player.told);
        let started = std::thread::Builder::new()
            .name("bach-crab-sound".to_string())
            .spawn(move || {
                let mut music = Music::default();
                for (program, args) in PLAYERS {
                    if plays_to_the_end(program, args, &mut music, &told) {
                        break;
                    }
                }
                told.state.store(NONE, Ordering::Release);
            });
        if started.is_err() {
            player.told.state.store(NONE, Ordering::Release);
        }
        player
    }

    pub fn begin(&self) {
        self.told.silent.store(0, Ordering::Release);
        self.told.runs.fetch_add(1, Ordering::AcqRel);
    }

    pub fn silence(&self, silent: u64) {
        self.told.silent.store(silent, Ordering::Release);
    }

    pub fn pause(&self, paused: bool) {
        self.told.paused.store(paused, Ordering::Release);
    }

    pub fn quiet(&self, quiet: bool) {
        self.told.quiet.store(quiet, Ordering::Release);
    }

    pub fn is_missing(&self) -> bool {
        self.told.state.load(Ordering::Acquire) == NONE
    }

    pub fn heard(&self) -> Option<f64> {
        let told = &self.told;
        let current = told.begun.load(Ordering::Acquire) == told.runs.load(Ordering::Acquire);
        if !current || told.state.load(Ordering::Acquire) != PLAYING {
            return None;
        }
        let written = told.written.load(Ordering::Acquire) as f64;
        let waiting = (PIPE / BYTES_A_PAIR) as f64;
        Some((written - waiting) / f64::from(RATE) - HELD_BY_THE_PLAYER)
    }
}

fn plays_to_the_end(program: &str, args: &[&str], music: &mut Music, told: &Told) -> bool {
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let since = Instant::now();
    feed(&mut child, music, told, since);
    let _ = child.kill();
    let _ = child.wait();
    since.elapsed() > SETTLED
}

fn feed(child: &mut Child, music: &mut Music, told: &Told, since: Instant) {
    let Some(mut pipe) = child.stdin.take() else {
        return;
    };
    let _ = rustix::pipe::fcntl_setpipe_size(&pipe, PIPE);
    let mut block: [Pair; BLOCK] = [[0.0; 2]; BLOCK];
    let mut bytes = Vec::with_capacity(BLOCK * BYTES_A_PAIR);
    let mut pace = Pace::default();
    let mut last = since;
    loop {
        let run = told.runs.load(Ordering::Acquire);
        if run != told.begun.load(Ordering::Acquire) {
            music.begin();
        }
        music.play(
            &mut block,
            told.silent.load(Ordering::Acquire),
            told.paused.load(Ordering::Acquire),
        );
        let loudness = if told.quiet.load(Ordering::Acquire) {
            0.0
        } else {
            f32::from(i16::MAX)
        };
        bytes.clear();
        for sample in block.iter().flatten() {
            bytes.extend_from_slice(&((sample * loudness) as i16).to_le_bytes());
        }
        if pipe.write_all(&bytes).is_err() {
            return;
        }
        if let Some(at) = music.at() {
            told.written.store(at, Ordering::Release);
            told.begun.store(run, Ordering::Release);
        }
        let now = Instant::now();
        if pace.is_too_quick(A_BLOCK, now.saturating_duration_since(last)) {
            std::thread::sleep(A_BLOCK);
        }
        last = now;
        if since.elapsed() > SETTLED {
            told.state.store(PLAYING, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_a_hundredth_of_a_second() {
        assert_eq!(A_BLOCK, Duration::from_millis(10));
    }

    #[test]
    fn a_player_that_takes_everything_at_once_is_held_to_real_time() {
        let mut pace = Pace::default();
        let (mut slept, mut handed) = (Duration::ZERO, Duration::ZERO);
        let mut passed = Duration::ZERO;
        for _ in 0..1000 {
            handed += A_BLOCK;
            let waits = pace.is_too_quick(A_BLOCK, passed);
            passed = if waits { A_BLOCK } else { Duration::ZERO };
            slept += passed;
        }
        assert!(handed - slept < Duration::from_millis(600));
    }

    #[test]
    fn a_player_that_keeps_time_or_stood_still_is_never_held() {
        let mut pace = Pace::default();
        for block in 0..1000 {
            let passed = match block {
                0..12 => Duration::ZERO,
                500 => Duration::from_secs(3),
                501..513 => Duration::ZERO,
                _ => A_BLOCK,
            };
            assert!(!pace.is_too_quick(A_BLOCK, passed));
        }
    }
}
