use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bach_model::{ConnectorId, CrtcId};
use calloop::channel::{Channel, Event as Told, SyncSender};
use calloop::{EventLoop, LoopHandle, RegistrationToken};
use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dumb::DumbAllocator;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime};
use smithay::backend::renderer::Bind as _;
use smithay::reexports::drm::control::{
    Device as ControlDevice, Event as DrmControlEvent, Mode as DrmMode, connector, crtc,
};

use crate::adapter::{CardId, Order, Request, Unlit};
use crate::backend::dumb::{self, Black, DumbSurface, GbmSurface, Unshown};
use crate::backend::fetched::Fetcher;
use crate::backend::kms;
use crate::backend::showing::{Facts, Flip, Frame, Glass, Load, Part, Picture, Said, Shows};
use crate::backend::trial;
use crate::backend::tty::{SHEET, already_drained, error_kind, handle, lit_by};

pub const WORDS_QUEUED: usize = 32;
pub const PATIENCE: Duration = Duration::from_secs(10);
const BARE_FOR: Duration = Duration::from_secs(5);
const FIRST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_secs(600);
const KEPT_CHANGES: usize = 4;
const AGAIN: Duration = Duration::from_millis(16);
const DRAIN_READS: usize = 32;
pub const PIXEL: usize = 4;

pub type Lights = (ConnectorId, CrtcId, DrmMode);

pub enum Word {
    Begin(DrmDeviceFd),
    Order(Order<DrmMode>),
    Frame(Frame),
    Look,
    End,
}

#[derive(Debug)]
pub enum News {
    Awake,
    Said(Said),
    Ended(Option<String>),
}

pub type Tell = SyncSender<(CardId, News)>;

pub fn start(
    card: CardId,
    render_node: Option<PathBuf>,
    facts: Arc<Facts>,
    tell: Tell,
) -> Result<(SyncSender<Word>, JoinHandle<()>), String> {
    let (words, heard) = calloop::channel::sync_channel(WORDS_QUEUED);
    let thread = std::thread::Builder::new()
        .name("bach-card".to_string())
        .spawn(move || {
            let awake = render_node.and_then(|node| File::open(node).ok());
            let why = match tell.try_send((card, News::Awake)) {
                Ok(()) => serve(card, heard, &facts, &tell, awake).err(),
                Err(_) => None,
            };
            let _ = tell.try_send((card, News::Ended(why)));
        })
        .map_err(|e| format!("cannot start the thread of a graphics card: {e}"))?;
    Ok((words, thread))
}

#[derive(Default)]
pub struct Looks(BTreeMap<u64, Look>);

#[derive(Default)]
struct Look {
    due: Option<Instant>,
    rests_until: Option<Instant>,
    pause: Option<Duration>,
}

impl Looks {
    pub fn unknown(&mut self, device: u64, now: Instant) {
        self.0.entry(device).or_insert_with(|| Look {
            due: Some(now),
            ..Look::default()
        });
    }

    pub fn word(&mut self, device: u64, now: Instant) {
        let look = self.0.entry(device).or_default();
        look.due = Some(look.rests_until.map_or(now, |until| until.max(now)));
    }

    pub fn is_due(&self, device: u64, now: Instant) -> bool {
        self.0
            .get(&device)
            .and_then(|look| look.due)
            .is_some_and(|due| due <= now)
    }

    pub fn waits(&self) -> bool {
        self.0.values().any(|look| look.due.is_some())
    }

    pub fn opens(&mut self, device: u64) {
        self.0.entry(device).or_default().due = None;
    }

    pub fn finds(&mut self, device: u64, monitor: bool, now: Instant) {
        let look = self.0.entry(device).or_default();
        if monitor {
            *look = Look::default();
            return;
        }
        let pause = look.pause.map_or(FIRST_PAUSE, |pause| pause * 2);
        look.pause = Some(pause.min(LONGEST_PAUSE));
        look.rests_until = now.checked_add(pause.min(LONGEST_PAUSE));
    }

    pub fn forgets(&mut self, device: u64) {
        self.0.remove(&device);
    }

    pub fn keeps(&mut self, devices: &[(u64, PathBuf)]) {
        let listed = |device: &u64| devices.iter().any(|(known, _)| known == device);
        self.0.retain(|device, _| listed(device));
    }
}

