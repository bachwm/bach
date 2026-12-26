use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bach_model::PlaceId;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation::{
    self, WpPresentation,
};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::{
    self, WpPresentationFeedback,
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Clock, Monotonic};

use super::Server;
use super::drawn::{Onto, Picture};
use super::held::{Kind, Over};

pub const VERSION: u32 = 2;
pub(super) const UNANSWERED: usize = 64;
const NANOS_IN_A_THOUSAND_SECONDS: u64 = 1_000_000_000_000;
const HALF_A_TURN: u32 = 1 << 31;
const TURN: u64 = 1 << 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Asked,
    Committed,
    Sent(u64),
    Applied,
}

#[derive(Debug)]
struct Wish<F> {
    feedback: F,
    stage: Stage,
    until: Option<u64>,
    turn: u64,
    frames: Vec<u64>,
}

#[derive(Debug)]
struct OfOne<F> {
    wishes: Vec<Wish<F>>,
    anew: bool,
    applied: u64,
}

#[derive(Debug)]
struct OnItsWay<K> {
    frame: u64,
    lives: Weak<()>,
    surfaces: Vec<K>,
}

#[derive(Debug)]
pub(super) struct Feedbacks<K, F> {
    of: HashMap<K, OfOne<F>>,
    frames: Vec<OnItsWay<K>>,
    last: u64,
    turns: u64,
}

impl<K: Clone + Eq + Hash, F> Feedbacks<K, F> {
    pub(super) fn new() -> Feedbacks<K, F> {
        Feedbacks {
            of: HashMap::new(),
            frames: Vec::new(),
            last: 0,
            turns: 0,
        }
    }

    fn asks(&mut self, surface: K, feedback: F) -> usize {
        let one = self.of.entry(surface).or_insert_with(|| OfOne {
            wishes: Vec::new(),
            anew: false,
            applied: 0,
        });
        one.wishes.push(Wish {
            feedback,
            stage: Stage::Asked,
            until: None,
            turn: 0,
            frames: Vec::new(),
        });
        one.wishes.len()
    }

    fn committed(&mut self, surface: &K, anew: bool) -> Vec<F> {
        self.changes(surface, |one| {
            let asked = one.wishes.iter().any(|wish| wish.stage == Stage::Asked);
            let replaces = anew || asked;
            one.anew |= replaces;
            let late = one.without(|wish| replaces && wish.stage == Stage::Committed);
            for wish in &mut one.wishes {
                if wish.stage == Stage::Asked {
                    wish.stage = Stage::Committed;
                }
            }
            late
        })
    }

    fn sent(&mut self, surface: &K, ticket: u64) {
        self.changes(surface, |one| {
            let anew = std::mem::take(&mut one.anew);
            for wish in &mut one.wishes {
                match wish.stage {
                    Stage::Committed => wish.stage = Stage::Sent(ticket),
                    Stage::Sent(_) | Stage::Applied if anew => {
                        wish.until.get_or_insert(ticket);
                    }
                    _ => {}
                }
            }
            Vec::new()
        });
    }

    fn applied(&mut self, surface: &K, ticket: u64) -> Vec<F> {
        self.turns += 1;
        let turn = self.turns;
        self.changes(surface, |one| {
            one.applied = ticket;
            for wish in &mut one.wishes {
                if matches!(wish.stage, Stage::Sent(sent) if sent <= ticket) {
                    wish.stage = Stage::Applied;
                    wish.turn = turn;
                }
            }
            one.late()
        })
    }

    fn outdated(&mut self, surface: &K) -> Vec<F> {
        self.changes(surface, |one| {
            for wish in &mut one.wishes {
                if wish.stage != Stage::Asked {
                    wish.until = Some(one.applied);
                }
            }
            one.late()
        })
    }

    fn gone(&mut self, surface: &K) -> Vec<F> {
        let one = self.of.remove(surface);
        one.into_iter()
            .flat_map(|one| one.wishes)
            .map(|wish| wish.feedback)
            .collect()
    }

