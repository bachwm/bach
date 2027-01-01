mod asking;

use std::ffi::OsString;
use std::os::fd::{AsFd, OwnedFd};
use std::rc::Rc;
use std::time::Instant;

use bach_kit::window::waits;
use bach_locale::Texts;
use rustix::event::PollFlags;
use rustix::fs::{SealFlags, fcntl_get_seals, fstat};
use rustix::io::Errno;

use crate::lines::{Heard, Line};
use crate::lock::two;
use crate::look::{Backdrop, SHARED_BYTES, Tones};
use crate::program::{Given, a_secret, shows};
use asking::Asking;

const CONTRACT: &[u8] = b"login 1";

pub fn serves(line: OwnedFd, named: impl Fn(&str) -> Option<OsString>) -> Result<(), String> {
    let bach = Line::from(line);
    bach.says(&[CONTRACT])?;
    let mut backdrop = None;
    loop {
        waits(&[(bach.as_fd(), PollFlags::IN)], None)?;
        let (said, handles) = match bach.hears()? {
            Heard::Nothing => continue,
            Heard::Closed => return Ok(()),
            Heard::Said(said, handles) => (said, handles),
        };
        match said.split_once(' ').unwrap_or((&said, "")) {
            ("refused", spoken) => {
                return Err(format!("this Bach speaks another contract: {spoken}"));
            }
            ("picture", _) => backdrop = shared(handles),
            ("start", _) => {
                let texts = Rc::new(Texts::of_the_login(&named));
                let backdrop = backdrop.unwrap_or_else(|| Backdrop::plain(Tones::BUILT_IN));
                let given = Given::new(&named, &texts, backdrop);
                let [wayland, guard] = two(handles, "the start")?;
                let asking = Asking::new(Line::from(guard), a_secret(), texts, Instant::now());
                return shows(&bach, wayland, Box::new(asking), given);
            }
            _ => {}
        }
    }
}

fn shared(handles: Vec<OwnedFd>) -> Option<Backdrop> {
    let picture = handles.into_iter().next()?;
    let whole = fstat(&picture).is_ok_and(|file| usize::try_from(file.st_size) == Ok(SHARED_BYTES));
    let stays = SealFlags::SHRINK | SealFlags::WRITE;
    if !whole || !fcntl_get_seals(&picture).is_ok_and(|seals| seals.contains(stays)) {
        return None;
    }
    let mut bytes = vec![0; SHARED_BYTES];
    let mut filled = 0;
    while let Some(room) = bytes.get_mut(filled..).filter(|room| !room.is_empty()) {
        match rustix::io::pread(&picture, room, filled as u64) {
            Ok(0) => return None,
            Ok(read) => filled += read,
            Err(Errno::INTR) => {}
            Err(_) => return None,
        }
    }
    Backdrop::from_shared(&bytes)
}