#[derive(Default)]
pub struct Bare {
    since: Option<Instant>,
    told: bool,
}

impl Bare {
    pub fn is(&mut self, bare: bool, now: Instant) -> Option<bool> {
        let since = *self.since.get_or_insert(now);
        if !bare {
            self.since = None;
        }
        let warns = bare && now.saturating_duration_since(since) >= BARE_FOR;
        (std::mem::replace(&mut self.told, warns) != warns).then_some(warns)
    }
}

pub struct Opened {
    pub seat: OwnedFd,
    pub scans: std::sync::mpsc::SyncSender<Request>,
    pub retired: Arc<AtomicBool>,
}

pub struct Beside {
    pub id: CardId,
    pub device: u64,
    pub path: PathBuf,
    pub opened: Option<Opened>,
    pub covered: Option<u64>,
    pub looked: bool,
    words: SyncSender<Word>,
    thread: JoinHandle<()>,
    facts: Arc<Facts>,
    asked: Option<(Instant, Option<Lights>)>,
    skips: u32,
    silent: bool,
    gone: bool,
    ending: Option<Instant>,
}

pub enum Heard {
    Nothing,
    Anew,
    Done(Option<Lights>),
}

impl Beside {
    pub fn new(
        id: CardId,
        (device, path): (u64, PathBuf),
        (words, thread): (SyncSender<Word>, JoinHandle<()>),
        facts: Arc<Facts>,
    ) -> Self {
        Self {
            id,
            device,
            path,
            opened: None,
            covered: None,
            looked: false,
            words,
            thread,
            facts,
            asked: None,
            skips: 0,
            silent: false,
            gone: false,
            ending: None,
        }
    }

    fn talks(&self) -> bool {
        !self.silent && !self.gone && self.ending.is_none()
    }

    pub fn is_in_use(&self) -> bool {
        self.opened.is_some() && !self.silent && !self.gone
    }

    pub fn has_ended(&self) -> bool {
        self.thread.is_finished()
    }

    pub fn is_ending(&self) -> bool {
        self.ending.is_some()
    }

    pub fn is_silent(&self) -> bool {
        self.silent
    }

    pub fn can_darken(&self) -> bool {
        self.gone || self.opened.is_none() || self.talks()
    }

    pub fn scans(&self) -> Option<&std::sync::mpsc::SyncSender<Request>> {
        let opened = self.opened.as_ref().filter(|_| self.talks())?;
        Some(&opened.scans)
    }

    pub fn begins(&mut self, opened: Opened, fd: DrmDeviceFd) -> Result<(), String> {
        self.opened = Some(opened);
        self.words
            .try_send(Word::Begin(fd))
            .map_err(|_| "its thread does not listen".to_string())
    }

    pub fn orders(&mut self, order: Order<DrmMode>) -> bool {
        if self.opened.is_none() || !self.talks() {
            return false;
        }
        let lights = match &order {
            Order::Light {
                connector,
                crtc,
                mode,
            } => Some((*connector, *crtc, *mode)),
            _ => None,
        };
        let taken = self.words.try_send(Word::Order(order)).is_ok();
        if taken {
            self.skips += u32::from(self.asked.is_some());
            self.asked = Some((Instant::now(), lights));
        }
        taken
    }

    pub fn answered(&mut self) -> Heard {
        if self.skips > 0 {
            self.skips -= 1;
            return Heard::Nothing;
        }
        let asked = self.asked.take();
        if std::mem::take(&mut self.silent) {
            return Heard::Anew;
        }
        match asked {
            Some((_, lights)) => Heard::Done(lights),
            None => Heard::Nothing,
        }
    }

    pub fn falls_silent(&mut self, now: Instant) -> bool {
        let asked = self.asked.as_ref().map(|(since, _)| *since);
        let late = asked
            .or(self.ending)
            .is_some_and(|since| now.saturating_duration_since(since) > PATIENCE);
        if !late || self.silent {
            return false;
        }
        self.silent = true;
        true
    }

    pub fn shows(&self, frame: Frame) -> Result<(), Unshown> {
        self.words
            .try_send(Word::Frame(frame))
            .map_err(|_| Unshown::Busy)
    }