    fn latest_waiting(&self, surface: &K) -> Option<u64> {
        let one = self.of.get(surface)?;
        let wishes = one.wishes.iter();
        let current = wishes.filter(|wish| wish.is_current(one.applied));
        current.map(|wish| wish.turn).max()
    }

    fn drawn(&mut self, shown: impl IntoIterator<Item = K>) -> Option<(u64, Arc<()>)> {
        if self.of.is_empty() {
            return None;
        }
        let frame = self.last.wrapping_add(1);
        let surfaces: Vec<K> = shown
            .into_iter()
            .filter(|surface| self.of.get_mut(surface).is_some_and(|one| one.is_in(frame)))
            .collect();
        if surfaces.is_empty() {
            return None;
        }
        self.last = frame;
        let life = Arc::new(());
        self.frames.push(OnItsWay {
            frame,
            lives: Arc::downgrade(&life),
            surfaces,
        });
        Some((frame, life))
    }

    fn arrived(&mut self, frame: u64) -> Vec<F> {
        let Some(at) = self.frames.iter().position(|one| one.frame == frame) else {
            return Vec::new();
        };
        let surfaces = self.frames.swap_remove(at).surfaces;
        surfaces
            .iter()
            .flat_map(|surface| {
                self.changes(surface, |one| {
                    one.without(|wish| wish.frames.contains(&frame))
                })
            })
            .collect()
    }

    fn lost(&mut self) -> Vec<F> {
        let lost = self
            .frames
            .extract_if(.., |one| one.lives.strong_count() == 0);
        let lost: Vec<OnItsWay<K>> = lost.collect();
        let mut late = Vec::new();
        for OnItsWay {
            frame, surfaces, ..
        } in lost
        {
            for surface in &surfaces {
                late.extend(self.changes(surface, |one| {
                    for wish in &mut one.wishes {
                        wish.frames.retain(|on| *on != frame);
                    }
                    one.late()
                }));
            }
        }
        late
    }

    fn changes(&mut self, surface: &K, by: impl FnOnce(&mut OfOne<F>) -> Vec<F>) -> Vec<F> {
        let Some(one) = self.of.get_mut(surface) else {
            return Vec::new();
        };
        let out = by(one);
        if one.wishes.is_empty() {
            self.of.remove(surface);
        }
        out
    }
}

impl<F> OfOne<F> {
    fn without(&mut self, gone: impl Fn(&Wish<F>) -> bool) -> Vec<F> {
        let gone = self.wishes.extract_if(.., |wish| gone(wish));
        gone.map(|wish| wish.feedback).collect()
    }

    fn is_in(&mut self, frame: u64) -> bool {
        let applied = self.applied;
        let wishes = self.wishes.iter_mut();
        let current = wishes
            .filter(|wish| wish.is_current(applied))
            .filter(|wish| !wish.frames.contains(&frame));
        current.map(|wish| wish.frames.push(frame)).count() > 0
    }

    fn late(&mut self) -> Vec<F> {
        let applied = self.applied;
        self.without(|wish| wish.is_over(applied) && wish.frames.is_empty())
    }
}

impl<F> Wish<F> {
    fn is_current(&self, applied: u64) -> bool {
        self.stage == Stage::Applied && !self.is_over(applied)
    }

    fn is_over(&self, applied: u64) -> bool {
        self.until.is_some_and(|until| until <= applied)
    }
}

#[derive(Debug)]
pub struct Awaited {
    frame: u64,
    place: PlaceId,
    _life: Arc<()>,
}

pub fn counted_on(last: u64, sequence: u32) -> u64 {
    let (turns, before) = (last / TURN, low(last));
    let turned = sequence < before && before - sequence > HALF_A_TURN;
    (turns + u64::from(turned)) * TURN + u64::from(sequence)
}

