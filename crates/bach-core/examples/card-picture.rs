use std::fs::{self, File};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode, Stdio};

use smithay::reexports::drm::Device;
use smithay::reexports::drm::buffer::{Buffer, DrmFourcc};
use smithay::reexports::drm::control::Device as ControlDevice;
use smithay::reexports::rustix::fs::OFlags;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 32;
const SCREEN: (u32, u32) = (1024, 768);
const RECORDED: &str = "--recorded";
const USAGE: &str = "usage: card-picture [--recorded] PROGRAM [ARGS]";
const DEVICES: &str = "/dev/dri";

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Device for Card {}
impl ControlDevice for Card {}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("card-picture: {why}");
            ExitCode::FAILURE
        }
    }
}

fn card() -> Result<Card, String> {
    let path = fs::read_dir(DEVICES)
        .map_err(|e| format!("cannot read {DEVICES}: {e}"))?
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("card"))
        .ok_or("there is no graphics card")?
        .path();
    File::options()
        .read(true)
        .write(true)
        .open(&path)
        .map(Card)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))
}

#[expect(
    clippy::disallowed_methods,
    reason = "a program of the tests that holds nothing but the picture it hands over; Bach itself starts programs through its starter (ADR 0191)"
)]
fn run() -> Result<(), String> {
    let mut words = std::env::args_os().skip(1).peekable();
    let recorded = words.next_if(|word| word == RECORDED).is_some();
    let program = words.next().ok_or(USAGE)?;
    let (width, height) = if recorded { SCREEN } else { (WIDTH, HEIGHT) };
    let card = card()?;
    let mut picture = card
        .create_dumb_buffer((width, height), DrmFourcc::Xrgb8888, 32)
        .map_err(|e| format!("cannot make a picture in the graphics card: {e}"))?;
    card.map_dumb_buffer(&mut picture)
        .map_err(|e| format!("cannot paint the picture: {e}"))?
        .as_mut()
        .fill(if recorded { 0 } else { 0x7f });
    let flags = OFlags::CLOEXEC | OFlags::RDWR;
    let file = card
        .buffer_to_prime_fd(picture.handle(), flags.bits())
        .map_err(|e| format!("cannot hand the picture over: {e}"))?;
    let mut command = Command::new(&program);
    command
        .args(words)
        .args([width, height, picture.pitch()].map(|number| number.to_string()))
        .stdin(Stdio::from(file));
    if !recorded {
        let failed = command.exec();
        return Err(format!("cannot start {}: {failed}", program.display()));
    }
    let ended = command
        .status()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    if !ended.success() {
        return Err(format!("{} ended with {ended}", program.display()));
    }
    let map = card
        .map_dumb_buffer(&mut picture)
        .map_err(|e| format!("cannot read the picture: {e}"))?;
    let pixels = map.chunks_exact(4);
    let lit = pixels.filter(|pixel| pixel.iter().take(3).any(|part| *part != 0));
    println!("card-picture: lit pixels {}", lit.count());
    Ok(())
}