    pub fn looks(&self) {
        let _ = self.words.try_send(Word::Look);
    }

    pub fn lends(&self, lends: bool) {
        self.facts.lends(lends);
    }

    pub fn fetches(&self) -> bool {
        self.facts.fetches()
    }

    pub fn turn(&self) -> u64 {
        self.facts.turn()
    }

    pub fn holds(&self, ours: bool) {
        self.facts.holds(ours);
    }

    pub fn hides(&mut self, hidden: bool) {
        if hidden {
            self.covered = None;
        }
        self.facts.hides(hidden);
        self.looks();
    }

    pub fn ends(&mut self) {
        if self.ending.is_none() && self.words.try_send(Word::End).is_ok() {
            self.ending = Some(Instant::now());
        }
    }

    pub fn is_gone(&mut self) {
        self.gone = true;
        self.ends();
    }

    pub fn covers(&self, lock: u64) -> bool {
        self.gone || self.opened.is_none() || self.covered == Some(lock)
    }
}

struct Work {
    handle: LoopHandle<'static, Work>,
    card: CardId,
    facts: Arc<Facts>,
    tell: Tell,
    awake: Option<File>,
    shows: Option<(Shows<Panes>, RegistrationToken)>,
    ends: Option<Result<(), String>>,
}

fn serve(
    card: CardId,
    heard: Channel<Word>,
    facts: &Arc<Facts>,
    tell: &Tell,
    awake: Option<File>,
) -> Result<(), String> {
    let mut event_loop: EventLoop<'static, Work> =
        EventLoop::try_new().map_err(|e| format!("cannot wait for a graphics card: {e}"))?;
    let handle = event_loop.handle();
    handle
        .insert_source(heard, |told, (), work| match told {
            Told::Msg(word) => work.hears(word),
            Told::Closed => work.ends = Some(Ok(())),
        })
        .map_err(|e| format!("cannot hear what to show: {e}"))?;
    let mut work = Work {
        handle,
        card,
        facts: Arc::clone(facts),
        tell: tell.clone(),
        awake,
        shows: None,
        ends: None,
    };
    loop {
        let owes = work
            .shows
            .as_ref()
            .is_some_and(|(shows, _)| shows.owes_black(facts));
        event_loop
            .dispatch(owes.then_some(AGAIN), &mut work)
            .map_err(|e| format!("cannot wait for a graphics card: {e}"))?;
        if owes {
            work.does(Shows::looks);
        }
        if let Some(ends) = work.ends.take() {
            return ends;
        }
    }
}

impl Work {
    fn hears(&mut self, word: Word) {
        match word {
            Word::Begin(fd) => {
                if let Err(why) = self.begins(fd) {
                    self.ends = Some(Err(why));
                }
            }
            Word::Order(order) => self.does(|shows, facts| shows.ordered(order, facts)),
            Word::Frame(frame) => self.does(|shows, facts| shows.framed(frame, facts)),
            Word::Look => self.does(Shows::looks),
            Word::End => {
                self.does(|shows, facts| {
                    let _ = shows.ordered(Order::Reset, facts);
                    Vec::new()
                });
                self.ends = Some(Ok(()));
            }
        }
    }

    fn begins(&mut self, fd: DrmDeviceFd) -> Result<(), String> {
        let (drm, events) =
            DrmDevice::new(fd.clone(), false).map_err(|e| format!("cannot drive it: {e}"))?;
        let token = self
            .handle
            .insert_source(events, |event, seen, work| match event {
                DrmEvent::VBlank(crtc) => {
                    let flip = flip(crtc, seen.as_ref());
                    work.does(|shows, facts| shows.flipped(flip, facts));
                }
                DrmEvent::Error(error) if already_drained(error_kind(&error)) => {}
                DrmEvent::Error(error) => {
                    work.ends = Some(Err(format!("display error: {error}")));
                }
            })
            .map_err(|e| format!("cannot watch it: {e}"))?;
        self.awake = None;
        self.shows = Some((Shows::new(Panes::on(drm, fd, &self.facts)), token));
        Ok(())
    }

