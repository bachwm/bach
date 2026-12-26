use std::any::Any;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub use bach_status::{Doing, Slow};
use calloop::{EventSource, Poll, PostAction, Readiness, Token, TokenFactory};

use crate::blackbox::Journal;
use crate::smooth::SLOW;

pub const LOOK_EVERY: Duration = Duration::from_millis(250);
pub const STALL_AFTER: Duration = Duration::from_secs(1);
pub const SAID_AT_LEAST_EVERY: Duration = Duration::from_secs(64);
pub const HANGS_AFTER: Duration = Duration::from_secs(30);
const STANDS_STILL_FROM: Duration = Duration::from_millis(100);
const STANDSTILLS_KEPT: usize = 16;
const LOOK_FOR_A_HANG_EVERY: Duration = Duration::from_secs(1);
pub const UNWATCHED: &str = "nobody watches whether Bach's main loop still turns";

const ALL: [Doing; 19] = [
    Doing::Waiting,
    Doing::Resetting,
    Doing::Lighting,
    Doing::SwitchingOff,
    Doing::Drawing,
    Doing::Loading,
    Doing::Seat,
    Doing::Card,
    Doing::Looking,
    Doing::Clients,
    Doing::Testing,
    Doing::Buffers,
    Doing::Switching,
    Doing::Retraining,
    Doing::StartingGpu,
    Doing::Keyboards,
    Doing::Plugs,
    Doing::LettingGo,
    Doing::Turning,
];

fn number(doing: Doing) -> u8 {
    ALL.iter()
        .position(|one| *one == doing)
        .and_then(|at| u8::try_from(at).ok())
        .unwrap_or(0)
}

fn numbered(number: u8) -> Doing {
    ALL.get(usize::from(number))
        .copied()
        .unwrap_or(Doing::Waiting)
}

#[derive(Default)]
struct Tally {
    times: AtomicU64,
    longest_us: AtomicU64,
}

impl Tally {
    fn add(&self, took_us: u64) {
        self.times.fetch_add(1, Ordering::Relaxed);
        self.longest_us.fetch_max(took_us, Ordering::Relaxed);
    }

    fn told(&self) -> Slow {
        Slow {
            times: self.times.load(Ordering::Relaxed),
            longest: Duration::from_micros(self.longest_us.load(Ordering::Relaxed)),
        }
    }

    fn taken(&self) -> Slow {
        Slow {
            times: self.times.swap(0, Ordering::Relaxed),
            longest: Duration::from_micros(self.longest_us.swap(0, Ordering::Relaxed)),
        }
    }
}

#[derive(Default)]
struct Stood {
    since: Option<Instant>,
    told_until: Option<Instant>,
    left: VecDeque<(Instant, Instant)>,
}

impl Stood {
    fn counts(&mut self, now: Instant) {
        let Some(since) = self.since else {
            return;
        };
        if now.saturating_duration_since(since) >= STANDS_STILL_FROM {
            if self.left.len() >= STANDSTILLS_KEPT {
                self.left.pop_front();
            }
            self.left.push_back((self.told_until.unwrap_or(since), now));
            self.told_until = Some(now);
        }
    }
}

#[derive(Default)]
struct Shared {
    beats: AtomicU64,
    doing: AtomicU8,
    stalls: AtomicU64,
    longest_ms: AtomicU64,
    stop: AtomicBool,
    inside_us: AtomicU64,
    stood: Mutex<Stood>,
    ever: [Tally; ALL.len()],
    lately: [Tally; ALL.len()],
}

#[derive(Clone, Default)]
pub struct Pulse(Arc<Shared>);

pub struct Busy<'a> {
    pulse: &'a Pulse,
    doing: Doing,
    before: u8,
    began: Instant,
    beside_us: u64,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let shared = &self.pulse.0;
        shared.doing.store(self.before, Ordering::Relaxed);
        let now = Instant::now();
        let took = now.saturating_duration_since(self.began);
        let took_us = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        if self.before == number(Doing::Waiting) {
            let mut stood = self.pulse.stood();
            stood.counts(now);
            stood.since = None;
        }
        let after = self.beside_us.saturating_add(took_us);
        let inside_us = shared.inside_us.swap(after, Ordering::Relaxed);
        self.pulse
            .worked(self.doing, took_us.saturating_sub(inside_us));
    }
}

pub struct Named<S> {
    source: S,
    pulse: Pulse,
    doing: Doing,
}

