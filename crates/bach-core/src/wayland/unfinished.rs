use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustix::event::{PollFd, PollFlags, Timespec, epoll, poll};
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::wayland::compositor::{Blocker, BlockerState};

use super::points::Point;

pub struct Until(Arc<AtomicBool>);

impl Blocker for Until {
    fn state(&self) -> BlockerState {
        if self.0.load(Ordering::Acquire) {
            BlockerState::Released
        } else {
            BlockerState::Pending
        }
    }
}

pub enum Sign {
    Plane(Dmabuf, usize),
    Point {
        told: OwnedFd,
        of: Point,
        asked: bool,
    },
}

impl Sign {
    pub fn of_a_point(told: OwnedFd, of: Point, asked: bool) -> Option<Sign> {
        let done = finished(&[told.as_fd()], PollFlags::IN) == [true];
        (!done).then_some(Sign::Point { told, of, asked })
    }

    fn file(&self) -> Option<BorrowedFd<'_>> {
        match self {
            Sign::Plane(picture, plane) => picture.handles().nth(*plane),
            Sign::Point { told, .. } => Some(told.as_fd()),
        }
    }
}

struct Commit<A, S> {
    app: A,
    signs: Vec<(S, RawFd)>,
    finished: Arc<AtomicBool>,
}

struct Watched {
    sign: Sign,
    wanted: usize,
}

pub struct Asked<S> {
    pub surface: S,
    pub signs: Vec<Sign>,
}

pub struct Unfinished<A, S> {
    watched: OwnedFd,
    signs: HashMap<RawFd, Watched>,
    commits: Vec<Commit<A, S>>,
}