    fn does(&mut self, what: impl FnOnce(&mut Shows<Panes>, &Facts) -> Vec<Said>) {
        let Some((shows, _)) = &mut self.shows else {
            return;
        };
        for said in what(shows, &self.facts) {
            if self.tell.try_send((self.card, News::Said(said))).is_err() {
                self.ends = Some(Err("nobody hears what it says".to_string()));
                return;
            }
        }
    }
}

fn flip(crtc: crtc::Handle, seen: Option<&DrmEventMetadata>) -> Flip {
    Flip {
        crtc: CrtcId(u32::from(crtc)),
        at: seen.and_then(|seen| match seen.time {
            DrmEventTime::Monotonic(at) => Some(at),
            DrmEventTime::Realtime(_) => None,
        }),
        sequence: seen.map(|seen| seen.sequence),
    }
}

enum Kept {
    Rows(DumbSurface),
    Drawn(GbmSurface, Black),
}

impl Kept {
    fn kms(&self) -> &dumb::Kms {
        match self {
            Kept::Rows(surface) => surface.surface(),
            Kept::Drawn(surface, _) => surface.surface(),
        }
    }

    fn format(&self) -> Fourcc {
        match self {
            Kept::Rows(surface) => surface.format(),
            Kept::Drawn(surface, _) => surface.format(),
        }
    }

    fn frame_submitted(&mut self) {
        match self {
            Kept::Rows(surface) => surface.frame_submitted(),
            Kept::Drawn(surface, _) => surface.frame_submitted(),
        }
    }
}

struct Pane {
    connector: connector::Handle,
    crtc: crtc::Handle,
    surface: Kept,
    whole: Part,
    changes: Changes,
}

struct Panes {
    drm: DrmDevice,
    fd: DrmDeviceFd,
    unfreed: kms::Unfreed,
    left_by_a_test: trial::Left,
    facts: Arc<Facts>,
    fetcher: Option<Fetcher>,
    panes: Vec<Pane>,
}

impl Panes {
    fn on(drm: DrmDevice, fd: DrmDeviceFd, facts: &Arc<Facts>) -> Self {
        let fetcher = (drm.is_atomic() && facts.lent())
            .then(|| Fetcher::on(&fd).ok())
            .flatten()
            .filter(|fetcher| !fetcher.drawing.software())
            .filter(|fetcher| fetcher.reads(SHEET));
        facts.can_fetch(fetcher.is_some());
        Self {
            facts: Arc::clone(facts),
            fetcher,
            drm,
            fd,
            unfreed: kms::Unfreed::default(),
            left_by_a_test: trial::Left::default(),
            panes: Vec::new(),
        }
    }

    fn drawn(&mut self, on: (connector::Handle, crtc::Handle, &DrmMode)) -> Result<Kept, String> {
        let fetcher = self.fetcher.as_mut().ok_or("it cannot draw")?;
        let black = Black::new(&self.fd, on.2.size())?;
        let draws = fetcher.drawing.formats();
        let gbm = fetcher.gbm.clone();
        let renderer = fetcher.drawing.renderer();
        let surface = lit_by::<dumb::Gbm>(
            &mut self.drm,
            (&self.fd, &self.unfreed),
            on,
            |plane| dumb::shared(plane, &draws),
            move || {
                GbmAllocator::new(
                    gbm.clone(),
                    GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
                )
            },
            |buffer| {
                renderer
                    .bind(buffer)
                    .map(drop)
                    .map_err(|e| format!("it cannot draw into its buffers: {e}"))
            },
        )?;
        Ok(Kept::Drawn(surface, black))
    }

    fn rows(&mut self, on: (connector::Handle, crtc::Handle, &DrmMode)) -> Result<Kept, String> {
        let fd = self.fd.clone();
        lit_by::<dumb::Rows>(
            &mut self.drm,
            (&self.fd, &self.unfreed),
            on,
            dumb::offered,
            move || DumbAllocator::new(fd.clone()),
            |_| Ok(()),
        )
        .map(Kept::Rows)
    }

    fn pane(&mut self, crtc: CrtcId) -> Option<&mut Pane> {
        self.panes
            .iter_mut()
            .find(|pane| u32::from(pane.crtc) == crtc.0)
    }
}

fn handles(
    connector: ConnectorId,
    crtc: CrtcId,
) -> Result<(connector::Handle, crtc::Handle), String> {
    Ok((
        handle(connector.0).ok_or("a connector without a number")?,
        handle(crtc.0).ok_or("a CRTC without a number")?,
    ))
}