impl<S> Named<S> {
    pub fn new(source: S, pulse: &Pulse, doing: Doing) -> Named<S> {
        Named {
            source,
            pulse: pulse.clone(),
            doing,
        }
    }
}

impl<S: EventSource> EventSource for Named<S> {
    type Event = S::Event;
    type Metadata = S::Metadata;
    type Ret = S::Ret;
    type Error = S::Error;

    const NEEDS_EXTRA_LIFECYCLE_EVENTS: bool = S::NEEDS_EXTRA_LIFECYCLE_EVENTS;

    fn process_events<F>(
        &mut self,
        readiness: Readiness,
        token: Token,
        callback: F,
    ) -> Result<PostAction, Self::Error>
    where
        F: FnMut(Self::Event, &mut Self::Metadata) -> Self::Ret,
    {
        let _busy = self.pulse.busy(self.doing);
        self.source.process_events(readiness, token, callback)
    }

    fn register(&mut self, poll: &mut Poll, factory: &mut TokenFactory) -> calloop::Result<()> {
        self.source.register(poll, factory)
    }

    fn reregister(&mut self, poll: &mut Poll, factory: &mut TokenFactory) -> calloop::Result<()> {
        self.source.reregister(poll, factory)
    }

    fn unregister(&mut self, poll: &mut Poll) -> calloop::Result<()> {
        self.source.unregister(poll)
    }

    fn before_sleep(&mut self) -> calloop::Result<Option<(Readiness, Token)>> {
        self.source.before_sleep()
    }

    fn before_handle_events(&mut self, events: calloop::EventIterator<'_>) {
        let _busy = self.pulse.busy(self.doing);
        self.source.before_handle_events(events);
    }
}

impl Pulse {
    pub fn beat(&self) {
        self.0.beats.fetch_add(1, Ordering::Relaxed);
    }

    pub fn busy(&self, doing: Doing) -> Busy<'_> {
        let before = self.0.doing.swap(number(doing), Ordering::Relaxed);
        let began = Instant::now();
        if before == number(Doing::Waiting) {
            let mut stood = self.stood();
            stood.since = Some(began);
            stood.told_until = None;
        }
        Busy {
            pulse: self,
            doing,
            before,
            began,
            beside_us: self.0.inside_us.swap(0, Ordering::Relaxed),
        }
    }

    pub fn spent(&self, doing: Doing, took: Duration) {
        let took_us = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        self.0.inside_us.fetch_add(took_us, Ordering::Relaxed);
        self.worked(doing, took_us);
    }

    fn worked(&self, doing: Doing, took_us: u64) {
        if u128::from(took_us) < SLOW.as_micros() {
            return;
        }
        let at = usize::from(number(doing));
        for tallies in [&self.0.ever, &self.0.lately] {
            if let Some(tally) = tallies.get(at) {
                tally.add(took_us);
            }
        }
    }

    pub fn slow(&self) -> Vec<(Doing, Slow)> {
        slowest(ALL.into_iter().zip(self.0.ever.iter().map(Tally::told)))
    }

    pub fn takes_slow_lately(&self) -> Vec<(Doing, Slow)> {
        slowest(ALL.into_iter().zip(self.0.lately.iter().map(Tally::taken)))
    }

    pub fn stalls(&self) -> (u64, Duration) {
        let stalls = self.0.stalls.load(Ordering::Acquire);
        let longest = Duration::from_millis(self.0.longest_ms.load(Ordering::Relaxed));
        (stalls, longest)
    }

    fn stood(&self) -> MutexGuard<'_, Stood> {
        self.0.stood.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn takes_stood(&self, now: Instant) -> VecDeque<(Instant, Instant)> {
        let mut stood = self.stood();
        stood.counts(now);
        std::mem::take(&mut stood.left)
    }

    fn beats(&self) -> u64 {
        self.0.beats.load(Ordering::Relaxed)
    }

    pub fn doing(&self) -> Doing {
        numbered(self.0.doing.load(Ordering::Relaxed))
    }

    fn stalled(&self) {
        self.0.stalls.fetch_add(1, Ordering::Release);
    }

    fn lasted(&self, still: Duration) {
        let ms = u64::try_from(still.as_millis()).unwrap_or(u64::MAX);
        self.0.longest_ms.fetch_max(ms, Ordering::Relaxed);
    }
}