fn missed(feedbacks: impl IntoIterator<Item = WpPresentationFeedback>) {
    for feedback in feedbacks {
        feedback.discarded();
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Arrival {
    pub at: Option<Duration>,
    pub sequence: Option<u64>,
    pub refresh_mhz: i32,
}

impl Arrival {
    fn refresh(&self) -> u32 {
        let refresh = u64::try_from(self.refresh_mhz).unwrap_or(0);
        let nanos = NANOS_IN_A_THOUSAND_SECONDS
            .checked_div(refresh)
            .unwrap_or(0);
        u32::try_from(nanos).unwrap_or(0)
    }

    fn told(&self) -> (Duration, wp_presentation_feedback::Kind) {
        use wp_presentation_feedback::Kind;
        let done = Kind::Vsync | Kind::HwCompletion;
        match self.at {
            Some(at) => (at, done | Kind::HwClock),
            None => (Duration::from(Clock::<Monotonic>::new().now()), done),
        }
    }
}

impl Server {
    pub fn offers_presentation(&mut self) {
        self.handle
            .create_global::<Server, WpPresentation, ()>(VERSION, ());
    }

    pub(super) fn feedbacks_commit(&mut self, surface: &WlSurface, anew: bool) {
        missed(self.feedbacks.committed(&surface.id(), anew));
    }

    pub(super) fn feedbacks_sent(&mut self, surface: &WlSurface, ticket: u64) {
        self.feedbacks.sent(&surface.id(), ticket);
    }

    pub(super) fn feedbacks_applied(&mut self, surface: &WlSurface, ticket: u64) {
        missed(self.feedbacks.applied(&surface.id(), ticket));
    }

    pub(super) fn feedbacks_outdated(&mut self, surface: &WlSurface) {
        missed(self.feedbacks.outdated(&surface.id()));
    }

    pub(super) fn feedbacks_gone(&mut self, surface: &WlSurface) {
        missed(self.feedbacks.gone(&surface.id()));
    }

    pub(super) fn feedbacks_of_lost_frames(&mut self) {
        missed(self.feedbacks.lost());
    }

    pub fn latest_to_present(&mut self, pictures: &[Picture], onto: &Onto) -> Option<u64> {
        self.feedbacks_of_lost_frames();
        let waiting = pictures.iter().filter_map(|picture| {
            let latest = self.feedbacks.latest_waiting(&picture.surface()?.id())?;
            picture.lies_on(onto).then_some(latest)
        });
        waiting.max()
    }

    pub fn awaits(&mut self, place: PlaceId, shown: Vec<ObjectId>) -> Option<Awaited> {
        self.feedbacks_of_lost_frames();
        let (frame, life) = self.feedbacks.drawn(shown)?;
        Some(Awaited {
            frame,
            place,
            _life: life,
        })
    }

    pub fn presented(&mut self, awaited: Awaited, arrival: Arrival) {
        let output = self.output_of(awaited.place);
        let (at, kind) = arrival.told();
        let [seconds, sequence] = [at.as_secs(), arrival.sequence.unwrap_or(0)];
        for feedback in self.feedbacks.arrived(awaited.frame) {
            tells_output(&feedback, output.as_ref());
            feedback.presented(
                high(seconds),
                low(seconds),
                at.subsec_nanos(),
                arrival.refresh(),
                high(sequence),
                low(sequence),
                kind,
            );
        }
    }
}

fn tells_output(feedback: &WpPresentationFeedback, output: Option<&Output>) {
    if let Some((client, output)) = feedback.client().zip(output) {
        for bound in output.client_outputs(&client) {
            feedback.sync_output(&bound);
        }
    }
}

fn high(number: u64) -> u32 {
    low(number >> 32)
}

fn low(number: u64) -> u32 {
    u32::try_from(number & u64::from(u32::MAX)).unwrap_or(u32::MAX)
}

impl GlobalDispatch<WpPresentation, ()> for Server {
    fn bind(
        state: &mut Server,
        _handle: &DisplayHandle,
        client: &Client,
        resource: New<WpPresentation>,
        (): &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let bound = data_init.init(resource, ());
        bound.clock_id(rustix::time::ClockId::Monotonic as u32);
        state.made(client, Kind::Door);
    }
}

impl Dispatch<WpPresentation, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        _resource: &WpPresentation,
        request: wp_presentation::Request,
        (): &(),
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let wp_presentation::Request::Feedback { surface, callback } = request {
            let feedback = data_init.init(callback, ());
            if state.feedbacks.asks(surface.id(), feedback) > UNANSWERED {
                state.refuse(client, Over::Feedbacks(UNANSWERED));
            }
        }
    }

    fn destroyed(state: &mut Server, client: ClientId, _resource: &WpPresentation, (): &()) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<WpPresentationFeedback, ()> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &WpPresentationFeedback,
        _request: wp_presentation_feedback::Request,
        (): &(),
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: u8 = 1;
    const OTHER: u8 = 2;
    const NOBODY: [&str; 0] = [];

    struct Desk {
        all: Feedbacks<u8, &'static str>,
        ticket: u64,
    }

    impl Desk {
        fn new() -> Desk {
            Desk {
                all: Feedbacks::new(),
                ticket: 0,
            }
        }

        fn commits(&mut self, name: &'static str) -> (Vec<&'static str>, u64) {
            self.all.asks(APP, name);
            let late = self.all.committed(&APP, true);
            self.ticket += 1;
            self.all.sent(&APP, self.ticket);
            (late, self.ticket)
        }

        fn shows(&mut self, name: &'static str) -> Vec<&'static str> {
            let (late, ticket) = self.commits(name);
            assert_eq!(late, NOBODY);
            self.all.applied(&APP, ticket)
        }

        fn is_empty(&self) -> bool {
            self.all.of.is_empty() && self.all.frames.is_empty()
        }
    }

    #[test]
    fn a_picture_that_still_waits_is_not_shown_by_the_frames_before_it() {
        let mut desk = Desk::new();
        assert_eq!(desk.shows("first"), NOBODY);
        let (late, second) = desk.commits("second");
        assert_eq!(late, NOBODY);
        let (frame, _life) = desk.all.drawn([APP]).unwrap();
        assert_eq!(desk.all.arrived(frame), ["first"]);
        assert!(desk.all.drawn([APP]).is_none());
        assert_eq!(desk.all.arrived(frame), NOBODY);
        assert_eq!(desk.all.applied(&APP, second), NOBODY);
        let (frame, _life) = desk.all.drawn([OTHER, APP]).unwrap();
        assert_eq!(desk.all.arrived(frame), ["second"]);
        assert!(desk.is_empty());
    }

    #[test]
    fn a_picture_that_was_skipped_for_a_newer_one_is_late() {
        let mut desk = Desk::new();
        for name in ["first", "second", "third"] {
            assert_eq!(desk.commits(name).0, NOBODY);
        }
        assert_eq!(desk.all.applied(&APP, 2), ["first"]);
        assert_eq!(desk.all.applied(&APP, 3), ["second"]);
        let (frame, _life) = desk.all.drawn([APP]).unwrap();
        assert_eq!(desk.all.arrived(frame), ["third"]);
    }

    #[test]
    fn a_commit_joined_with_the_next_one_is_late_only_when_that_one_replaces_it() {
        let mut feedbacks = Feedbacks::new();
        feedbacks.asks(APP, "first");
        assert_eq!(feedbacks.committed(&APP, true), NOBODY);
        assert_eq!(feedbacks.committed(&APP, false), NOBODY);
        assert_eq!(feedbacks.committed(&APP, true), ["first"]);
        feedbacks.asks(APP, "second");
        assert_eq!(feedbacks.committed(&APP, false), NOBODY);
        assert_eq!(feedbacks.gone(&APP), ["second"]);
    }

    #[test]
    fn a_picture_whose_frame_was_lost_waits_for_the_next_frame_that_shows_it() {
        let mut desk = Desk::new();
        desk.shows("first");
        let (lost, life) = desk.all.drawn([APP]).unwrap();
        assert_eq!(desk.all.lost(), NOBODY);
        drop(life);
        assert_eq!(desk.all.lost(), NOBODY);
        assert_eq!(desk.all.arrived(lost), NOBODY);
        let (frame, _life) = desk.all.drawn([APP]).unwrap();
        assert_ne!(frame, lost);
        assert_eq!(desk.all.arrived(frame), ["first"]);
        assert!(desk.is_empty());
    }

    #[test]
    fn who_waits_for_a_frame_has_a_number_that_grows_with_each_picture_of_any_app() {
        let mut desk = Desk::new();
        let waits = |desk: &Desk| [APP, OTHER].map(|surface| desk.all.latest_waiting(&surface));
        assert_eq!(waits(&desk), [None, None]);
        let (_, ticket) = desk.commits("covered");
        assert_eq!(waits(&desk), [None, None]);
        desk.all.applied(&APP, ticket);
        let [Some(covered), None] = waits(&desk) else {
            panic!("only the app that asked waits");
        };
        assert!(desk.all.drawn([OTHER]).is_none());
        assert_eq!(waits(&desk), [Some(covered), None]);
        desk.all.asks(OTHER, "seen");
        desk.all.committed(&OTHER, true);
        desk.all.sent(&OTHER, 1);
        desk.all.applied(&OTHER, 1);
        assert_eq!(waits(&desk)[0], Some(covered));
        assert!(waits(&desk)[1] > Some(covered));
        let before = waits(&desk);
        let (frame, _life) = desk.all.drawn([OTHER]).unwrap();
        assert_eq!(waits(&desk), before);
        assert_eq!(desk.all.arrived(frame), ["seen"]);
        assert_eq!(waits(&desk), [Some(covered), None]);
        desk.shows("covered again");
        assert!(waits(&desk)[0] > Some(covered));
    }

    #[test]
    fn the_first_of_all_frames_with_a_picture_that_arrives_presents_it() {
        for quick in [0, 1] {
            let mut desk = Desk::new();
            desk.shows("first");
            let on_two = [(), ()].map(|()| desk.all.drawn([APP, APP]).unwrap());
            assert_ne!(on_two[0].0, on_two[1].0);
            assert_eq!(desk.shows("second"), NOBODY);
            assert_eq!(desk.all.arrived(on_two[quick].0), ["first"]);
            assert_eq!(desk.all.arrived(on_two[1 - quick].0), NOBODY);
            drop(on_two);
            assert_eq!(desk.all.lost(), NOBODY);
        }
    }

    #[test]
    fn a_picture_that_two_frames_hold_is_late_only_once_both_were_lost() {
        for (first, second_arrives) in [(0, true), (1, true), (0, false), (1, false)] {
            let mut desk = Desk::new();
            desk.shows("first");
            let mut on_two = [(), ()].map(|()| desk.all.drawn([APP]));
            assert_eq!(desk.shows("second"), NOBODY);
            drop(on_two[first].take());
            assert_eq!(desk.all.lost(), NOBODY);
            let (frame, life) = desk.all.drawn([APP]).unwrap();
            assert_eq!(desk.all.arrived(frame), ["second"]);
            drop(life);
            let (frame, life) = on_two[1 - first].take().unwrap();
            if second_arrives {
                assert_eq!(desk.all.arrived(frame), ["first"]);
            }
            drop(life);
            let late: &[&str] = if second_arrives { &[] } else { &["first"] };
            assert_eq!(desk.all.lost(), late);
            assert!(desk.is_empty());
        }
    }

    #[test]
    fn what_a_surface_committed_before_it_lost_its_role_is_late_unless_a_frame_brings_it() {
        for arrives in [true, false] {
            let mut desk = Desk::new();
            desk.shows("drawn");
            let (frame, life) = desk.all.drawn([APP]).unwrap();
            let (late, _) = desk.commits("queued");
            assert_eq!(late, NOBODY);
            desk.all.asks(APP, "joined");
            assert_eq!(desk.all.committed(&APP, true), NOBODY);
            desk.all.asks(APP, "asked");
            assert_eq!(desk.all.outdated(&APP), ["queued", "joined"]);
            assert_eq!(desk.all.applied(&APP, 2), NOBODY);
            assert!(desk.all.drawn([APP]).is_none());
            if arrives {
                assert_eq!(desk.all.arrived(frame), ["drawn"]);
            }
            drop(life);
            let late: &[&str] = if arrives { &[] } else { &["drawn"] };
            assert_eq!(desk.all.lost(), late);
            assert_eq!(desk.all.committed(&APP, true), NOBODY);
            desk.all.sent(&APP, 3);
            assert_eq!(desk.all.applied(&APP, 3), NOBODY);
            let (frame, _life) = desk.all.drawn([APP]).unwrap();
            assert_eq!(desk.all.arrived(frame), ["asked"]);
        }
        let mut desk = Desk::new();
        desk.shows("applied");
        assert_eq!(desk.all.outdated(&APP), ["applied"]);
        assert!(desk.is_empty());
    }

    #[test]
    fn a_picture_that_a_newer_one_replaced_while_its_frame_was_on_its_way_hears_what_became_of_it()
    {
        for arrives in [true, false] {
            let mut desk = Desk::new();
            desk.shows("first");
            let (frame, life) = desk.all.drawn([APP]).unwrap();
            assert_eq!(desk.shows("second"), NOBODY);
            if arrives {
                assert_eq!(desk.all.arrived(frame), ["first"]);
            }
            drop(life);
            let late: &[&str] = if arrives { &[] } else { &["first"] };
            assert_eq!(desk.all.lost(), late);
            let (frame, _life) = desk.all.drawn([APP]).unwrap();
            assert_eq!(desk.all.arrived(frame), ["second"]);
        }
    }

    #[test]
    fn a_surface_that_goes_while_its_frame_is_on_its_way_is_told_at_once_and_only_once() {
        let mut desk = Desk::new();
        desk.shows("first");
        desk.all.asks(OTHER, "beside");
        desk.all.committed(&OTHER, true);
        desk.all.sent(&OTHER, 9);
        desk.all.applied(&OTHER, 9);
        let (frame, life) = desk.all.drawn([APP, OTHER]).unwrap();
        assert_eq!(desk.all.gone(&APP), ["first"]);
        assert_eq!(desk.all.arrived(frame), ["beside"]);
        drop(life);
        assert_eq!(desk.all.lost(), NOBODY);
        assert!(desk.is_empty());
    }

    #[test]
    fn what_was_asked_counts_until_it_is_answered() {
        let mut desk = Desk::new();
        for count in 1..=5 {
            assert_eq!(desk.all.asks(APP, "first"), count);
        }
        desk.all.committed(&APP, true);
        desk.all.sent(&APP, 1);
        assert_eq!(desk.all.asks(APP, "second"), 6);
        desk.all.applied(&APP, 1);
        let (frame, _life) = desk.all.drawn([APP]).unwrap();
        assert_eq!(desk.all.asks(APP, "second"), 7);
        assert_eq!(desk.all.arrived(frame), ["first"; 5]);
        assert_eq!(desk.all.asks(APP, "second"), 3);
    }

    #[test]
    fn the_count_of_refreshes_goes_on_when_the_kernel_s_number_starts_over() {
        let mut last = 0;
        let mut counts = |sequence| {
            last = counted_on(last, sequence);
            last
        };
        assert_eq!(counts(4_000_000_000), 4_000_000_000);
        assert_eq!(counts(u32::MAX), TURN - 1);
        assert_eq!(counts(0), TURN);
        assert_eq!(counts(5), TURN + 5);
        assert_eq!(counts(1_000), TURN + 1_000);
        assert_eq!(counts(3), TURN + 3);
        assert_eq!((high(TURN + 3), low(TURN + 3)), (1, 3));
    }

    #[test]
    fn how_long_a_refresh_takes_is_told_in_nanoseconds_or_not_at_all() {
        let arrival = |refresh_mhz| Arrival {
            at: None,
            sequence: None,
            refresh_mhz,
        };
        assert_eq!(arrival(59_940).refresh(), 16_683_350);
        assert_eq!(arrival(0).refresh(), 0);
        assert_eq!(arrival(-1).refresh(), 0);
        let (at, kind) = arrival(60_000).told();
        assert!(at > Duration::ZERO);
        assert!(!kind.contains(wp_presentation_feedback::Kind::HwClock));
    }
}