impl Glass for Panes {
    type Mode = DrmMode;

    fn reset(&mut self) -> Result<(), String> {
        self.drm
            .activate(false)
            .map_err(|e| format!("cannot take the display back: {e}"))?;
        self.panes.clear();
        self.drm
            .reset_state()
            .map_err(|e| format!("cannot switch every screen off: {e}"))
    }

    fn light(&mut self, (on, to): (ConnectorId, CrtcId), mode: &DrmMode) -> Result<(), Unlit> {
        let (connector, crtc) = handles(on, to)?;
        if self
            .panes
            .iter()
            .any(|pane| pane.crtc == crtc || pane.connector == connector)
        {
            return Err(format!("{connector:?} or {crtc:?} is still in use").into());
        }
        trial::new_screen(
            &self.drm,
            &self.fd,
            &mut self.left_by_a_test,
            connector,
            crtc,
            mode,
        )?;
        let drawn = self
            .facts
            .fetches()
            .then(|| self.drawn((connector, crtc, mode)))
            .and_then(Result::ok);
        self.facts.can_fetch(drawn.is_some());
        let surface = match drawn {
            Some(drawn) => drawn,
            None => self.rows((connector, crtc, mode))?,
        };
        let (width, height) = mode.size();
        self.panes.push(Pane {
            connector,
            crtc,
            surface,
            whole: Part {
                x: 0,
                y: 0,
                width: usize::from(width),
                height: usize::from(height),
            },
            changes: Changes::default(),
        });
        Ok(())
    }

    fn off(&mut self, crtc: CrtcId) -> Result<(), String> {
        let Some(index) = self
            .panes
            .iter()
            .position(|pane| u32::from(pane.crtc) == crtc.0)
        else {
            return Ok(());
        };
        if let Some(pane) = self.panes.get_mut(index) {
            match &mut pane.surface {
                Kept::Rows(surface) => surface.surface_mut().switch_off(true)?,
                Kept::Drawn(surface, _) => surface.surface_mut().switch_off(true)?,
            };
        }
        self.panes.swap_remove(index);
        Ok(())
    }

    fn fits(
        &mut self,
        new: &(ConnectorId, CrtcId, DrmMode),
        lowered: &(ConnectorId, CrtcId, DrmMode),
    ) -> Result<(), Unlit> {
        let (connector, crtc) = handles(new.0, new.1)?;
        let (lit, held) = handles(lowered.0, lowered.1)?;
        let pane = self
            .panes
            .iter()
            .find(|pane| pane.crtc == held && pane.connector == lit)
            .ok_or("the screen that would step down is not lit as it was")?;
        trial::beside_a_lower_screen(
            &self.drm,
            &self.fd,
            &mut self.left_by_a_test,
            (connector, crtc, &new.2),
            (lit, held, pane.surface.kms().plane()),
            pane.surface.format(),
            &lowered.2,
        )
    }