fn slowest(tallies: impl Iterator<Item = (Doing, Slow)>) -> Vec<(Doing, Slow)> {
    let mut slow: Vec<(Doing, Slow)> = tallies.filter(|(_, slow)| slow.times > 0).collect();
    slow.sort_by_key(|(_, slow)| std::cmp::Reverse(slow.longest));
    slow
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    Stalled { still: Duration, first: bool },
    Again { after: Duration },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub look_every: Duration,
    pub stall_after: Duration,
    pub said_at_least_every: Duration,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace {
            look_every: LOOK_EVERY,
            stall_after: STALL_AFTER,
            said_at_least_every: SAID_AT_LEAST_EVERY,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Watch {
    pace: Pace,
    beats: u64,
    looked: Duration,
    still: Duration,
    said: Option<Duration>,
}

impl Watch {
    pub fn new(pace: Pace, beats: u64, now: Duration) -> Watch {
        Watch {
            pace,
            beats,
            looked: now,
            still: Duration::ZERO,
            said: None,
        }
    }

    pub fn look(&mut self, beats: u64, now: Duration) -> Option<Finding> {
        let passed = now.saturating_sub(self.looked);
        self.looked = now;
        if beats != self.beats {
            return self.turned(beats);
        }
        if passed > self.pace.look_every.saturating_mul(2) {
            return None;
        }
        self.still = self.still.saturating_add(passed);
        let due = match self.said {
            None => self.pace.stall_after,
            Some(said) => said
                .saturating_mul(2)
                .min(said.saturating_add(self.pace.said_at_least_every)),
        };
        if self.still < due {
            return None;
        }
        let first = self.said.is_none();
        self.said = Some(self.still);
        Some(Finding::Stalled {
            still: self.still,
            first,
        })
    }
}

impl Watch {
    pub fn at_the_end(&mut self, beats: u64) -> Option<Finding> {
        if beats == self.beats {
            return None;
        }
        self.turned(beats)
    }

    fn turned(&mut self, beats: u64) -> Option<Finding> {
        self.beats = beats;
        let after = self.still;
        self.still = Duration::ZERO;
        self.said.take().map(|_| Finding::Again { after })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hang {
    beats: u64,
    still: Duration,
    looked: Duration,
}

impl Hang {
    pub fn new(beats: u64, now: Duration) -> Hang {
        Hang {
            beats,
            still: Duration::ZERO,
            looked: now,
        }
    }

    pub fn look(&mut self, beats: u64, now: Duration, look_every: Duration) -> Duration {
        let passed = now.saturating_sub(self.looked);
        self.looked = now;
        if beats == self.beats {
            let counts = passed.min(look_every.saturating_mul(2));
            self.still = self.still.saturating_add(counts);
        } else {
            self.beats = beats;
            self.still = Duration::ZERO;
        }
        self.still
    }
}

pub fn told(finding: Finding, doing: Doing) -> String {
    match finding {
        Finding::Stalled { still, .. } => format!(
            "the main loop has not turned for {} {}",
            seconds(still),
            doing.told()
        ),
        Finding::Again { after } => format!(
            "the main loop turns again; it stood still for about {}",
            seconds(after)
        ),
    }
}

fn seconds(span: Duration) -> String {
    let tenths = span.as_millis() / 100;
    format!("{}.{} s", tenths / 10, tenths % 10)
}

pub struct Watchdog {
    pulse: Pulse,
    thread: Option<JoinHandle<()>>,
}

pub fn start(
    pulse: Pulse,
    pace: Pace,
    journal: Option<Journal>,
    say: impl Fn(&str) + Send + 'static,
) -> Result<Watchdog, String> {
    let watched = pulse.clone();
    let thread = thread::Builder::new()
        .name("bach-watchdog".to_string())
        .spawn(move || watch(&watched, pace, journal.as_ref(), &say))
        .map_err(|e| format!("cannot start the thread that watches the main loop: {e}"))?;
    Ok(Watchdog {
        pulse,
        thread: Some(thread),
    })
}

type Taken = Result<Box<dyn Any>, String>;
type Takes = Box<dyn FnOnce() -> Taken + Send>;

pub struct EndsAHang {
    takes: SyncSender<(Takes, SyncSender<Result<(), String>>)>,
}

impl EndsAHang {
    pub fn keeps<K: 'static>(
        self,
        takes: impl FnOnce() -> Result<K, String> + Send + 'static,
    ) -> Result<(), String> {
        let (tell, told) = mpsc::sync_channel(1);
        let takes = move || takes().map(|kept| Box::new(kept) as Box<dyn Any>);
        self.takes
            .send((Box::new(takes), tell))
            .map_err(|gone| gone.to_string())
            .and_then(|()| told.recv().map_err(|gone| gone.to_string()))
            .flatten()
            .map_err(|why| format!("the thread that ends a login that hangs cannot go on: {why}"))
    }
}

pub fn ends_a_hang(
    pulse: Pulse,
    end: impl FnOnce(Doing) + Send + 'static,
) -> Result<EndsAHang, String> {
    ends_after(pulse, HANGS_AFTER, LOOK_FOR_A_HANG_EVERY, end)
}

fn ends_after(
    pulse: Pulse,
    longest: Duration,
    look_every: Duration,
    end: impl FnOnce(Doing) + Send + 'static,
) -> Result<EndsAHang, String> {
    let (takes, taken) = mpsc::sync_channel::<(Takes, SyncSender<Result<(), String>>)>(1);
    let waits = move || {
        let mut kept = None;
        let started = Instant::now();
        let mut hang = Hang::new(pulse.beats(), Duration::ZERO);
        while hang.look(pulse.beats(), started.elapsed(), look_every) < longest {
            match taken.recv_timeout(look_every) {
                Ok((takes, tell)) => {
                    let took = takes();
                    let _ = tell.send(took.as_ref().map(drop).map_err(String::clone));
                    kept = took.ok();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => thread::sleep(look_every),
            }
        }
        end(pulse.doing());
        drop(kept);
    };
    thread::Builder::new()
        .name("bach-hangs".to_string())
        .spawn(waits)
        .map(|_| EndsAHang { takes })
        .map_err(|why| format!("cannot start the thread that ends a login that hangs: {why}"))
}

fn watch(pulse: &Pulse, pace: Pace, journal: Option<&Journal>, say: &dyn Fn(&str)) {
    let started = Instant::now();
    let mut watch = Watch::new(pace, pulse.beats(), Duration::ZERO);
    let mut during = Doing::Waiting;
    loop {
        thread::park_timeout(pace.look_every);
        if pulse.0.stop.load(Ordering::Acquire) {
            if let Some(finding) = watch.at_the_end(pulse.beats()) {
                report(pulse, finding, &mut during, journal, say);
            }
            return;
        }
        let Some(finding) = watch.look(pulse.beats(), started.elapsed()) else {
            continue;
        };
        report(pulse, finding, &mut during, journal, say);
    }
}

fn report(
    pulse: &Pulse,
    finding: Finding,
    during: &mut Doing,
    journal: Option<&Journal>,
    say: &dyn Fn(&str),
) {
    match finding {
        Finding::Stalled { still, first } => {
            *during = pulse.doing();
            pulse.lasted(still);
            if first {
                pulse.stalled();
            }
        }
        Finding::Again { after } => pulse.lasted(after),
    }
    let text = told(finding, *during);
    if let Some(journal) = journal {
        journal.record("stall", &text);
    }
    say(&text);
}

impl Watchdog {
    pub fn stop(&mut self) {
        self.pulse.0.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn a_loop_that_stands_still_for_half_a_minute_hangs_and_one_beat_begins_anew() {
        let second = Duration::from_secs;
        let mut hang = Hang::new(0, second(0));
        for at in 1..30 {
            assert_eq!(hang.look(0, second(at), second(1)), second(at));
        }
        assert_eq!(hang.look(1, second(30), second(1)), second(0));
        for at in 1..30 {
            assert!(hang.look(1, second(30 + at), second(1)) < HANGS_AFTER);
        }
        assert_eq!(hang.look(1, second(60), second(1)), HANGS_AFTER);
    }

    #[test]
    fn a_process_that_was_stopped_for_an_hour_did_not_hang_for_an_hour() {
        let second = Duration::from_secs;
        let mut hang = Hang::new(7, second(0));
        assert_eq!(hang.look(7, second(3_600), second(1)), second(2));
        assert_eq!(hang.look(7, second(3_601), second(1)), second(3));
    }

    #[test]
    fn who_hangs_is_ended_with_the_name_of_the_work_and_keeps_until_then_what_it_began_with() {
        let pulse = Pulse::default();
        let _busy = pulse.busy(Doing::Seat);
        let tick = Duration::from_millis(5);
        let (tell, told) = mpsc::channel();
        let kept = Arc::new(());
        let taken = Arc::clone(&kept);
        let end = move |doing| tell.send((doing, Arc::strong_count(&kept))).unwrap();
        let ends = ends_after(pulse.clone(), tick * 20, tick, end).unwrap();
        ends.keeps(|| Ok(taken)).unwrap();
        assert_eq!(told.recv(), Ok((Doing::Seat, 2)));
    }

    #[test]
    fn who_hangs_before_the_thread_was_given_anything_to_keep_is_ended_as_well() {
        let tick = Duration::from_millis(5);
        let (tell, told) = mpsc::channel();
        let end = move |doing| tell.send(doing).unwrap();
        let ends = ends_after(Pulse::default(), tick * 3, tick, end).unwrap();
        assert_eq!(told.recv(), Ok(Doing::Waiting));
        let took = ends.keeps(|| Ok(()));
        assert!(took.unwrap_err().contains("cannot go on"));
    }

    #[test]
    fn what_the_thread_cannot_take_is_told_and_it_goes_on_looking() {
        let tick = Duration::from_millis(5);
        let (tell, told) = mpsc::channel();
        let end = move |doing| tell.send(doing).unwrap();
        let ends = ends_after(Pulse::default(), tick * 20, tick, end).unwrap();
        let took = ends.keeps(|| Err::<(), _>("no signals".to_string()));
        assert!(took.unwrap_err().ends_with(": no signals"));
        assert_eq!(told.recv(), Ok(Doing::Waiting));
    }

    #[test]
    fn work_shorter_than_the_limit_is_forgotten_and_longer_work_is_kept_by_its_name() {
        let pulse = Pulse::default();
        pulse.worked(Doing::Seat, 7_999);
        assert_eq!(pulse.slow(), []);
        pulse.worked(Doing::Seat, 8_000);
        pulse.worked(Doing::Drawing, 21_500);
        pulse.worked(Doing::Drawing, 9_000);
        let slow = |times, us| Slow {
            times,
            longest: Duration::from_micros(us),
        };
        let all = [
            (Doing::Drawing, slow(2, 21_500)),
            (Doing::Seat, slow(1, 8_000)),
        ];
        assert_eq!(pulse.slow(), all);
        assert_eq!(pulse.takes_slow_lately(), all);
        assert_eq!(pulse.takes_slow_lately(), []);
        pulse.worked(Doing::Seat, 12_000);
        assert_eq!(pulse.takes_slow_lately(), [(Doing::Seat, slow(1, 12_000))]);
        assert_eq!(
            pulse.slow(),
            [
                (Doing::Drawing, slow(2, 21_500)),
                (Doing::Seat, slow(2, 12_000))
            ]
        );
    }

    #[test]
    fn only_long_work_counts_as_standing_still_and_the_work_inside_it_not_again() {
        let pulse = Pulse::default();
        drop(pulse.busy(Doing::Clients));
        assert!(pulse.takes_stood(Instant::now()).is_empty());
        let began = Instant::now();
        {
            let _outer = pulse.busy(Doing::Turning);
            let _inner = pulse.busy(Doing::Lighting);
            thread::sleep(STANDS_STILL_FROM);
        }
        let ended = Instant::now();
        let stood = pulse.takes_stood(ended);
        let [(from, to)] = stood.as_slices().0 else {
            panic!("{stood:?}");
        };
        assert!(began <= *from && *to <= ended);
        assert!(to.duration_since(*from) >= STANDS_STILL_FROM);
        assert!(pulse.takes_stood(Instant::now()).is_empty());
    }

    #[test]
    fn work_that_goes_on_counts_so_far_and_its_end_goes_on_from_there() {
        let pulse = Pulse::default();
        let outer = pulse.busy(Doing::Clients);
        assert!(pulse.takes_stood(Instant::now()).is_empty());
        thread::sleep(STANDS_STILL_FROM);
        let middle = Instant::now();
        let so_far = pulse.takes_stood(middle);
        assert_eq!(so_far.len(), 1);
        assert_eq!(so_far[0].1, middle);
        drop(outer);
        let rest = pulse.takes_stood(Instant::now());
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].0, middle);
        drop(pulse.busy(Doing::Clients));
        assert!(pulse.takes_stood(Instant::now()).is_empty());
    }

    #[test]
    fn standstills_that_nobody_asks_for_do_not_pile_up() {
        let mut stood = Stood::default();
        let began = Instant::now();
        for number in 0..100 {
            let since = began + STANDS_STILL_FROM * number;
            stood.since = Some(since);
            stood.told_until = None;
            stood.counts(since + STANDS_STILL_FROM);
        }
        assert_eq!(stood.left.len(), STANDSTILLS_KEPT);
        assert_eq!(
            stood.left[STANDSTILLS_KEPT - 1].1,
            began + STANDS_STILL_FROM * 100
        );
    }

    #[test]
    fn work_shorter_than_a_standstill_counts_for_nothing() {
        let mut stood = Stood::default();
        let began = Instant::now();
        stood.since = Some(began);
        stood.counts(began + STANDS_STILL_FROM - Duration::from_millis(1));
        assert!(stood.left.is_empty());
        stood.counts(began + STANDS_STILL_FROM);
        assert_eq!(stood.left.len(), 1);
    }

    #[test]
    fn work_inside_other_work_counts_for_itself_alone() {
        let pulse = Pulse::default();
        let long = Duration::from_millis(200);
        {
            let _outer = pulse.busy(Doing::Turning);
            for inner in [Doing::Lighting, Doing::Testing] {
                let _inner = pulse.busy(inner);
                thread::sleep(long);
            }
        }
        let slow = pulse.slow();
        let longest = |doing| {
            let found = slow.iter().find(|(of, _)| *of == doing);
            found.map_or(Duration::ZERO, |(_, slow)| slow.longest)
        };
        assert!(longest(Doing::Lighting) >= long);
        assert!(longest(Doing::Testing) >= long);
        assert!(longest(Doing::Turning) < long);
        let _next = pulse.busy(Doing::Seat);
        assert_eq!(pulse.0.inside_us.load(Ordering::Relaxed), 0);
        pulse.spent(Doing::Loading, long);
        assert_eq!(pulse.0.inside_us.load(Ordering::Relaxed), 200_000);
        let told = pulse.slow();
        let loading = told.iter().find(|(doing, _)| *doing == Doing::Loading);
        assert_eq!(loading.map(|(_, slow)| slow.longest), Some(long));
    }

    const QUICK: Pace = Pace {
        look_every: Duration::from_millis(250),
        stall_after: Duration::from_secs(1),
        said_at_least_every: Duration::from_secs(64),
    };

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn looks(watch: &mut Watch, beats: u64, from: u64, to: u64) -> Vec<(u64, Finding)> {
        let mut found = Vec::new();
        let mut at = from;
        while at <= to {
            if let Some(finding) = watch.look(beats, ms(at)) {
                found.push((at, finding));
            }
            at += 250;
        }
        found
    }

    #[test]
    fn a_loop_that_keeps_turning_is_never_called_stalled() {
        let mut watch = Watch::new(QUICK, 0, ms(0));
        for step in 1..=400u64 {
            assert_eq!(watch.look(step, ms(step * 250)), None);
        }
    }

    #[test]
    fn a_loop_that_stands_still_for_a_second_is_called_stalled_once_and_then_at_each_doubling() {
        let mut watch = Watch::new(QUICK, 7, ms(0));
        let found = looks(&mut watch, 7, 250, 9_000);
        let told: Vec<(u64, bool)> = found
            .iter()
            .map(|(at, finding)| match finding {
                Finding::Stalled { still, first } => {
                    assert_eq!(*still, ms(*at));
                    (*at, *first)
                }
                Finding::Again { .. } => panic!("the loop never turned"),
            })
            .collect();
        assert_eq!(
            told,
            vec![
                (1_000, true),
                (2_000, false),
                (4_000, false),
                (8_000, false)
            ]
        );
    }

    #[test]
    fn a_long_stall_is_said_again_at_least_every_so_often() {
        let mut watch = Watch::new(QUICK, 0, ms(0));
        let found = looks(&mut watch, 0, 250, 400_000);
        let at: Vec<u64> = found.iter().map(|(at, _)| *at / 1_000).collect();
        assert_eq!(at, vec![1, 2, 4, 8, 16, 32, 64, 128, 192, 256, 320, 384]);
    }

    #[test]
    fn a_loop_that_turns_again_is_said_so_once_with_how_long_it_stood_still() {
        let mut watch = Watch::new(QUICK, 0, ms(0));
        let found = looks(&mut watch, 0, 250, 3_000);
        assert_eq!(found.len(), 2);
        assert_eq!(
            watch.look(1, ms(3_250)),
            Some(Finding::Again { after: ms(3_000) })
        );
        assert_eq!(watch.look(2, ms(3_500)), None);
        assert_eq!(watch.look(2, ms(3_750)), None);
        let again = looks(&mut watch, 2, 4_000, 4_500);
        assert_eq!(
            again,
            vec![(
                4_500,
                Finding::Stalled {
                    still: ms(1_000),
                    first: true
                }
            )]
        );
    }

    #[test]
    fn a_named_source_is_marked_while_it_is_dispatched_and_only_then() {
        let pulse = Pulse::default();
        let mut event_loop: calloop::EventLoop<Vec<Doing>> = calloop::EventLoop::try_new().unwrap();
        let (ping, source) = calloop::ping::make_ping().unwrap();
        let watched = pulse.clone();
        event_loop
            .handle()
            .insert_source(
                Named::new(source, &pulse, Doing::Plugs),
                move |(), (), seen: &mut Vec<Doing>| {
                    seen.push(watched.doing());
                },
            )
            .unwrap();
        let mut seen = Vec::new();
        ping.ping();
        event_loop
            .dispatch(Some(Duration::from_secs(1)), &mut seen)
            .unwrap();
        assert_eq!(seen, vec![Doing::Plugs]);
        assert_eq!(pulse.doing(), Doing::Waiting);
    }

    #[test]
    fn every_kind_of_work_is_told_apart() {
        let mut told: Vec<&str> = ALL.iter().map(|doing| doing.told()).collect();
        told.sort_unstable();
        told.dedup();
        assert_eq!(told.len(), ALL.len());
        assert!(ALL.iter().all(|doing| numbered(number(*doing)) == *doing));
    }

    #[test]
    fn a_short_pause_that_ends_before_a_second_is_never_mentioned() {
        let mut watch = Watch::new(QUICK, 0, ms(0));
        assert_eq!(looks(&mut watch, 0, 250, 750), Vec::new());
        assert_eq!(watch.look(1, ms(1_000)), None);
        assert_eq!(looks(&mut watch, 1, 1_250, 1_750), Vec::new());
    }

    #[test]
    fn time_in_which_the_watcher_itself_was_held_up_does_not_count_against_the_loop() {
        let mut watch = Watch::new(QUICK, 0, ms(0));
        assert_eq!(watch.look(0, ms(250)), None);
        assert_eq!(watch.look(0, ms(30_250)), None);
        assert_eq!(watch.look(0, ms(30_500)), None);
        assert_eq!(watch.look(0, ms(30_750)), None);
        assert_eq!(
            watch.look(0, ms(31_000)),
            Some(Finding::Stalled {
                still: ms(1_000),
                first: true
            })
        );

        let mut watch = Watch::new(QUICK, 0, ms(0));
        for round in 1..=20u64 {
            assert_eq!(watch.look(0, ms(round * 600)), None, "{round}");
        }
    }

    #[test]
    fn a_look_that_comes_a_little_late_still_counts() {
        let mut watch = Watch::new(QUICK, 0, ms(0));
        assert_eq!(watch.look(0, ms(500)), None);
        assert_eq!(
            watch.look(0, ms(1_000)),
            Some(Finding::Stalled {
                still: ms(1_000),
                first: true
            })
        );
    }

    #[test]
    fn what_is_said_names_the_time_and_the_work() {
        assert_eq!(
            told(
                Finding::Stalled {
                    still: ms(2_250),
                    first: false
                },
                Doing::SwitchingOff
            ),
            "the main loop has not turned for 2.2 s while switching a screen off"
        );
        assert_eq!(
            told(Finding::Again { after: ms(10_000) }, Doing::Seat),
            "the main loop turns again; it stood still for about 10.0 s"
        );
        for doing in ALL {
            assert_eq!(numbered(number(doing)), doing);
        }
        assert_eq!(numbered(200), Doing::Waiting);
    }

    #[test]
    fn the_work_in_hand_is_named_while_it_lasts_and_the_one_before_comes_back() {
        let pulse = Pulse::default();
        assert_eq!(pulse.doing(), Doing::Waiting);
        {
            let _outer = pulse.busy(Doing::Lighting);
            assert_eq!(pulse.doing(), Doing::Lighting);
            {
                let _inner = pulse.busy(Doing::Seat);
                assert_eq!(pulse.doing(), Doing::Seat);
            }
            assert_eq!(pulse.doing(), Doing::Lighting);
        }
        assert_eq!(pulse.doing(), Doing::Waiting);
    }

    const FAST: Pace = Pace {
        look_every: Duration::from_millis(50),
        stall_after: Duration::from_millis(200),
        said_at_least_every: Duration::from_secs(64),
    };

    const PATIENT: Pace = Pace {
        look_every: Duration::from_millis(20),
        stall_after: Duration::from_secs(30),
        said_at_least_every: Duration::from_secs(64),
    };

    fn said_within(said: &Mutex<Vec<String>>, wanted: &str, within: Duration) -> bool {
        let until = Instant::now() + within;
        loop {
            if said
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.contains(wanted))
            {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_watching_thread_says_a_stall_writes_it_down_and_says_when_it_is_over() {
        let memory = crate::blackbox::Memory::default();
        let journal =
            crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now())
                .unwrap();
        let pulse = Pulse::default();
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        let mut dog = start(pulse.clone(), FAST, Some(journal), move |text| {
            heard.lock().unwrap().push(text.to_string());
        })
        .unwrap();
        assert_eq!(pulse.stalls(), (0, Duration::ZERO));

        let busy = pulse.busy(Doing::SwitchingOff);
        assert!(said_within(
            &said,
            "has not turned for 0.2 s while switching a screen off",
            Duration::from_secs(20)
        ));
        assert_eq!(pulse.stalls().0, 1);
        drop(busy);
        pulse.beat();
        assert!(said_within(
            &said,
            "the main loop turns again",
            Duration::from_secs(20)
        ));
        let (stalls, longest) = pulse.stalls();
        assert_eq!(stalls, 1);
        assert!(longest >= FAST.stall_after, "{longest:?}");
        dog.stop();

        let reading = memory.counted("stall", 2);
        let kept: Vec<&str> = reading
            .records
            .iter()
            .filter(|record| record.kind == "stall")
            .map(|record| record.text.as_str())
            .collect();
        assert!(kept.len() >= 2, "{kept:?}");
        assert!(kept[0].contains("while switching a screen off"), "{kept:?}");
        assert!(
            kept.last()
                .unwrap()
                .starts_with("the main loop turns again"),
            "{kept:?}"
        );
    }

    #[test]
    fn a_stall_that_ends_just_before_the_watch_does_is_still_said_to_be_over() {
        let mut watch = Watch::new(QUICK, 7, ms(0));
        assert_eq!(watch.at_the_end(7), None);
        assert_eq!(watch.at_the_end(8), None);
        let found = looks(&mut watch, 8, 250, 1_000);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(watch.at_the_end(8), None);
        assert_eq!(
            watch.at_the_end(9),
            Some(Finding::Again { after: ms(1_000) })
        );
        assert_eq!(watch.at_the_end(10), None);
    }

    fn stalled_and_said(pulse: &Pulse) -> (Watchdog, Arc<Mutex<Vec<String>>>) {
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        let dog = start(pulse.clone(), FAST, None, move |text: &str| {
            heard.lock().unwrap().push(text.to_string());
        })
        .unwrap();
        assert!(said_within(
            &said,
            "has not turned for 0.2 s",
            Duration::from_secs(20)
        ));
        (dog, said)
    }

    #[test]
    fn a_loop_that_turns_again_and_ends_the_watch_at_once_is_still_said_to_turn_again() {
        let pulse = Pulse::default();
        let (mut dog, said) = stalled_and_said(&pulse);
        pulse.beat();
        dog.stop();
        let said = said.lock().unwrap();
        assert!(
            said.last()
                .is_some_and(|line| line.starts_with("the main loop turns again")),
            "{said:?}"
        );
        assert_eq!(
            said.iter()
                .filter(|line| line.contains("turns again"))
                .count(),
            1
        );
    }

    #[test]
    fn a_watch_that_ends_while_the_loop_still_stands_says_nothing_more() {
        let pulse = Pulse::default();
        let (mut dog, said) = stalled_and_said(&pulse);
        dog.stop();
        let said = said.lock().unwrap();
        assert!(
            said.iter().all(|line| line.contains("has not turned for")),
            "{said:?}"
        );
    }

    #[test]
    fn a_loop_that_beats_is_left_in_peace_and_the_thread_ends_when_told() {
        let pulse = Pulse::default();
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        let mut dog = start(pulse.clone(), PATIENT, None, move |text: &str| {
            heard.lock().unwrap().push(text.to_string());
        })
        .unwrap();
        let until = Instant::now() + Duration::from_millis(600);
        while Instant::now() < until {
            pulse.beat();
            thread::sleep(Duration::from_millis(2));
        }
        let asked = Instant::now();
        dog.stop();
        assert!(asked.elapsed() < Duration::from_secs(5));
        assert_eq!(*said.lock().unwrap(), Vec::<String>::new());
        assert_eq!(pulse.stalls(), (0, Duration::ZERO));
        dog.stop();
    }
}