fn finished(files: &[BorrowedFd<'_>], how: PollFlags) -> Vec<bool> {
    let mut asked: Vec<PollFd<'_>> = files
        .iter()
        .map(|file| PollFd::from_borrowed_fd(*file, how))
        .collect();
    match poll(&mut asked, Some(&Timespec::default())) {
        Ok(_) => asked
            .iter()
            .map(|file| !file.revents().is_empty())
            .collect(),
        Err(_) => vec![false; files.len()],
    }
}

pub fn unfinished(picture: &Dmabuf) -> Vec<Sign> {
    let files: Vec<BorrowedFd<'_>> = picture.handles().collect();
    let done = finished(&files, PollFlags::IN);
    (0..files.len())
        .zip(done)
        .filter(|(_, done)| !done)
        .map(|(plane, _)| Sign::Plane(picture.clone(), plane))
        .collect()
}

pub fn writable(picture: &Dmabuf) -> bool {
    let files: Vec<BorrowedFd<'_>> = picture.handles().collect();
    finished(&files, PollFlags::OUT)
        .into_iter()
        .all(|done| done)
}

impl<A: Clone + PartialEq, S: Clone + PartialEq> Unfinished<A, S> {
    pub fn beside(clients: BorrowedFd<'_>) -> Result<Unfinished<A, S>, String> {
        let failed = |e| format!("cannot watch the Wayland clients: {e}");
        let watched = epoll::create(epoll::CreateFlags::CLOEXEC).map_err(failed)?;
        epoll::add(
            &watched,
            clients,
            epoll::EventData::new_u64(0),
            epoll::EventFlags::IN,
        )
        .map_err(failed)?;
        Ok(Unfinished {
            watched,
            signs: HashMap::new(),
            commits: Vec::new(),
        })
    }

    pub fn watched(&self) -> BorrowedFd<'_> {
        self.watched.as_fd()
    }

    pub fn is_empty(&self) -> bool {
        self.commits.is_empty()
    }

    #[cfg(test)]
    pub fn signs(&self) -> usize {
        self.signs.len()
    }

    pub fn has(&self, app: &A) -> bool {
        self.commits.iter().any(|commit| commit.app == *app)
    }

    pub fn awaits(&mut self, app: A, asked: Vec<Asked<S>>) -> Until {
        let mut signs = Vec::new();
        for Asked {
            surface,
            signs: asked,
        } in asked
        {
            signs.extend(
                asked
                    .into_iter()
                    .filter_map(|sign| Some((surface.clone(), self.watches(sign)?))),
            );
        }
        let finished = Arc::new(AtomicBool::new(false));
        self.commits.push(Commit {
            app,
            signs,
            finished: Arc::clone(&finished),
        });
        Until(finished)
    }

    fn watches(&mut self, sign: Sign) -> Option<RawFd> {
        let file = sign.file()?;
        let raw = file.as_raw_fd();
        match self.signs.entry(raw) {
            Entry::Occupied(mut known) => known.get_mut().wanted += 1,
            Entry::Vacant(new) => {
                let _ = epoll::add(
                    &self.watched,
                    file,
                    epoll::EventData::new_u64(0),
                    epoll::EventFlags::IN,
                );
                new.insert(Watched { sign, wanted: 1 });
            }
        }
        Some(raw)
    }

    pub fn unasked(&mut self) -> impl Iterator<Item = (&OwnedFd, &Point, &mut bool)> {
        self.signs
            .values_mut()
            .filter_map(|known| match &mut known.sign {
                Sign::Point { told, of, asked } if !*asked => Some((&*told, &*of, asked)),
                _ => None,
            })
    }

    pub fn finished(&mut self) -> Vec<A> {
        let (raws, files): (Vec<RawFd>, Vec<BorrowedFd<'_>>) = self
            .signs
            .iter()
            .filter_map(|(raw, known)| Some((*raw, known.sign.file()?)))
            .unzip();
        let done = finished(&files, PollFlags::IN);
        for (raw, done) in raws.into_iter().zip(done) {
            if done {
                self.unwatches(raw);
            }
        }
        let mut apps = Vec::new();
        for commit in &mut self.commits {
            commit
                .signs
                .retain(|(_, sign)| self.signs.contains_key(sign));
            if commit.signs.is_empty()
                && !commit.finished.swap(true, Ordering::Release)
                && !apps.contains(&commit.app)
            {
                apps.push(commit.app.clone());
            }
        }
        apps
    }

    pub fn apps(&self) -> Vec<A> {
        let mut apps = Vec::new();
        for commit in &self.commits {
            if !apps.contains(&commit.app) {
                apps.push(commit.app.clone());
            }
        }
        apps
    }

    pub fn surface_gone(&mut self, surface: &S) {
        let mut given_up = Vec::new();
        for commit in &mut self.commits {
            given_up.extend(
                commit
                    .signs
                    .extract_if(.., |(of, _)| of == surface)
                    .map(|(_, sign)| sign),
            );
        }
        self.wanted_no_more(given_up);
    }

    pub fn tidy(&mut self) {
        let gone: Vec<RawFd> = self
            .commits
            .extract_if(.., |commit| Arc::strong_count(&commit.finished) == 1)
            .flat_map(|commit| commit.signs)
            .map(|(_, sign)| sign)
            .collect();
        self.wanted_no_more(gone);
    }

    fn wanted_no_more(&mut self, signs: Vec<RawFd>) {
        for sign in signs {
            let Some(known) = self.signs.get_mut(&sign) else {
                continue;
            };
            known.wanted = known.wanted.saturating_sub(1);
            if known.wanted == 0 {
                self.unwatches(sign);
            }
        }
    }

    fn unwatches(&mut self, sign: RawFd) {
        if let Some(known) = self.signs.remove(&sign)
            && let Some(file) = known.sign.file()
        {
            let _ = epoll::delete(&self.watched, file);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{PipeReader, PipeWriter, Read, Write, pipe};
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    use smithay::backend::allocator::dmabuf::DmabufFlags;
    use smithay::backend::allocator::{Fourcc, Modifier};

    use super::*;

    fn picture(planes: usize) -> (Dmabuf, Vec<(Arc<OwnedFd>, PipeWriter)>) {
        let mut picture = Dmabuf::builder(
            (1, 1),
            Fourcc::Argb8888,
            Modifier::Linear,
            DmabufFlags::empty(),
        );
        let mut ends = Vec::new();
        for _ in 0..planes {
            let (file, end): (PipeReader, PipeWriter) = pipe().unwrap();
            let file = Arc::new(OwnedFd::from(file));
            assert!(picture.add_plane(Arc::clone(&file), 0, 4));
            ends.push((file, end));
        }
        (picture.build().unwrap(), ends)
    }

    fn planes(picture: &Dmabuf) -> Vec<usize> {
        let plane = |sign: &Sign| match sign {
            Sign::Plane(_, plane) => Some(*plane),
            Sign::Point { .. } => None,
        };
        unfinished(picture).iter().filter_map(plane).collect()
    }

    fn waiting() -> (Unfinished<u8, &'static str>, UnixStream, UnixStream) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        (Unfinished::beside(ours.as_fd()).unwrap(), ours, theirs)
    }

    fn wakes(unfinished: &Unfinished<u8, &'static str>) -> bool {
        finished(&[unfinished.watched()], PollFlags::IN) == [true]
    }

    fn asked(picture: &Dmabuf) -> Asked<&'static str> {
        by("window", picture)
    }

    fn by(surface: &'static str, picture: &Dmabuf) -> Asked<&'static str> {
        Asked {
            surface,
            signs: unfinished(picture),
        }
    }

    #[test]
    fn the_one_file_wakes_for_a_client_and_for_a_finished_picture() {
        let (mut all, mut ours, mut theirs) = waiting();
        assert!(!wakes(&all));
        theirs.write_all(&[1]).unwrap();
        assert!(wakes(&all));
        ours.read_exact(&mut [0]).unwrap();
        assert!(!wakes(&all));
        let (one, mut ends) = picture(1);
        let until = all.awaits(1, vec![asked(&one)]);
        assert!(!wakes(&all));
        ends[0].1.write_all(&[1]).unwrap();
        assert!(wakes(&all));
        assert_eq!(until.state(), BlockerState::Pending);
        assert_eq!(all.finished(), [1]);
        assert_eq!(until.state(), BlockerState::Released);
        assert!(!wakes(&all));
        assert!(all.finished().is_empty());
        drop(until);
        all.tidy();
        assert!(all.is_empty());
        assert_eq!(all.signs(), 0);
    }

    #[test]
    fn a_commit_waits_for_every_plane_of_every_picture_it_brings() {
        let (mut all, _ours, _theirs) = waiting();
        let (one, mut of_one) = picture(2);
        let (two, mut of_two) = picture(1);
        assert_eq!(planes(&one), [0, 1]);
        let until = all.awaits(1, vec![asked(&one), asked(&two)]);
        for end in [&mut of_one[1].1, &mut of_two[0].1] {
            end.write_all(&[1]).unwrap();
            assert!(all.finished().is_empty());
            assert!(!wakes(&all));
            assert_eq!(until.state(), BlockerState::Pending);
        }
        assert_eq!(planes(&one), [0]);
        of_one[0].1.write_all(&[1]).unwrap();
        assert_eq!(all.finished(), [1]);
        assert_eq!(until.state(), BlockerState::Released);
    }

    #[test]
    fn a_picture_can_be_drawn_onto_only_once_nobody_reads_or_writes_any_part_of_it() {
        let mut picture = Dmabuf::builder(
            (1, 1),
            Fourcc::Argb8888,
            Modifier::Linear,
            DmabufFlags::empty(),
        );
        let mut ends = Vec::new();
        for _ in 0..2 {
            let (ours, theirs) = UnixStream::pair().unwrap();
            ours.set_nonblocking(true).unwrap();
            assert!(picture.add_plane(Arc::new(OwnedFd::from(ours.try_clone().unwrap())), 0, 4));
            ends.push((ours, theirs));
        }
        let one = picture.build().unwrap();
        assert!(writable(&one));
        let mut held = 0;
        while let Ok(written) = ends[1].0.write(&[0; 4096]) {
            held += written;
        }
        assert!(!writable(&one));
        ends[1].1.read_exact(&mut vec![0; held]).unwrap();
        assert!(writable(&one));
    }

    #[test]
    fn a_picture_two_commits_wait_for_is_watched_until_the_last_is_gone() {
        let (mut all, _ours, _theirs) = waiting();
        let (one, mut ends) = picture(1);
        let first = all.awaits(1, vec![asked(&one)]);
        let second = all.awaits(2, vec![asked(&one)]);
        drop(first);
        all.tidy();
        assert_eq!((all.apps(), all.signs()), (vec![2], 1));
        assert!(all.has(&2) && !all.has(&1));
        ends[0].1.write_all(&[1]).unwrap();
        assert!(wakes(&all));
        assert_eq!(all.finished(), [2]);
        drop(second);
        all.tidy();
        assert!(all.is_empty());
    }

    #[test]
    fn a_commit_waits_no_more_for_the_picture_of_a_surface_that_is_gone() {
        let (mut all, _ours, _theirs) = waiting();
        let (one, mut of_one) = picture(1);
        let (two, _of_two) = picture(1);
        let first = all.awaits(1, vec![by("window", &one), by("part", &one)]);
        let second = all.awaits(1, vec![by("part", &two)]);
        let third = all.awaits(2, vec![by("other", &two)]);
        all.surface_gone(&"part");
        assert_eq!(all.finished(), [1]);
        assert_eq!(first.state(), BlockerState::Pending);
        assert_eq!(second.state(), BlockerState::Released);
        assert_eq!(third.state(), BlockerState::Pending);
        assert_eq!(all.signs(), 2);
        of_one[0].1.write_all(&[1]).unwrap();
        assert_eq!(all.finished(), [1]);
        assert_eq!(first.state(), BlockerState::Released);
        all.surface_gone(&"other");
        assert_eq!(all.finished(), [2]);
        assert_eq!(third.state(), BlockerState::Released);
        assert_eq!(all.signs(), 0);
    }

    #[test]
    fn a_picture_nobody_waits_for_any_more_wakes_nobody() {
        let (mut all, _ours, _theirs) = waiting();
        let (one, mut ends) = picture(1);
        drop(all.awaits(1, vec![asked(&one)]));
        all.tidy();
        assert_eq!(all.signs(), 0);
        ends[0].1.write_all(&[1]).unwrap();
        assert!(!wakes(&all));
        assert_eq!(Arc::strong_count(&ends[0].0), 2);
        drop(one);
        assert_eq!(Arc::strong_count(&ends[0].0), 1);
    }

    #[test]
    fn a_picture_drawn_anew_holds_only_the_commit_that_came_after() {
        let (mut all, _ours, _theirs) = waiting();
        let (one, mut of_one) = picture(1);
        let (two, _of_two) = picture(1);
        let early = all.awaits(1, vec![asked(&one), asked(&two)]);
        of_one[0].1.write_all(&[1]).unwrap();
        assert!(all.finished().is_empty());
        rustix::io::read(&of_one[0].0, &mut [0u8; 1]).unwrap();
        let late = all.awaits(1, vec![asked(&one)]);
        drop(early);
        all.tidy();
        assert_eq!(all.signs(), 1);
        of_one[0].1.write_all(&[1]).unwrap();
        assert!(wakes(&all));
        assert_eq!(all.finished(), [1]);
        assert_eq!(late.state(), BlockerState::Released);
    }

    #[test]
    fn a_picture_whose_other_end_is_gone_is_finished() {
        let (one, ends) = picture(1);
        assert_eq!(planes(&one), [0]);
        drop(ends);
        assert!(unfinished(&one).is_empty());
    }
}
