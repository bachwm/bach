use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use smithay::reexports::wayland_server::DisplayHandle;
use smithay::wayland::compositor::Cacheable;

use super::points::Release;

#[derive(Clone, Debug, Default)]
pub struct Count(Arc<AtomicUsize>);

impl Count {
    pub fn now(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Default)]
pub struct Waits {
    counts: Option<(Count, Count)>,
    waiting: bool,
    pub ticket: u64,
    pub closes: bool,
}

impl Waits {
    pub fn counted_by(app: Count, all: Count) -> Waits {
        Waits {
            counts: Some((app, all)),
            waiting: false,
            ticket: 0,
            closes: false,
        }
    }

    fn one_more(&self) -> Waits {
        if let Some((app, all)) = &self.counts {
            app.0.fetch_add(1, Ordering::Relaxed);
            all.0.fetch_add(1, Ordering::Relaxed);
        }
        Waits {
            counts: self.counts.clone(),
            waiting: self.counts.is_some(),
            ticket: self.ticket,
            closes: self.closes,
        }
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        if self.waiting
            && let Some((app, all)) = &self.counts
        {
            app.0.fetch_sub(1, Ordering::Relaxed);
            all.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

impl Cacheable for Waits {
    fn commit(&mut self, _display: &DisplayHandle) -> Waits {
        self.one_more()
    }

    fn merge_into(self, into: &mut Waits, _display: &DisplayHandle) {
        into.ticket = self.ticket;
        into.closes = self.closes;
    }
}

#[derive(Debug)]
pub struct Sent<B, F, L> {
    pub ticket: u64,
    pub picture: Option<B>,
    pub release: Option<Release>,
    pub frames: Vec<F>,
    pub look: L,
}

#[derive(Debug)]
pub struct Queue<S, B, F, L> {
    of: HashMap<S, VecDeque<Sent<B, F, L>>>,
    pictures: HashMap<B, usize>,
    outdated: HashMap<S, u64>,
}

impl<S: Clone + Eq + Hash, B: Clone + Eq + Hash, F, L> Queue<S, B, F, L> {
    pub fn new() -> Queue<S, B, F, L> {
        Queue {
            of: HashMap::new(),
            pictures: HashMap::new(),
            outdated: HashMap::new(),
        }
    }

    pub fn sent(&mut self, surface: S, commit: Sent<B, F, L>) {
        if let Some(picture) = &commit.picture {
            *self.pictures.entry(picture.clone()).or_insert(0) += 1;
        }
        self.of.entry(surface).or_default().push_back(commit);
    }

    pub fn applied(&mut self, surface: &S, ticket: u64) -> Option<(B, Option<Release>)> {
        let commits = self.of.get_mut(surface)?;
        let mut newest = None;
        while let Some(commit) = commits.pop_front_if(|commit| commit.ticket <= ticket) {
            forgets(&mut self.pictures, commit.picture.as_ref());
            newest = commit
                .picture
                .map(|picture| (picture, commit.release))
                .or(newest);
        }
        if commits.is_empty() {
            self.of.remove(surface);
            self.outdated.remove(surface);
        }
        newest
    }

    pub fn outdates(&mut self, surface: &S) {
        if let Some(last) = self.of.get(surface).and_then(VecDeque::back) {
            self.outdated.insert(surface.clone(), last.ticket);
        }
    }

    pub fn outdated(&self, surface: &S, ticket: u64) -> bool {
        self.outdated
            .get(surface)
            .is_some_and(|last| ticket <= *last)
    }

    pub fn dropped(&mut self, surface: &S) -> impl Iterator<Item = Sent<B, F, L>> {
        self.outdated.remove(surface);
        let commits = self.of.remove(surface).unwrap_or_default();
        for commit in &commits {
            forgets(&mut self.pictures, commit.picture.as_ref());
        }
        commits.into_iter()
    }

    pub fn newest(&self, surface: &S) -> Option<&L> {
        self.of.get(surface)?.back().map(|commit| &commit.look)
    }

    pub fn frames(&self, surface: &S) -> usize {
        let commits = self.of.get(surface).into_iter().flatten();
        commits.map(|commit| commit.frames.len()).sum()
    }

    pub fn brings(&self, surface: &S) -> bool {
        let mut commits = self.of.get(surface).into_iter().flatten();
        commits.any(|commit| commit.picture.is_some() && !self.outdated(surface, commit.ticket))
    }

    pub fn holds(&self, picture: &B) -> bool {
        self.pictures.contains_key(picture)
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.of.is_empty() && self.pictures.is_empty() && self.outdated.is_empty()
    }
}

fn forgets<B: Eq + Hash>(pictures: &mut HashMap<B, usize>, picture: Option<&B>) {
    let Some(picture) = picture else {
        return;
    };
    if let Some(times) = pictures.get_mut(picture) {
        *times -= 1;
        if *times == 0 {
            pictures.remove(picture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_commit_that_waits_is_counted_for_its_app_and_for_all_until_it_is_dropped() {
        let (one, other, all) = (Count::default(), Count::default(), Count::default());
        let of_one = Waits::counted_by(one.clone(), all.clone());
        let of_other = Waits::counted_by(other.clone(), all.clone());
        assert_eq!((one.now(), other.now(), all.now()), (0, 0, 0));
        let mut waiting: Vec<Waits> = (0..5).map(|_| of_one.one_more()).collect();
        waiting.push(of_other.one_more());
        assert_eq!((one.now(), other.now(), all.now()), (5, 1, 6));
        waiting.remove(0);
        assert_eq!((one.now(), other.now(), all.now()), (4, 1, 6 - 1));
        drop(of_one);
        drop(of_other);
        assert_eq!((one.now(), other.now(), all.now()), (4, 1, 5));
        waiting.clear();
        assert_eq!((one.now(), other.now(), all.now()), (0, 0, 0));
    }

    fn sent(ticket: u64, picture: Option<char>, frames: &[u8], look: u8) -> Sent<char, u8, u8> {
        Sent {
            ticket,
            picture,
            release: None,
            frames: frames.to_vec(),
            look,
        }
    }

    fn picture(applied: Option<(char, Option<Release>)>) -> Option<char> {
        applied.map(|(picture, _)| picture)
    }

    #[test]
    fn commits_leave_the_queue_in_order_as_far_as_the_applied_one() {
        let mut queue = Queue::new();
        queue.sent("window", sent(1, Some('a'), &[1], 1));
        queue.sent("window", sent(2, None, &[2], 2));
        queue.sent("menu", sent(3, Some('a'), &[], 3));
        queue.sent("window", sent(4, Some('b'), &[3], 4));
        assert_eq!(queue.newest(&"window"), Some(&4));
        assert_eq!((queue.frames(&"window"), queue.frames(&"menu")), (3, 0));
        assert_eq!(picture(queue.applied(&"window", 0)), None);
        assert_eq!(picture(queue.applied(&"window", 2)), Some('a'));
        assert!(queue.holds(&'a') && queue.holds(&'b'));
        assert_eq!(picture(queue.applied(&"menu", 3)), Some('a'));
        assert!(!queue.holds(&'a'));
        assert_eq!(queue.newest(&"menu"), None);
        assert_eq!(picture(queue.applied(&"window", 9)), Some('b'));
        assert_eq!(picture(queue.applied(&"window", 9)), None);
        assert!(queue.is_empty());
    }

    #[test]
    fn only_the_commits_sent_before_a_surface_lost_its_role_are_outdated() {
        let mut queue = Queue::new();
        queue.outdates(&"menu");
        queue.sent("menu", sent(1, Some('a'), &[], 1));
        queue.sent("menu", sent(2, None, &[], 1));
        queue.sent("window", sent(3, None, &[], 1));
        assert!(!queue.outdated(&"menu", 1));
        assert!(queue.brings(&"menu") && !queue.brings(&"window"));
        queue.outdates(&"menu");
        assert!(!queue.brings(&"menu"));
        queue.sent("menu", sent(4, Some('b'), &[], 1));
        assert!(queue.brings(&"menu"));
        assert!(queue.outdated(&"menu", 1) && queue.outdated(&"menu", 2));
        assert!(!queue.outdated(&"menu", 4) && !queue.outdated(&"window", 3));
        assert_eq!(picture(queue.applied(&"menu", 1)), Some('a'));
        assert_eq!(picture(queue.applied(&"menu", 2)), None);
        assert_eq!(picture(queue.applied(&"menu", 4)), Some('b'));
        assert_eq!(queue.dropped(&"window").count(), 1);
        assert!(queue.is_empty());
    }

    #[test]
    fn a_surface_that_goes_gives_back_every_commit_that_waited() {
        let mut queue = Queue::new();
        queue.sent("window", sent(1, Some('a'), &[1, 2], 1));
        queue.sent("window", sent(2, Some('a'), &[], 1));
        queue.sent("window", sent(3, None, &[3], 1));
        let frames: Vec<u8> = queue
            .dropped(&"window")
            .flat_map(|commit| commit.frames)
            .collect();
        assert_eq!(frames, [1, 2, 3]);
        assert!(queue.is_empty());
        assert_eq!(queue.dropped(&"window").count(), 0);
    }

    #[test]
    fn a_surface_nobody_counts_for_changes_no_count() {
        let unknown = Waits::default();
        let waiting = unknown.one_more();
        assert!(!waiting.waiting);
        drop(waiting);
        drop(unknown);
    }
}
