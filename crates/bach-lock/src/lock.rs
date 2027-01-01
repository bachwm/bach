use std::cell::RefCell;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::rc::Rc;
use std::time::Instant;

use bach_kit::window::waits;
use bach_locale::Texts;
use bach_theme::Followed;
use rustix::event::PollFlags;
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};

use crate::lines::{Heard, Line};
use crate::look::{Backdrop, Faces, Tones};
use crate::program::{Given, a_secret, shows};
use crate::typing::Typing;
use crate::wall::Places;

const CONTRACT: &[u8] = b"guarded 1";
const TROUBLES: usize = 8;
const TROUBLE: usize = 200;
const HANDLES: usize = 2;

pub fn serves(line: OwnedFd, named: impl Fn(&str) -> Option<OsString>) -> Result<(), String> {
    let bach = Line::from(line);
    bach.says(&[CONTRACT])?;
    let places = Places::named(&named);
    loop {
        waits(&[(bach.as_fd(), PollFlags::IN)], None)?;
        let (said, handles) = match bach.hears()? {
            Heard::Nothing => continue,
            Heard::Closed => return Ok(()),
            Heard::Said(said, handles) => (said, handles),
        };
        match said.split_once(' ').unwrap_or((&said, "")) {
            ("prepare", _) => return prepares(&bach, places.as_ref(), &named),
            ("refused", spoken) => {
                return Err(format!("this Bach speaks another contract: {spoken}"));
            }
            ("lock", number) => {
                let first = number == "1";
                let saved = places.filter(|_| first).and_then(|places| places.saved());
                let backdrop = saved.unwrap_or_else(|| Backdrop::plain(Tones::BUILT_IN));
                let texts = Rc::new(Texts::of_the_lock(&named));
                let given = Given::new(&named, &texts, backdrop);
                let [wayland, guard] = two(handles, "the lock")?;
                let typing = Typing::new(Line::from(guard), a_secret(), texts, Instant::now());
                return shows(&bach, wayland, Box::new(typing), given);
            }
            _ => {}
        }
    }
}

pub fn two(handles: Vec<OwnedFd>, with: &str) -> Result<[OwnedFd; HANDLES], String> {
    <[OwnedFd; HANDLES]>::try_from(handles)
        .map_err(|came| format!("two handles were to come with {with}, not {}", came.len()))
}

fn worn(named: impl Fn(&str) -> Option<OsString>) -> (Tones, Vec<String>) {
    let mut theme = Followed::named(named);
    let troubles = RefCell::new(Vec::new());
    theme.looks(|trouble| troubles.borrow_mut().push(trouble.to_string()));
    (Tones::of(&theme.dark()), troubles.into_inner())
}

fn prepares(
    bach: &Line,
    places: Option<&Places>,
    named: impl Fn(&str) -> Option<OsString>,
) -> Result<(), String> {
    let no_home = "the session names no home folder, so there is no background";
    let (tones, unread) = worn(named);
    let (kept, mut troubles) = places.map_or_else(
        || (None, vec![no_home.to_string()]),
        |places| places.prepares(tones),
    );
    troubles.extend(unread);
    if Faces::built_in().is_none() {
        troubles.insert(0, "the built-in font cannot be read".to_string());
    }
    for trouble in troubles.iter().take(TROUBLES) {
        let text: String = trouble
            .chars()
            .map(|letter| if letter.is_control() { ' ' } else { letter })
            .take(TROUBLE)
            .collect();
        bach.says(&[b"trouble ", text.as_bytes()])?;
    }
    let picture = kept.and_then(|kept| sealed(&kept.shared()).ok());
    bach.hands(&[b"ready"], picture.as_ref().map(AsFd::as_fd))
}

fn sealed(picture: &[u8]) -> io::Result<OwnedFd> {
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    let mut file = File::from(memfd_create("bach-lock-picture", flags)?);
    file.write_all(picture)?;
    let stays = SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE | SealFlags::SEAL;
    fcntl_add_seals(&file, stays)?;
    Ok(file.into())
}
