mod canvas;
mod clock;
mod player;
mod run;
mod scene;
mod score;
mod sound;
mod terminal;

use std::ffi::OsString;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use canvas::Canvas;
use clock::Clock;
use player::Player;
use run::Run;
use scene::{FAINT, LEAST_COLUMNS, LEAST_ROWS, TEXT};
use score::EIGHTHS_A_SECOND;
use terminal::{Key, Terminal};

const USAGE: &str = "usage: bach-crab\n\nA crab runs along the beach to Bach's crab canon and back again.\nSpace jumps, p pauses, m turns the sound off and on, q leaves.";
const FRAME: Duration = Duration::from_millis(20);
const RESTS_AFTER: f64 = 5.0;
const WITHOUT_PICTURES: [&str; 2] = ["dumb", "linux"];
const LANGUAGE: [&str; 3] = ["LC_ALL", "LC_CTYPE", "LANG"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Title,
    Running,
    Paused,
    Over,
}

struct Game {
    stage: Stage,
    run: Run,
    clock: Clock,
    player: Player,
    quiet: bool,
    waves: f64,
}

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bach-crab") {
        return ended;
    }
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let [only] = args.as_slice()
        && (only == "--help" || only == "-h")
    {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if !args.is_empty() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match plays() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bach-crab: {e}");
            ExitCode::FAILURE
        }
    }
}

fn can_show_pictures(variable: impl Fn(&str) -> Option<OsString>) -> bool {
    let told = |name: &str| variable(name).filter(|value| !value.is_empty());
    let terminal = told("TERM").is_some_and(|name| WITHOUT_PICTURES.iter().all(|no| name != *no));
    let language = LANGUAGE.iter().find_map(|name| told(name));
    let letters = language.is_some_and(|language| {
        let language = language.to_string_lossy().to_ascii_lowercase();
        language.contains("utf-8") || language.contains("utf8")
    });
    terminal && letters
}

fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64)
}

fn plays() -> Result<(), String> {
    if !can_show_pictures(|name| std::env::var_os(name)) {
        return Err(
            "this terminal cannot draw the beach; it needs colours and UTF-8, as kitty and foot have"
                .to_string(),
        );
    }
    let all_colours =
        std::env::var_os("COLORTERM").is_some_and(|value| value == "truecolor" || value == "24bit");
    let mut terminal = Terminal::open()?;
    let mut game = Game {
        stage: Stage::Title,
        run: Run::new(seed()),
        clock: Clock::default(),
        player: Player::start(),
        quiet: false,
        waves: 0.0,
    };
    let mut canvas = Canvas::new(0, 0);
    let mut last = Instant::now();
    loop {
        let rest = FRAME.saturating_sub(last.elapsed());
        for key in terminal.keys(rest) {
            if key == Key::Leave {
                return Ok(());
            }
            game.hears(key);
        }
        if last.elapsed() < FRAME {
            continue;
        }
        let now = Instant::now();
        game.goes_on(now.saturating_duration_since(last));
        last = now;
        let size = terminal.size();
        if canvas.size() != size {
            canvas = Canvas::new(size.0, size.1);
        }
        if size.0 < LEAST_COLUMNS || size.1 < LEAST_ROWS {
            game.pauses();
            canvas.clear();
            canvas.write(size.1 / 2, "a bigger window, please", TEXT);
        } else {
            game.draws(&mut canvas);
        }
        terminal
            .show(&canvas.changes(all_colours))
            .map_err(|e| format!("cannot write to the terminal: {e}"))?;
    }
}

impl Game {
    fn hears(&mut self, key: Key) {
        match (key, self.stage) {
            (Key::Jump, Stage::Title) => self.begins(),
            (Key::Jump, Stage::Over) if self.rested() => self.begins(),
            (Key::Jump, Stage::Running) => self.run.jump(),
            (Key::Jump | Key::Pause, Stage::Paused) => {
                self.stage = Stage::Running;
                self.player.pause(false);
            }
            (Key::Pause, Stage::Running) => self.pauses(),
            (Key::Quiet, _) => {
                self.quiet = !self.quiet;
                self.player.quiet(self.quiet);
            }
            _ => {}
        }
    }

    fn rested(&self) -> bool {
        self.clock.beat() > f64::from(score::LENGTH) + RESTS_AFTER
    }

    fn begins(&mut self) {
        self.run = Run::new(seed());
        self.clock = Clock::default();
        self.player.begin();
        self.stage = Stage::Running;
    }

    fn pauses(&mut self) {
        if self.stage == Stage::Running {
            self.stage = Stage::Paused;
            self.player.pause(true);
        }
    }

    fn goes_on(&mut self, passed: Duration) {
        match self.stage {
            Stage::Title => self.waves += passed.as_secs_f64() * EIGHTHS_A_SECOND,
            Stage::Paused => {}
            Stage::Running | Stage::Over => {
                self.clock.goes_on(passed, self.player.heard());
                self.run.hears(self.clock.heard_beat());
                self.run.reaches(self.clock.beat());
                self.player.silence(self.run.silent());
                if self.run.is_over() {
                    self.stage = Stage::Over;
                }
            }
        }
    }

    fn draws(&self, canvas: &mut Canvas) {
        let tide = scene::tide(self.run.beat()) + self.waves;
        scene::draw(canvas, &self.run, tide);
        let (_, rows) = canvas.size();
        let row = rows / 6;
        let below = |lines: usize| row.saturating_add(lines);
        match self.stage {
            Stage::Title => {
                canvas.write(row, "C R A B   C A N O N", TEXT);
                canvas.write(below(1), "music by J. S. Bach, 1747", FAINT);
                canvas.write(below(3), "press space to begin", TEXT);
                let sound = if self.player.is_missing() {
                    "no sound here: pw-cat, pacat and aplay are missing or do not play"
                } else {
                    "space jumps   p pauses   m sound   q leaves"
                };
                canvas.write(rows.saturating_sub(2), sound, TEXT);
            }
            Stage::Paused => canvas.write(row, "paused", TEXT),
            Stage::Over => {
                canvas.write(row, &result(self.run.missed()), TEXT);
                if self.rested() {
                    canvas.write(below(2), "space: again   q: leave", FAINT);
                }
            }
            Stage::Running => {}
        }
    }
}

fn result(missed: u32) -> String {
    match missed {
        0 => "the whole canon, there and back".to_string(),
        1 => "one note stayed silent".to_string(),
        many => format!("{many} notes stayed silent"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(terminal: &'static str, language: &'static str) -> bool {
        can_show_pictures(|name| match name {
            "TERM" => Some(terminal.into()),
            "LANG" => Some(language.into()),
            _ => None,
        })
    }

    #[test]
    fn terminals_that_cannot_draw_are_refused() {
        assert!(told("xterm-kitty", "en_US.UTF-8"));
        assert!(told("foot", "C.utf8"));
        assert!(!told("linux", "en_US.UTF-8"));
        assert!(!told("xterm", "C"));
        assert!(!told("", "C.UTF-8"));
    }
}