    fn show(
        &mut self,
        crtc: CrtcId,
        picture: Picture<'_>,
        still: &dyn Fn() -> bool,
    ) -> Result<(), Unshown> {
        let fetcher = self.fetcher.as_mut();
        let pane = self
            .panes
            .iter_mut()
            .find(|pane| u32::from(pane.crtc) == crtc.0)
            .ok_or_else(|| "the screen is not lit".to_string())?;
        let Pane {
            surface,
            whole,
            changes,
            ..
        } = pane;
        let held = |memory: &mut dumb::Memory, label: &dumb::Label| {
            memory.takes::<u64>(label).map(|held| *held)
        };
        match (surface, picture) {
            (Kept::Rows(surface), Picture::Black) => {
                surface.next_buffer()?;
                surface.written(|bytes, _| bytes.fill(0))?;
                if !still() {
                    return Err(Unshown::Busy);
                }
                surface.queue_buffer(None)
            }
            (
                Kept::Rows(surface),
                Picture::Made {
                    load: Load::Rows(rows),
                    changed,
                },
            ) => {
                let (_, held) = surface.next_buffer_with(held)?;
                let newest = changes.adds(changed);
                let lacks = changes.since(held).unwrap_or(*whole);
                surface.written(|bytes, pitch| {
                    copies(
                        (rows, whole.width * PIXEL, (lacks.x, lacks.y)),
                        (bytes, pitch),
                        lacks,
                    );
                })?;
                surface.remembers(|memory, label| memory.says(label, std::rc::Rc::new(newest)));
                if !still() {
                    return Err(Unshown::Busy);
                }
                surface.queue_buffer(None)
            }
            (Kept::Drawn(surface, black), Picture::Black) => {
                if !still() {
                    return Err(Unshown::Busy);
                }
                surface.queue_black(black)
            }
            (
                Kept::Drawn(surface, _),
                Picture::Made {
                    load: Load::Sheet(sheet),
                    changed,
                },
            ) => {
                let fetcher = fetcher.ok_or_else(|| "it cannot draw".to_string())?;
                let (mut buffer, held) = surface.next_buffer_with(held)?;
                let newest = changes.adds(changed);
                let lacks = changes.since(held).unwrap_or(*whole);
                fetcher.fetches(sheet, &mut buffer, lacks, still)?;
                surface.remembers(|memory, label| memory.says(label, std::rc::Rc::new(newest)));
                if !still() {
                    return Err(Unshown::Busy);
                }
                surface.queue_buffer(None)
            }
            (Kept::Rows(_), _) | (Kept::Drawn(..), _) => {
                Err("the picture came in another way than asked"
                    .to_string()
                    .into())
            }
        }
    }

    fn seen(&mut self, crtc: CrtcId) {
        if let Some(pane) = self.pane(crtc) {
            pane.surface.frame_submitted();
        }
    }

    fn flips(&mut self) -> Vec<Flip> {
        let mut flips = Vec::new();
        for _ in 0..DRAIN_READS {
            let Ok(events) = self.drm.receive_events() else {
                break;
            };
            flips.extend(events.filter_map(|event| match event {
                DrmControlEvent::PageFlip(flip) => Some(Flip {
                    crtc: CrtcId(u32::from(flip.crtc)),
                    at: Some(flip.duration),
                    sequence: Some(flip.frame),
                }),
                _ => None,
            }));
        }
        flips
    }
}

#[derive(Debug, Default)]
pub struct Changes {
    newest: u64,
    kept: VecDeque<Part>,
}

impl Changes {
    pub fn adds(&mut self, changed: Part) -> u64 {
        self.newest += 1;
        if self.kept.len() == KEPT_CHANGES {
            self.kept.pop_front();
        }
        self.kept.push_back(changed);
        self.newest
    }

    pub fn since(&self, held: Option<u64>) -> Option<Part> {
        let missed = usize::try_from(self.newest.checked_sub(held?)?).ok()?;
        let first = self.kept.len().checked_sub(missed)?;
        self.kept.iter().skip(first).copied().reduce(Part::with)
    }
}

pub fn copies(
    (from, stride, (left, top)): (&[u8], usize, (usize, usize)),
    (to, pitch): (&mut [u8], usize),
    part: Part,
) {
    let bytes = part.width * PIXEL;
    for row in 0..part.height {
        let start = (top + row) * stride + left * PIXEL;
        let place = (part.y + row) * pitch + part.x * PIXEL;
        if let (Some(from), Some(to)) = (
            from.get(start..start + bytes),
            to.get_mut(place..place + bytes),
        ) {
            to.copy_from_slice(from);
        }
    }
}

pub fn render_node(class: &Path, card: &Path) -> Option<PathBuf> {
    let beside = class.join(card.file_name()?).join("device/drm");
    std::fs::read_dir(beside)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .find(|name| name.to_string_lossy().starts_with("renderD"))
        .map(|name| Path::new("/dev/dri").join(name))
}

pub fn of_the_seat(opened: &impl AsFd) -> Result<DrmDeviceFd, String> {
    let copy = opened
        .as_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("cannot hold it: {e}"))?;
    Ok(DrmDeviceFd::new(smithay::utils::DeviceFd::from(copy)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn part(x: usize, y: usize, width: usize, height: usize) -> Part {
        Part {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_buffer_lacks_every_change_since_it_was_filled() {
        let mut changes = Changes::default();
        let first = changes.adds(part(0, 0, 9, 9));
        assert_eq!(changes.since(None), None);
        let second = changes.adds(part(1, 1, 1, 1));
        let third = changes.adds(part(4, 2, 2, 1));
        assert_eq!(changes.since(Some(first)), Some(part(1, 1, 5, 2)));
        assert_eq!(changes.since(Some(second)), Some(part(4, 2, 2, 1)));
        assert_eq!(changes.since(Some(third)), None);
        for _ in 0..KEPT_CHANGES {
            changes.adds(part(0, 0, 1, 1));
        }
        assert_eq!(changes.since(Some(second)), None);
        assert_eq!(changes.since(Some(third)), Some(part(0, 0, 1, 1)));
    }

    #[test]
    fn a_picture_in_which_nothing_changed_adds_nothing_to_what_a_buffer_lacks() {
        let mut changes = Changes::default();
        let first = changes.adds(part(0, 0, 9, 9));
        let second = changes.adds(part(7, 7, 1, 1));
        changes.adds(Part::default());
        assert_eq!(changes.since(Some(first)), Some(part(7, 7, 1, 1)));
        assert_eq!(changes.since(Some(second)), Some(Part::default()));
    }

    #[test]
    fn only_the_changed_part_is_copied_into_rows_of_another_length() {
        let from: Vec<u8> = (0..4 * 4 * 3).collect();
        let mut to = vec![0xff; 24 * 3];
        copies((&from, 16, (1, 1)), (&mut to, 24), part(1, 1, 2, 2));
        let mut wanted = vec![0xff; 24 * 3];
        wanted[28..36].copy_from_slice(&from[20..28]);
        wanted[52..60].copy_from_slice(&from[36..44]);
        assert_eq!(to, wanted);
    }

    #[test]
    fn a_card_that_sends_word_at_each_look_is_looked_at_ever_less_often() {
        let (card, start) = (7, Instant::now());
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut looks = Looks::default();
        looks.unknown(card, start);
        assert!(looks.is_due(card, start));
        looks.opens(card);
        looks.unknown(card, start);
        assert!(!looks.waits());
        looks.finds(card, false, start);
        looks.word(card, start);
        assert!(!looks.is_due(card, after(1)));
        assert!(looks.is_due(card, after(2)));
        looks.opens(card);
        looks.finds(card, false, after(2));
        looks.word(card, after(3));
        assert!(!looks.is_due(card, after(5)));
        assert!(looks.is_due(card, after(6)));
        for _ in 0..20 {
            looks.finds(card, false, after(6));
        }
        looks.word(card, after(7));
        assert!(!looks.is_due(card, after(605)));
        assert!(looks.is_due(card, after(606)));
        looks.finds(card, true, after(700));
        looks.word(card, after(700));
        assert!(looks.is_due(card, after(700)));
        looks.keeps(&[(card, PathBuf::new())]);
        assert!(looks.waits());
        looks.forgets(card);
        assert!(!looks.waits());
        looks.word(card, after(700));
        looks.keeps(&[]);
        assert!(!looks.waits());
    }

    fn beside(room: usize) -> (Beside, Channel<Word>) {
        let (words, heard) = calloop::channel::sync_channel(room);
        let thread = std::thread::spawn(|| {});
        let facts = Arc::new(Facts::default());
        let beside = Beside::new(CardId(2), (7, PathBuf::new()), (words, thread), facts);
        (beside, heard)
    }

    fn opened(room: usize) -> (Beside, Channel<Word>) {
        let (mut beside, heard) = beside(room);
        beside.opened = Some(Opened {
            seat: File::open("/dev/null").unwrap().into(),
            scans: std::sync::mpsc::sync_channel(1).0,
            retired: Arc::default(),
        });
        (beside, heard)
    }

    #[test]
    fn a_card_that_neither_answers_nor_ends_is_silent_and_never_taken_for_dark() {
        let asks: [fn(&mut Beside); 2] =
            [|beside| assert!(beside.orders(Order::Reset)), Beside::ends];
        for ask in asks {
            assert!(beside(1).0.can_darken());
            let (mut beside, _heard) = opened(4);
            ask(&mut beside);
            let now = Instant::now();
            assert!(!beside.falls_silent(now));
            assert!(beside.falls_silent(now + PATIENCE + AGAIN));
            assert!(!beside.falls_silent(now + PATIENCE + PATIENCE));
            assert!(beside.is_silent());
            assert!(!beside.is_in_use());
            assert!(beside.scans().is_none());
            assert!(!beside.orders(Order::Reset));
            assert!(!beside.covers(1));
            assert!(!beside.can_darken());
            beside.is_gone();
            assert!(beside.can_darken());
        }
    }

    #[test]
    fn a_silent_card_that_answers_is_taken_anew_and_hears_orders_again() {
        let (mut beside, _heard) = opened(4);
        assert!(beside.orders(Order::Reset));
        assert!(beside.falls_silent(Instant::now() + PATIENCE + AGAIN));
        assert!(matches!(beside.answered(), Heard::Anew));
        assert!(beside.is_in_use() && beside.scans().is_some());
        assert!(beside.orders(Order::Reset));
        assert!(matches!(beside.answered(), Heard::Done(None)));
    }

    #[test]
    fn an_answer_to_an_order_from_before_the_last_one_counts_for_nothing() {
        let (mut beside, _heard) = opened(4);
        for _ in 0..3 {
            assert!(beside.orders(Order::Reset));
        }
        assert!(matches!(beside.answered(), Heard::Nothing));
        assert!(matches!(beside.answered(), Heard::Nothing));
        assert!(matches!(beside.answered(), Heard::Done(None)));
        assert!(matches!(beside.answered(), Heard::Nothing));
    }

    #[test]
    fn an_order_for_which_there_is_no_room_is_not_waited_for() {
        let (mut beside, _heard) = opened(1);
        beside.looks();
        assert!(!beside.orders(Order::Reset));
        assert!(!beside.falls_silent(Instant::now() + PATIENCE + AGAIN));
    }

    #[test]
    fn only_the_word_about_this_very_lock_covers_an_open_card() {
        let (beside, _heard) = beside(1);
        assert!(beside.covers(3));
        let (mut beside, _heard) = opened(4);
        assert!(!beside.covers(3));
        beside.covered = Some(3);
        assert!(beside.covers(3) && !beside.covers(4));
        let away = crate::backend::showing::AWAY;
        beside.covered = Some(away);
        beside.hides(true);
        assert!(!beside.covers(away));
        beside.covered = Some(away);
        beside.hides(false);
        assert!(beside.covers(away));
        beside.ends();
        assert!(!beside.covers(4));
        beside.is_gone();
        assert!(beside.covers(4));
    }

    #[test]
    fn a_card_is_told_once_to_end_and_its_thread_ends() {
        let (mut beside, heard) = opened(4);
        beside.ends();
        beside.ends();
        beside.is_gone();
        assert!(matches!(heard.try_recv(), Ok(Word::End)));
        assert!(heard.try_recv().is_err());
        let (tell, said) = calloop::channel::sync_channel(4);
        let facts = Arc::new(Facts::default());
        let (words, thread) = start(CardId(2), None, facts, tell).unwrap();
        assert!(matches!(said.recv(), Ok((CardId(2), News::Awake))));
        words.try_send(Word::Look).unwrap();
        words.try_send(Word::End).unwrap();
        assert!(matches!(said.recv(), Ok((CardId(2), News::Ended(None)))));
        thread.join().unwrap();
    }

    #[test]
    fn a_monitor_that_stays_bare_for_five_seconds_is_told_once_and_so_is_its_end() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut bare = Bare::default();
        assert_eq!(bare.is(true, start), None);
        assert_eq!(bare.is(true, after(4)), None);
        assert_eq!(bare.is(false, after(5)), None);
        assert_eq!(bare.is(true, after(6)), None);
        assert_eq!(bare.is(true, after(11)), Some(true));
        assert_eq!(bare.is(true, after(12)), None);
        assert_eq!(bare.is(false, after(13)), Some(false));
        assert_eq!(bare.is(false, after(14)), None);
    }

    #[test]
    fn a_part_outside_the_picture_copies_nothing() {
        let mut to = vec![7; 16];
        copies((&[1; 16], 8, (1, 1)), (&mut to, 8), part(1, 1, 5, 5));
        assert_eq!(to, vec![7; 16]);
    }
}
