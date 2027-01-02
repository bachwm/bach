use std::collections::{BTreeMap, VecDeque};

use bach_model::TRIAL_MS;

mod cards;
mod main_screen;
mod profiles;
mod saving;
mod tablets;

use super::super::{Directory, Facts, Port};
use super::*;
use bach_model::GRACE;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Look(Request),
    Reset,
    Light(u32, u32, (u32, u32)),
    Off(u32),
    Drain,
    LetSleep,
}

type Lit = (u32, u32, (u32, u32));
type Room = (u32, (u32, u32), (u32, u32));

#[derive(Default)]
struct Fake {
    calls: Vec<Call>,
    of: Vec<(CardId, Call)>,
    lent: Vec<CardId>,
    stubborn: Vec<CardId>,
    sockets: Vec<(Socket, u64)>,
    sockets_that_copy: Vec<(Socket, u64)>,
    notes: Vec<String>,
    remarks: Vec<String>,
    told: Vec<String>,
    turns: Vec<(u32, Turn)>,
    flips: Vec<u32>,
    flips_when_lit: Vec<Vec<u32>>,
    copies: Vec<(u32, u64, u32, u32)>,
    copies_told: usize,
    copies_when_lit: Vec<Vec<(u32, u64, u32, u32)>>,
    turns_when_lit: Vec<Vec<(u32, Turn)>>,
    resets_until: Vec<Until>,
    slowly_dark: bool,
    placed: Vec<(u32, u64)>,
    desktops: Vec<Vec<(u64, i32, i32, u32)>>,
    remembered: Vec<Vec<Arrangement>>,
    for_the_login: Vec<String>,
    kept: Vec<Vec<(String, Setting)>>,
    kept_all: Vec<Kept>,
    kept_within: Vec<BTreeMap<String, Vec<(String, Setting)>>>,
    lit_as: Vec<(u32, Option<u64>)>,
    asleep_total: Option<Duration>,
    drains: VecDeque<bool>,
    refusals: VecDeque<Call>,
    too_much: Vec<(u32, u32)>,
    room_at: Option<Room>,
    untestable: Option<String>,
    asked_about: Vec<(Lit, Lit)>,
    clock: Option<Instant>,
    creep: Duration,
    crept: std::cell::Cell<u32>,
    takes: Duration,
    disowned: bool,
    asked: usize,
    blocked: Vec<u32>,
    busy: usize,
    turned_away: Vec<Request>,
    late: Vec<CardId>,
    mute: Vec<CardId>,
    orders: Vec<(CardId, Order<(u32, u32)>)>,
}

impl Fake {
    fn refuse(&mut self, call: Call) {
        self.refusals.push_back(call);
    }

    fn done(&mut self, card: CardId, call: Call) -> Result<(), String> {
        self.clock = self.clock.map(|clock| clock + self.takes);
        let refused = self.refusals.front() == Some(&call);
        if refused {
            self.refusals.pop_front();
        }
        self.of.push((card, call.clone()));
        self.calls.push(call.clone());
        let refused = refused || (call == Call::Reset && self.stubborn.contains(&card));
        if refused {
            Err(format!("{call:?} was refused"))
        } else {
            Ok(())
        }
    }

    fn looks(&self) -> Vec<Request> {
        self.calls
            .iter()
            .filter_map(|call| match call {
                Call::Look(request) => Some(request.clone()),
                _ => None,
            })
            .collect()
    }

    fn changes(&self) -> Vec<Call> {
        self.calls
            .iter()
            .filter(|call| !matches!(call, Call::Look(_) | Call::Drain))
            .cloned()
            .collect()
    }
}

impl Display for Fake {
    type Mode = (u32, u32);

    fn describe(mode: &Self::Mode) -> Mode {
        Mode {
            width: mode.0,
            height: mode.1,
            refresh_mhz: 60_000,
        }
    }

    fn look(&mut self, request: Request) -> bool {
        if self.busy > 0 {
            self.busy -= 1;
            self.turned_away.push(request);
            return false;
        }
        self.of.push((request.card, Call::Look(request.clone())));
        self.calls.push(Call::Look(request));
        true
    }

    fn answers_later(&self, card: CardId) -> bool {
        self.late.contains(&card)
    }

    fn can_darken(&self, card: CardId) -> bool {
        !self.mute.contains(&card)
    }

    fn order(&mut self, card: CardId, order: Order<Self::Mode>) {
        self.orders.push((card, order));
    }

    fn owned(&mut self, card: CardId) -> bool {
        self.asked += 1;
        !self.disowned && !self.lent.contains(&card)
    }

    fn reset(&mut self, card: CardId, until: Until) -> Result<Dark, String> {
        self.resets_until.push(until);
        self.done(card, Call::Reset)?;
        Ok(if self.slowly_dark && until == Until::Asked {
            Dark::Later
        } else {
            Dark::Now
        })
    }

    fn light(
        &mut self,
        card: CardId,
        connector: ConnectorId,
        crtc: CrtcId,
        mode: &Self::Mode,
    ) -> Result<(), Unlit> {
        let place = self
            .placed
            .iter()
            .find(|(id, _)| *id == connector.0)
            .map(|(_, place)| *place);
        self.lit_as.push((connector.0, place));
        self.turns_when_lit.push(self.turns.clone());
        self.flips_when_lit.push(self.flips.clone());
        self.copies_when_lit.push(self.copies.clone());
        self.done(card, Call::Light(connector.0, crtc.0, *mode))?;
        if self.too_much.contains(mode) {
            return Err(Unlit::Refused("it does not fit".to_string()));
        }
        if let Some((giver, lower, higher)) = self.room_at
            && (giver, lower) == (connector.0, *mode)
        {
            self.too_much = vec![higher];
        }
        Ok(())
    }

    fn fits_beside(
        &mut self,
        _: CardId,
        new: (ConnectorId, CrtcId, &Self::Mode),
        lowered: (ConnectorId, CrtcId, &Self::Mode),
    ) -> Result<(), Unlit> {
        self.asked_about.push((
            (new.0.0, new.1.0, *new.2),
            (lowered.0.0, lowered.1.0, *lowered.2),
        ));
        if let Some(why) = &self.untestable {
            return Err(Unlit::Failed(why.clone()));
        }
        if self
            .room_at
            .is_some_and(|(giver, lower, _)| (giver, lower) == (lowered.0.0, *lowered.2))
        {
            Ok(())
        } else {
            Err(Unlit::Refused("it does not fit beside it".to_string()))
        }
    }

    fn switch_off(&mut self, card: CardId, crtc: CrtcId) -> Result<(), String> {
        self.done(card, Call::Off(crtc.0))
    }

    fn drain(&mut self, _: CardId) -> bool {
        self.calls.push(Call::Drain);
        self.drains.pop_front().unwrap_or(true)
    }

    fn blocked(&self, _: CardId) -> Vec<u32> {
        self.blocked.clone()
    }

    fn let_sleep(&mut self) {
        self.calls.push(Call::LetSleep);
    }

    fn asleep_total(&mut self) -> Option<Duration> {
        self.asleep_total
    }

    fn placed(&mut self, places: &[(Socket, PlaceId)]) {
        self.sockets = places.iter().map(|(at, place)| (*at, place.0)).collect();
        self.placed = places
            .iter()
            .map(|(socket, place)| (socket.connector.0, place.0))
            .collect();
    }

    fn turned(&mut self, turns: &[(Socket, Turn)]) {
        self.turns = turns
            .iter()
            .map(|(socket, turn)| (socket.connector.0, *turn))
            .collect();
    }

    fn flipped(&mut self, flips: &[Socket]) {
        self.flips = flips.iter().map(|socket| socket.connector.0).collect();
    }

    fn mirrored(&mut self, copies: &[(Socket, Copied)]) {
        self.copies_told += 1;
        self.sockets_that_copy = copies
            .iter()
            .map(|(at, copied)| (*at, copied.place.0))
            .collect();
        self.copies = copies
            .iter()
            .map(|(socket, copied)| {
                let Size { width, height } = copied.picture;
                (socket.connector.0, copied.place.0, width, height)
            })
            .collect();
    }

    fn arranged(&mut self, spots: &[Spot]) {
        self.desktops.push(
            spots
                .iter()
                .map(|spot| (spot.place.0, spot.at.x, spot.at.y, spot.size.width))
                .collect(),
        );
    }

    fn remember(&mut self, known: &[Arrangement]) {
        self.remembered.push(known.to_vec());
    }

    fn for_the_login(&mut self, monitors: &str) {
        self.for_the_login.push(monitors.to_string());
    }

    fn changes_kept(&mut self, kept: &Kept) {
        self.kept.push(kept.without.clone());
        self.kept_all.push(kept.clone());
        self.kept_within.push(kept.within.clone());
    }

    fn remark(&mut self, message: &str) {
        self.remarks.push(message.to_string());
    }

    fn note(&mut self, message: &str) {
        self.notes.push(message.to_string());
    }

    fn tell(&mut self, message: &str) {
        self.told.push(message.to_string());
    }

    fn now(&self) -> Instant {
        let crept = self.crept.get();
        self.crept.set(crept + 1);
        self.clock.unwrap_or_else(Instant::now) + self.creep * crept
    }
}

const ONE: CardId = CardId(1);
const FULL_HD: (u32, u32) = (1920, 1080);
const HD: (u32, u32) = (1280, 720);

struct Bench {
    driver: Driver<Fake>,
    fake: Fake,
    start: Instant,
    edids: BTreeMap<u32, Vec<u8>>,
    sizes: BTreeMap<u32, (u32, u32)>,
    paths: BTreeMap<u32, String>,
    more: BTreeMap<u32, Vec<(u32, u32)>>,
    bare: Vec<u32>,
    kinds: BTreeMap<u32, u32>,
    pipes: BTreeMap<u32, Vec<u32>>,
    card: &'static str,
    seen: Option<Seen>,
}

type Seen = (Vec<u32>, Vec<(u32, Option<(u32, u32)>)>);

impl Bench {
    fn new() -> Bench {
        Bench::under(Grace::Usual, Vec::new())
    }

    fn remembering(layouts: Vec<Arrangement>, ports: &[(u32, Option<(u32, u32)>)]) -> Bench {
        let mut bench = Bench::with(GRACE, layouts);
        bench.settle();
        let request = bench.last_look();
        bench.answer(&request, ports);
        bench.settle();
        bench
    }

    fn with(grace: u64, layouts: Vec<Arrangement>) -> Bench {
        Bench::under(Grace::Set(grace), layouts)
    }

    fn under(grace: Grace, layouts: Vec<Arrangement>) -> Bench {
        let start = Instant::now();
        Bench {
            driver: Driver::new(Config::default(), &[ONE], grace, layouts, start),
            fake: Fake {
                clock: Some(start),
                ..Fake::default()
            },
            start,
            edids: BTreeMap::new(),
            sizes: BTreeMap::new(),
            paths: BTreeMap::new(),
            more: BTreeMap::new(),
            bare: Vec::new(),
            kinds: BTreeMap::new(),
            pipes: BTreeMap::new(),
            card: "pci-0000:00:02.0",
            seen: None,
        }
    }

    fn now(&self) -> Instant {
        self.fake.now()
    }

    fn later(&mut self, millis: u64) {
        self.fake.clock = Some(self.now() + Duration::from_millis(millis));
    }

    fn at(&mut self, millis: u64) {
        self.fake.clock = Some(self.start + Duration::from_millis(millis));
    }

    fn turn(&mut self) -> Option<Instant> {
        self.driver.turn(&mut self.fake)
    }

    fn settle(&mut self) {
        for _ in 0..50 {
            if !self.driver.due(self.now()) {
                return;
            }
            self.turn();
        }
        panic!("the driver never came to rest");
    }

    fn answer(&mut self, request: &Request, ports: &[(u32, Option<(u32, u32)>)]) {
        self.answer_with(request, &[40, 41], ports);
    }

    fn answer_with(
        &mut self,
        request: &Request,
        crtcs: &[u32],
        ports: &[(u32, Option<(u32, u32)>)],
    ) {
        self.seen = Some((crtcs.to_vec(), ports.to_vec()));
        let picture = Picture {
            card: self.card.to_string(),
            crtcs: crtcs.to_vec(),
            ports: ports
                .iter()
                .map(|(id, mode)| Port {
                    id: *id,
                    crtcs: self.pipes.get(id).cloned().unwrap_or(crtcs.to_vec()),
                    modes: mode.map(|mode| {
                        if self.bare.contains(id) {
                            return Vec::new();
                        }
                        let more = self.more.get(id).cloned().unwrap_or_default();
                        [vec![mode], more].concat()
                    }),
                    facts: Facts {
                        kind: self.kinds.get(id).copied().unwrap_or(11),
                        number: *id,
                        edid: self.edids.get(id).cloned(),
                        path: self.paths.get(id).cloned(),
                        millimetres: self.sizes.get(id).copied(),
                    },
                    broken_link: false,
                })
                .collect(),
        };
        let answer = Answer {
            card: ONE,
            scan: request.scan,
            asked: request.asked,
            probed_all: request.probe_all,
            picture: Ok(picture),
        };
        let now = self.now();
        self.driver.scanned(&mut self.fake, answer, now);
    }

    fn last_look(&self) -> Request {
        self.fake.looks().last().unwrap().clone()
    }

    fn looked(&mut self) {
        for _ in 0..5 {
            if !self.driver.cards[0].model.scanning() {
                return;
            }
            let Some((crtcs, ports)) = self.seen.clone() else {
                return;
            };
            let request = self.last_look();
            self.answer_with(&request, &crtcs, &ports);
            self.settle();
        }
        panic!("the driver never stopped looking");
    }

    fn lit(ports: &[(u32, Option<(u32, u32)>)]) -> Bench {
        Bench::lit_under(Grace::Usual, ports)
    }

    fn lit_with_grace(grace: u64, ports: &[(u32, Option<(u32, u32)>)]) -> Bench {
        Bench::lit_under(Grace::Set(grace), ports)
    }

    fn lit_under(grace: Grace, ports: &[(u32, Option<(u32, u32)>)]) -> Bench {
        let mut bench = Bench::under(grace, Vec::new());
        bench.settle();
        let request = bench.last_look();
        bench.answer(&request, ports);
        bench.settle();
        bench
    }
}

#[test]
fn the_black_box_hears_every_event_command_and_a_checkpoint() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::new();
    bench.driver.keep(journal);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.later(10);
    bench.driver.hotplug(ONE, bench.now());
    let reading = memory.settle(9);
    let kinds = |kind: &str| -> Vec<String> {
        reading
            .records
            .iter()
            .filter(|record| record.kind == kind)
            .map(|record| record.text.clone())
            .collect()
    };
    let commands = kinds("command");
    assert!(
        commands.iter().any(|c| c.starts_with("Reset")),
        "{commands:?}"
    );
    assert!(
        commands.iter().any(|c| c.starts_with("Scan")),
        "{commands:?}"
    );
    assert!(
        commands.iter().any(|c| c.starts_with("Enable")),
        "{commands:?}"
    );
    let events = kinds("event");
    assert!(events.iter().any(|e| e.starts_with("Reset")), "{events:?}");
    assert!(
        events.iter().any(|e| e.starts_with("Scanned")),
        "{events:?}"
    );
    assert!(
        events.iter().any(|e| e.starts_with("Completed")),
        "{events:?}"
    );
    assert_eq!(events.last().map(String::as_str), Some("Hotplug"));
    assert_eq!(kinds("model").len(), 1);
    assert!(kinds("model")[0].starts_with("Model"));
    let seqs: Vec<u64> = reading.records.iter().map(|record| record.seq).collect();
    assert!(
        seqs.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "{seqs:?}"
    );
}

fn quiet_looks(bench: &mut Bench, count: usize) {
    for _ in 0..count {
        bench.later(5_001);
        bench.settle();
        assert!(bench.driver.cards[0].model.scanning());
        bench.looked();
    }
}

#[test]
fn hours_with_nothing_new_leave_the_black_box_small() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, None)]);
    quiet_looks(&mut bench, 20);
    bench.driver.keep(journal.clone());
    let mut looks = 0;
    for _ in 0..720 {
        bench.later(5_000);
        let now = bench.now();
        bench.driver.tick(&mut bench.fake, now);
        bench.settle();
        if bench.driver.cards[0].model.scanning() {
            looks += 1;
            bench.looked();
        }
    }
    bench.driver.hotplug(ONE, bench.now());
    journal.record("end", "");
    let reading = memory.until("end");
    let kinds = |kind: &str| {
        let of_kind = |record: &&crate::blackbox::Record| record.kind == kind;
        reading.records.iter().filter(of_kind).collect::<Vec<_>>()
    };
    assert!(looks >= 600, "{looks}");
    assert_eq!(kinds("model").len(), 2);
    let events = kinds("event");
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(events[0].text.starts_with("Scanned"));
    assert_eq!(events[1].text, "Hotplug");
    let quiet = kinds("quiet");
    assert!((60..=73).contains(&quiet.len()), "{}", quiet.len());
    let counted: usize = quiet
        .iter()
        .map(|record| {
            let count = record.text.split(' ').next().unwrap();
            count.parse::<usize>().unwrap()
        })
        .sum();
    assert_eq!(counted, looks - 1);
    assert!(quiet.last().unwrap().seq < events[1].seq);
}

#[test]
fn looks_not_told_yet_are_told_when_bach_stops() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    quiet_looks(&mut bench, 20);
    bench.driver.keep(journal);
    quiet_looks(&mut bench, 3);
    bench.driver.stop();
    let reading = memory.until("quiet");
    assert!(
        reading
            .records
            .last()
            .unwrap()
            .text
            .starts_with("2 looks at the monitors found nothing new")
    );
}

#[test]
fn startup_resets_looks_everywhere_and_lights_what_it_finds() {
    let bench = Bench::lit(&[(7, Some(FULL_HD)), (8, None)]);
    assert!(bench.fake.looks()[0].probe_all);
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_burst_of_notices_makes_one_reconcile_on_the_next_turn() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let before = bench.fake.calls.len();
    bench.later(10);
    bench.driver.hotplug(ONE, bench.now());
    bench.driver.hotplug(ONE, bench.now());
    bench.driver.hotplug(ONE, bench.now());
    assert_eq!(bench.fake.calls.len(), before);
    assert!(bench.driver.due(bench.now()));
    bench.turn();
    assert_eq!(bench.fake.calls.len(), before + 1);
    assert!(matches!(bench.fake.calls.last(), Some(Call::Look(r)) if r.probe_all));
    assert!(!bench.driver.due(bench.now()));
}

#[test]
fn each_turn_carries_out_at_most_one_change_and_asks_for_the_next_turn() {
    let mut bench = Bench::new();
    let first = bench.turn();
    assert_eq!(first, Some(bench.now()));
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(bench.fake.changes().len(), 1);
    bench.turn();
    assert_eq!(bench.fake.changes().len(), 2);
    assert!(bench.driver.due(bench.now()));
    bench.turn();
    assert_eq!(bench.fake.changes().len(), 3);
}

#[test]
fn nothing_is_due_until_the_models_next_deadline() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    let wake = bench.turn();
    let rescan = bench.start + Duration::from_millis(Config::default().rescan_every);
    assert_eq!(wake, Some(rescan));
    assert!(!bench.driver.due(bench.now()));
    bench.at(Config::default().rescan_every);
    assert!(bench.driver.due(bench.now()));
    bench.turn();
    assert!(!bench.last_look().probe_all);
}

#[test]
fn an_answer_to_a_scan_that_timed_out_changes_nothing() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let late = bench.last_look();
    bench.later(Config::default().scan_timeout + 1);
    bench.settle();
    let current = bench.last_look();
    assert_ne!(late.scan, current.scan);
    assert!(current.probe_all);

    let directory = bench.driver.cards[0].directory.clone();
    let probing = bench.driver.cards[0].probing;
    bench.answer(&late, &[(7, Some(HD))]);
    assert!(bench.driver.cards[0].directory == directory);
    assert_eq!(bench.driver.cards[0].probing, probing);
    assert!(bench.driver.cards[0].probing.owed());
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );

    bench.answer(&current, &[(7, Some(FULL_HD))]);
    assert!(!bench.driver.cards[0].probing.owed());
}

#[test]
fn an_answer_from_before_a_vt_switch_changes_nothing() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let before = bench.last_look();
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();

    let directory = bench.driver.cards[0].directory.clone();
    let probing = bench.driver.cards[0].probing;
    bench.answer(&before, &[(7, Some(HD)), (8, Some(HD))]);
    assert!(bench.driver.cards[0].directory == directory);
    assert_eq!(bench.driver.cards[0].probing, probing);

    bench.later(50);
    let now = bench.now();
    bench.driver.resumed(&mut bench.fake, now);
    bench.answer(&before, &[(7, Some(HD)), (8, Some(HD))]);
    assert!(bench.driver.cards[0].directory == directory);
    bench.settle();
    let after = bench.last_look();
    assert_ne!(after.scan, before.scan);
    assert!(after.probe_all);
}

#[test]
fn a_look_that_failed_stays_owed_and_the_next_one_asks_everywhere_again() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let failed = bench.last_look();
    assert!(failed.probe_all);
    let answer = Answer {
        card: ONE,
        scan: failed.scan,
        asked: failed.asked,
        probed_all: true,
        picture: Err("connector 7 cannot be read".to_string()),
    };
    let now = bench.now();
    bench.driver.scanned(&mut bench.fake, answer, now);
    assert_eq!(bench.fake.notes, vec!["connector 7 cannot be read"]);
    assert!(bench.driver.cards[0].probing.owed());
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );

    bench.later(Config::default().scan_timeout + 1);
    bench.settle();
    let retry = bench.last_look();
    assert_ne!(retry.scan, failed.scan);
    assert!(retry.probe_all);
}

fn first_light_after(calls: &[Call], from: usize) -> Option<usize> {
    calls
        .iter()
        .enumerate()
        .skip(from)
        .find(|(_, call)| matches!(call, Call::Light(..)))
        .map(|(index, _)| index)
}

#[test]
fn a_crtc_is_not_reused_while_its_old_frames_may_still_arrive() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40], &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
    bench.fake.calls.clear();

    bench.later(10);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.fake.drains.push_back(false);
    bench.answer_with(&request, &[40], &[(7, None), (8, Some(HD))]);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Off(40)]);
    assert!(bench.driver.cards[0].undrained);
    let failed_drain = bench.fake.calls.len();

    bench.later(Config::default().first_backoff);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Off(40), Call::Off(40), Call::Light(8, 40, HD)]
    );
    assert!(!bench.driver.cards[0].undrained);
    let light = first_light_after(&bench.fake.calls, failed_drain).unwrap();
    assert!(bench.fake.calls[failed_drain..light].contains(&Call::Drain));
}

#[test]
fn no_screen_is_lit_anywhere_while_old_frames_cannot_be_told_apart() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    bench.later(10);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.fake.drains.push_back(false);
    bench.answer(&request, &[(7, None)]);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Off(40)]);
    assert!(bench.driver.cards[0].undrained);

    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.fake.drains.push_back(false);
    bench.answer(&request, &[(7, None), (8, Some(HD))]);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Off(40)]);
    assert!(bench.driver.cards[0].undrained);
    let still_unknown = bench.fake.calls.len();

    bench.later(Config::default().first_backoff);
    bench.settle();
    assert!(!bench.driver.cards[0].undrained);
    let light = first_light_after(&bench.fake.calls, still_unknown).unwrap();
    assert!(bench.fake.calls[still_unknown..light].contains(&Call::Drain));
}

#[test]
fn a_look_for_monitors_waits_for_the_change_of_the_same_turn() {
    let mut bench = Bench::new();
    bench.turn();
    let first = bench.last_look();
    let at = |bench: &Bench, call: Call| bench.fake.calls.iter().position(|made| *made == call);
    let reset = at(&bench, Call::Reset);
    assert!(reset.is_some());
    assert!(reset < at(&bench, Call::Look(first.clone())));
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.answer(&first, &[(7, Some(FULL_HD))]);
    bench.turn();
    let second = bench.last_look();
    assert!(second != first);
    let lit = at(&bench, Call::Light(7, 40, FULL_HD));
    assert!(lit.is_some());
    assert!(lit < at(&bench, Call::Look(second)));
}

#[test]
fn a_reset_is_not_done_until_the_old_frames_are_read() {
    let mut bench = Bench::new();
    bench.fake.drains.push_back(false);
    bench.turn();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    bench.later(Config::default().first_backoff);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
}

#[test]
fn a_failure_is_dropped_when_the_seat_is_lost_right_after_it() {
    let mut bench = Bench::new();
    bench.fake.refuse(Call::Reset);
    bench.turn();
    bench.later(300);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert!(bench.fake.notes.is_empty());
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.later(5_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_failure_is_reported_when_no_seat_loss_explains_it_in_time() {
    let mut bench = Bench::new();
    bench.fake.refuse(Call::Reset);
    bench.turn();
    bench.later(1_200);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    assert_eq!(bench.fake.notes.len(), 1);

    let mut ticking = Bench::new();
    ticking.fake.refuse(Call::Reset);
    ticking.turn();
    ticking.later(1_000);
    let now = ticking.now();
    ticking.driver.tick(&mut ticking.fake, now);
    assert_eq!(ticking.fake.notes.len(), 1);

    let mut ending = Bench::new();
    ending.fake.refuse(Call::Reset);
    ending.turn();
    ending.driver.finish(&mut ending.fake);
    assert_eq!(ending.fake.notes.len(), 1);
}

#[test]
fn nothing_is_sent_while_the_session_is_switched_away() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    let before = bench.fake.calls.len();
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    bench.later(60_000);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);

    let now = bench.now();
    bench.driver.resumed(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));
    assert!(bench.last_look().probe_all);
}

#[test]
fn a_display_given_back_is_not_believed_while_the_kernel_says_it_is_not_ours() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    let before = bench.fake.calls.len();
    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    bench.later(60_000);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);
    assert!(!bench.driver.draws(ONE));
    assert!(bench.fake.notes.is_empty());
    assert_eq!(bench.fake.remarks.len(), 1);

    bench.fake.disowned = false;
    let now = bench.now();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));
    assert!(bench.last_look().probe_all);
    assert_eq!(bench.fake.remarks.len(), 1);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_display_the_kernel_grants_a_moment_after_the_seat_s_word_is_taken_back() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    let before = bench.fake.calls.len();
    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 1);

    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 2);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);

    bench.fake.disowned = false;
    bench.later(99);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    bench.later(1);
    let now = bench.now();
    assert!(bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 3);
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));
    assert!(bench.last_look().probe_all);

    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 3);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn the_kernel_is_asked_again_only_for_a_short_while() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    let before = bench.fake.calls.len();
    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    for _ in 0..500 {
        bench.later(16);
        let now = bench.now();
        assert!(!bench.driver.confirmed(&mut bench.fake, now));
    }
    assert!(bench.fake.asked <= 20, "asked {} times", bench.fake.asked);
    assert_eq!(bench.fake.remarks.len(), 2);

    bench.fake.disowned = false;
    let asked = bench.fake.asked;
    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, asked);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);

    let now = bench.now();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn the_kernel_is_asked_one_last_time_when_the_short_while_is_over() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    bench.later(1_950);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 2);

    bench.fake.disowned = false;
    bench.later(50);
    let now = bench.now();
    assert!(bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 3);
    assert_eq!(bench.fake.remarks.len(), 1);
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));

    let mut late = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = late.now();
    late.driver.paused(&mut late.fake, now);
    late.fake.disowned = true;
    assert!(!late.driver.resumed(&mut late.fake, now));
    late.later(60_000);
    let now = late.now();
    assert!(!late.driver.confirmed(&mut late.fake, now));
    assert_eq!(late.fake.asked, 2);
    assert_eq!(late.fake.remarks.len(), 2);
    late.fake.disowned = false;
    late.later(100);
    let now = late.now();
    assert!(!late.driver.confirmed(&mut late.fake, now));
    assert_eq!(late.fake.asked, 2);
}

#[test]
fn a_pause_or_a_stop_ends_the_asking() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    let before = bench.fake.calls.len();
    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    bench.driver.paused(&mut bench.fake, now);
    bench.fake.disowned = false;
    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 1);

    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    bench.driver.stop();
    bench.fake.disowned = false;
    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 2);

    bench.fake.disowned = true;
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    bench.fake.disowned = false;
    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    assert_eq!(bench.fake.asked, 3);
    assert_eq!(bench.fake.calls.len(), before);
}

#[test]
fn a_give_back_the_kernel_denies_changes_nothing_while_the_display_is_in_use() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let before = bench.fake.calls.len();
    bench.fake.disowned = true;
    let now = bench.now();
    assert!(!bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);
    assert!(bench.driver.draws(ONE));

    rescan(&mut bench, 1_900, &[(7, Some(FULL_HD))]);
    let before = bench.fake.calls.len();
    bench.later(100);
    let now = bench.now();
    assert!(!bench.driver.confirmed(&mut bench.fake, now));
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);

    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);
    assert!(!bench.driver.draws(ONE));
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_second_pause_while_away_changes_nothing() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    let before = bench.fake.calls.len();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), before);

    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_mode_the_monitor_no_longer_offers_is_not_lit() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.driver.cards[0].directory = Directory::default();
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    bench.later(1_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.fake.notes.len(), 1);
}

#[test]
fn a_failed_change_backs_off_from_the_moment_it_returned() {
    let mut bench = Bench::new();
    bench.fake.refuse(Call::Reset);
    bench.fake.takes = Duration::from_millis(300);
    let next = bench.turn();
    assert_eq!(bench.now(), bench.start + Duration::from_millis(300));
    assert_eq!(next, Some(bench.now()));
    bench.fake.takes = Duration::ZERO;
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    let retry = bench.start + Duration::from_millis(300 + Config::default().first_backoff);
    assert_eq!(bench.driver.wake(), Some(retry));

    bench.at(399);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    bench.at(400);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset, Call::Reset]);
}

fn offering(modes: &[(u32, u32)]) -> Bench {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    let picture = Picture {
        card: bench.card.to_string(),
        crtcs: vec![40, 41],
        ports: vec![Port {
            id: 7,
            crtcs: vec![40, 41],
            modes: Some(modes.to_vec()),
            facts: Facts {
                kind: 11,
                number: 7,
                edid: None,
                path: None,
                millimetres: None,
            },
            broken_link: false,
        }],
    };
    let answer = Answer {
        card: ONE,
        scan: request.scan,
        asked: request.asked,
        probed_all: request.probe_all,
        picture: Ok(picture),
    };
    let now = bench.now();
    bench.driver.scanned(&mut bench.fake, answer, now);
    bench
}

fn lit_at(monitor: &control::MonitorStatus) -> Option<(u32, u32)> {
    match monitor.showing {
        control::Showing::Lit(mode) => Some((mode.width, mode.height)),
        _ => None,
    }
}

fn broken(bench: &mut Bench) {
    let request = bench.last_look();
    let picture = Picture {
        card: bench.card.to_string(),
        crtcs: vec![40, 41],
        ports: vec![Port {
            id: 7,
            crtcs: vec![40, 41],
            modes: Some(vec![FULL_HD]),
            facts: Facts {
                kind: 11,
                number: 7,
                edid: None,
                path: None,
                millimetres: None,
            },
            broken_link: true,
        }],
    };
    let answer = Answer {
        card: ONE,
        scan: request.scan,
        asked: request.asked,
        probed_all: request.probe_all,
        picture: Ok(picture),
    };
    let now = bench.now();
    bench.driver.scanned(&mut bench.fake, answer, now);
}

#[test]
fn a_screen_whose_link_cannot_be_set_up_again_is_told_as_failing_while_it_keeps_its_mode() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
    bench.fake.refuse(Call::Light(7, 40, FULL_HD));
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    broken(&mut bench);
    bench.settle();
    assert!(
        bench
            .fake
            .changes()
            .iter()
            .filter(|call| **call == Call::Light(7, 40, FULL_HD))
            .count()
            >= 2,
        "{:?}",
        bench.fake.changes()
    );
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&monitors[0]), Some(FULL_HD));
    assert!(monitors[0].failures > 0);
    assert!(
        monitors[0]
            .why
            .as_deref()
            .is_some_and(|why| why.contains("was refused"))
    );
    let text = monitors[0].line().shown();
    assert!(
        text.starts_with(
            "  connector 7: lit at 1920x1080 at 60 Hz; degraded: 1 failed tries; last: "
        ),
        "{text}"
    );
}

#[test]
fn a_screen_is_not_told_as_lit_while_the_session_is_away() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::Away
    );
    bench.later(50);
    let now = bench.now();
    bench.fake.refuse(Call::Reset);
    bench.driver.resumed(&mut bench.fake, now);
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::Unsure
    );
    bench.settle();
    assert!(bench.fake.changes().contains(&Call::Reset));
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::Unsure
    );
    bench.later(Config::default().first_backoff * 4);
    bench.settle();
    bench.looked();
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
}

#[test]
fn a_monitor_with_no_free_crtc_is_told_so() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40], &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    bench.settle();
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(monitors.len(), 2);
    let lit = monitors
        .iter()
        .filter(|monitor| lit_at(monitor).is_some())
        .count();
    assert_eq!(lit, 1, "{monitors:?}");
    assert!(
        monitors
            .iter()
            .any(|monitor| monitor.showing == control::Showing::NoPipe),
        "{monitors:?}"
    );
}

#[test]
fn a_monitor_waiting_for_its_turn_with_a_free_crtc_is_not_told_as_short_of_one() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(
        &request,
        &[40, 41],
        &[(7, Some(FULL_HD)), (8, Some(FULL_HD))],
    );
    let mut seen = Vec::new();
    for _ in 0..10 {
        seen.extend(bench.driver.monitors(|_| None));
        if bench.turn().is_none() && !bench.driver.cards[0].model.scanning() {
            break;
        }
    }
    seen.extend(bench.driver.monitors(|_| None));
    assert!(
        seen.iter()
            .all(|monitor| monitor.showing != control::Showing::NoPipe),
        "{seen:?}"
    );
    assert!(
        bench
            .driver
            .monitors(|_| None)
            .iter()
            .all(|monitor| lit_at(monitor).is_some()),
        "{:?}",
        bench.driver.monitors(|_| None)
    );
}

#[test]
fn a_reason_stays_with_the_monitor_it_was_given_for() {
    let mut bench = offering(&[FULL_HD, HD]);
    bench.fake.too_much = vec![FULL_HD, HD];
    bench.settle();
    assert!(bench.driver.monitors(|_| None)[0].why.is_some());
    bench.fake.too_much = Vec::new();
    let request = bench.last_look();
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.fake.looks().last().cloned().unwrap_or(request);
    bench.answer(&request, &[]);
    bench.settle();
    assert!(bench.driver.monitors(|_| None).is_empty());
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.edids.insert(7, vec![0; 128]);
    bench.answer(&request, &[(7, None)]);
    assert!(
        bench
            .driver
            .monitors(|_| None)
            .iter()
            .all(|monitor| monitor.why.is_none()),
        "{:?}",
        bench.driver.monitors(|_| None)
    );

    let mut card = offering(&[FULL_HD, HD]);
    card.fake.too_much = vec![FULL_HD, HD];
    card.settle();
    assert!(card.driver.monitors(|_| None)[0].why.is_some());
    let now = card.now();
    card.driver.card_replaced(&mut card.fake, ONE, now);
    assert!(card.driver.cards[0].troubles.is_empty());
    card.settle();
    let request = card.last_look();
    card.answer_with(&request, &[], &[(7, Some(FULL_HD))]);
    card.settle();
    assert!(
        card.driver
            .monitors(|_| None)
            .iter()
            .all(|monitor| monitor.why.is_none()),
        "{:?}",
        card.driver.monitors(|_| None)
    );
}

#[test]
fn a_mode_the_display_refuses_is_followed_by_the_next_lower_one_at_once() {
    let mut bench = offering(&[FULL_HD, HD]);
    bench.fake.too_much = vec![FULL_HD];
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![
            Call::Reset,
            Call::Light(7, 40, FULL_HD),
            Call::Light(7, 40, HD)
        ]
    );
    assert_eq!(bench.now(), bench.start);
    let told: Vec<&String> = bench
        .fake
        .remarks
        .iter()
        .filter(|remark| remark.contains("refuses"))
        .collect();
    assert_eq!(told.len(), 1);
    assert!(told[0].contains("1920 by 1080 at 60 Hz"), "{told:?}");
    assert!(told[0].contains("it does not fit"), "{told:?}");
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(monitors.len(), 1);
    assert_eq!(monitors[0].connector, 7);
    assert_eq!(lit_at(&monitors[0]), Some(HD));
    assert_eq!(
        monitors[0].best.map(|mode| (mode.width, mode.height)),
        Some(FULL_HD)
    );
    assert_eq!(monitors[0].why.as_deref(), Some("it does not fit"));
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty(), "{:?}", bench.fake.notes);
}

#[test]
fn a_monitor_that_fits_at_no_mode_leaves_the_lit_screen_alone_while_the_display_cannot_be_asked() {
    const SQUARE: (u32, u32) = (1280, 1024);
    let mut bench = Bench::new();
    bench.more.insert(7, vec![HD]);
    bench.fake.too_much = vec![SQUARE];
    bench.fake.untestable = Some("the card is busy".to_string());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(SQUARE))]);
    bench.settle();
    let lit = vec![
        Call::Reset,
        Call::Light(7, 41, FULL_HD),
        Call::Light(8, 40, SQUARE),
    ];
    assert_eq!(bench.fake.changes(), lit);
    assert_eq!(bench.now(), bench.start);
    bench.later(Config::default().rescan_every - 1);
    bench.settle();
    assert_eq!(bench.fake.changes(), lit);
    bench.later(1);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        [lit, vec![Call::Light(8, 40, SQUARE)]].concat()
    );
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&monitors[0]), Some(FULL_HD));
    assert_eq!(monitors[1].showing, control::Showing::Dark);
    assert_eq!(monitors[1].why.as_deref(), Some("it does not fit"));
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty(), "{:?}", bench.fake.notes);
}

const SQUARE: (u32, u32) = (1280, 1024);

fn short_of_room(set: impl FnOnce(&mut Fake)) -> Bench {
    let mut bench = Bench::new();
    bench.more.insert(7, vec![HD]);
    bench.fake.too_much = vec![SQUARE];
    set(&mut bench.fake);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(SQUARE))]);
    bench.settle();
    bench
}

#[test]
fn a_lit_screen_steps_down_when_the_display_says_the_new_monitor_then_fits() {
    let mut bench = short_of_room(|fake| fake.room_at = Some((7, HD, FULL_HD)));
    assert_eq!(bench.fake.asked_about, vec![((8, 40, SQUARE), (7, 41, HD))]);
    assert_eq!(
        bench.fake.changes(),
        vec![
            Call::Reset,
            Call::Light(7, 41, FULL_HD),
            Call::Light(8, 40, SQUARE),
            Call::Light(7, 41, HD),
            Call::Light(8, 40, SQUARE),
            Call::Light(7, 41, FULL_HD),
        ]
    );
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&monitors[0]), Some(HD));
    assert_eq!(lit_at(&monitors[1]), Some(SQUARE));
    assert_eq!(
        monitors[0].why.as_deref(),
        Some("it stepped down so that connector 8 fits beside it")
    );
    assert_eq!(monitors[1].why, None);
    let said: Vec<&String> = bench
        .fake
        .remarks
        .iter()
        .filter(|remark| remark.contains("stepped down so that"))
        .collect();
    assert_eq!(
        said,
        [
            "ConnectorId(7) now runs 1280x720 at 60 Hz: it stepped down so that ConnectorId(8) fits beside it"
        ]
    );
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty(), "{:?}", bench.fake.notes);
}

#[test]
fn the_reason_a_screen_stepped_down_goes_when_it_runs_its_best_mode_again() {
    let mut bench = short_of_room(|fake| fake.room_at = Some((7, HD, FULL_HD)));
    assert!(bench.driver.monitors(|_| None)[0].why.is_some());
    bench.fake.too_much = Vec::new();
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(monitors.len(), 1);
    assert_eq!(lit_at(&monitors[0]), Some(FULL_HD));
    assert_eq!(monitors[0].why, None);
    assert!(bench.driver.cards[0].gave_way.is_empty());
}

#[test]
fn a_screen_that_stays_low_after_the_new_monitor_is_gone_no_longer_names_it() {
    let mut bench = short_of_room(|fake| fake.room_at = Some((7, HD, FULL_HD)));
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(monitors.len(), 1);
    assert_eq!(lit_at(&monitors[0]), Some(HD));
    assert_eq!(monitors[0].why.as_deref(), Some("it does not fit"));

    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.settle();
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(monitors.len(), 2);
    assert_eq!(lit_at(&monitors[0]), Some(HD));
    assert_eq!(lit_at(&monitors[1]), Some(HD));
    assert_eq!(monitors[0].why.as_deref(), Some("it does not fit"));
}

#[test]
fn a_monitor_no_lit_screen_makes_room_for_is_said_to_have_no_room() {
    let mut bench = short_of_room(|_| {});
    assert_eq!(bench.fake.asked_about, vec![((8, 40, SQUARE), (7, 41, HD))]);
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&monitors[0]), Some(FULL_HD));
    assert_eq!(monitors[0].why, None);
    assert_eq!(monitors[1].showing, control::Showing::NoRoom);
    for _ in 0..3 {
        bench.later(Config::default().rescan_every);
        bench.settle();
    }
    assert_eq!(bench.fake.asked_about.len(), 1);
    assert_eq!(
        bench.driver.monitors(|_| None)[1].showing,
        control::Showing::NoRoom
    );
    assert!(
        !bench.fake.changes().contains(&Call::Light(7, 41, HD)),
        "{:?}",
        bench.fake.changes()
    );
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
    assert!(
        !bench
            .fake
            .remarks
            .iter()
            .any(|remark| remark.contains("cannot tell")),
        "{:?}",
        bench.fake.remarks
    );
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty(), "{:?}", bench.fake.notes);
}

#[test]
fn a_question_the_display_cannot_answer_is_told_once_and_asked_again_later() {
    let mut bench = short_of_room(|fake| fake.untestable = Some("the card is busy".to_string()));
    for _ in 0..3 {
        bench.later(Config::default().rescan_every);
        bench.settle();
    }
    assert!(
        bench.fake.asked_about.len() >= 3,
        "{:?}",
        bench.fake.asked_about
    );
    let told: Vec<&String> = bench
        .fake
        .remarks
        .iter()
        .filter(|remark| remark.contains("cannot tell"))
        .collect();
    assert_eq!(
        told,
        [
            "cannot tell whether ConnectorId(8) would fit if ConnectorId(7) ran a lower mode: the card is busy"
        ]
    );
    bench.fake.untestable = Some("the card is gone".to_string());
    bench.later(Config::default().rescan_every);
    bench.settle();
    let told = bench.fake.remarks.iter();
    assert_eq!(
        told.filter(|remark| remark.contains("cannot tell")).count(),
        2
    );
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
    assert_eq!(
        bench.driver.monitors(|_| None)[1].showing,
        control::Showing::Dark
    );
}

#[test]
fn a_mode_the_monitor_no_longer_offers_cannot_be_asked_about() {
    let mut bench = short_of_room(|_| {});
    let asked = bench.fake.asked_about.len();
    let gone = bach_model::Drive {
        connector: ConnectorId(8),
        crtc: CrtcId(40),
        mode: Mode {
            width: 640,
            height: 480,
            refresh_mhz: 60_000,
        },
    };
    let lowered = bach_model::Drive {
        connector: ConnectorId(7),
        crtc: CrtcId(41),
        mode: Fake::describe(&HD),
    };
    let test = Command::Test {
        command: bach_model::CommandId(1),
        instance: InstanceId(1),
        new: gone,
        lowered,
    };
    let answer = bench.driver.changes_now(&mut bench.fake, ONE, &test);
    assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
    assert_eq!(bench.fake.asked_about.len(), asked);
}

#[test]
fn a_refusal_is_not_a_failure_and_nobody_is_asked_whether_the_display_is_still_ours() {
    let mut bench = offering(&[FULL_HD, HD]);
    bench.fake.too_much = vec![FULL_HD, HD];
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![
            Call::Reset,
            Call::Light(7, 40, FULL_HD),
            Call::Light(7, 40, HD)
        ]
    );
    let monitors = bench.driver.monitors(|_| None);
    assert_eq!(monitors.len(), 1);
    assert_eq!(monitors[0].showing, control::Showing::Dark);
    assert_eq!(monitors[0].why.as_deref(), Some("it does not fit"));
    bench.later(Config::default().first_backoff * 4);
    bench.settle();
    assert_eq!(bench.fake.changes().len(), 3);
    bench.later(3_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty(), "{:?}", bench.fake.notes);
}

#[test]
fn a_screen_that_keeps_failing_is_put_aside_said_so_and_taken_back_once_lit() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = offering(&[FULL_HD]);
    bench.driver.keep(journal);
    let quick = Config::default().quick_retries;
    for _ in 0..=quick {
        bench.fake.refuse(Call::Light(7, 40, FULL_HD));
    }
    for _ in 0..=quick {
        bench.later(Config::default().rescan_every);
        bench.settle();
    }
    let aside = bench.driver.monitors(|_| None);
    assert_eq!(aside[0].showing, control::Showing::PutAside);
    assert_eq!(aside[0].failures, quick + 1);
    bench.later(Config::default().rescan_every);
    bench.settle();
    let lit = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&lit[0]), Some(FULL_HD));
    let reading = memory.counted("quarantine", 2);
    let told: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "quarantine")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].starts_with(&format!(
        "connector 7 is put aside after {} failed tries",
        quick + 1
    )));
    assert!(told[1].ends_with("is no longer put aside"));
}

fn lit_crtc(bench: &Bench) -> CrtcId {
    let crtc = bench
        .fake
        .changes()
        .iter()
        .rev()
        .find_map(|call| match call {
            Call::Light(7, crtc, _) => Some(*crtc),
            _ => None,
        });
    CrtcId(crtc.unwrap())
}

#[test]
fn a_screen_put_aside_by_stalls_says_why_in_the_status_and_the_black_box() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = offering(&[FULL_HD]);
    bench.driver.keep(journal);
    bench.settle();
    let quick = Config::default().quick_retries;
    for stall in 0..quick {
        assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
        bench.later(Config::default().first_backoff << stall);
        bench.settle();
        assert!(lit_at(&bench.driver.monitors(|_| None)[0]).is_some());
    }
    assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
    bench.settle();
    let aside = bench.driver.monitors(|_| None);
    assert_eq!(aside[0].showing, control::Showing::PutAside);
    assert_eq!(aside[0].failures, quick + 1);
    assert_eq!(aside[0].why.as_deref(), Some(STALLED));
    let reading = memory.counted("quarantine", 1);
    let told: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "quarantine")
        .map(|record| record.text.as_str())
        .collect();
    assert!(told[0].ends_with(&format!("last: {STALLED}")), "{told:?}");
}

#[test]
fn a_retry_asked_for_lights_a_screen_put_aside_without_a_wait_and_says_so() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = offering(&[FULL_HD]);
    bench.driver.keep(journal);
    bench.settle();
    assert_eq!(bench.driver.retry(bench.now()), 0);
    let quick = Config::default().quick_retries;
    for stall in 0..quick {
        assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
        bench.later(Config::default().first_backoff << stall);
        bench.settle();
    }
    assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
    bench.settle();
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::PutAside
    );

    assert_eq!(bench.driver.retry(bench.now()), 1);
    bench.settle();
    let status = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&status[0]), Some(FULL_HD));
    assert_eq!(status[0].failures, 0);
    assert_eq!(bench.driver.retry(bench.now()), 0);
    let reading = memory.counted("quarantine", 2);
    let told: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "quarantine")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[1].ends_with("is no longer put aside"), "{told:?}");
    let asked = memory
        .saying("event", "Retry", 3)
        .records
        .iter()
        .filter(|record| record.kind == "event" && record.text == "Retry")
        .count();
    assert_eq!(asked, 3);
}

fn only_resets(calls: &[Call]) -> bool {
    calls.iter().all(|call| *call == Call::Reset)
}

#[test]
fn screens_asked_off_are_reset_dark_stay_dark_whatever_is_plugged_in_and_are_lit_when_asked_on() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.keep(journal);
    assert_eq!(bench.driver.power(), control::Power::On);
    let now = bench.now();
    assert!(!bench.driver.rouse(&mut bench.fake, now, "asked by bachctl"));
    let before = bench.fake.changes().len();

    assert!(
        bench
            .driver
            .standby(&mut bench.fake, now, "asked by bachctl")
    );
    assert!(
        !bench
            .driver
            .standby(&mut bench.fake, now, "asked by bachctl")
    );
    assert_ne!(bench.driver.power(), control::Power::On);
    assert!(!bench.driver.draws(ONE));
    bench.settle();
    bench.looked();
    assert_eq!(bench.fake.changes()[before..], [Call::Reset]);
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::Off
    );

    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    bench.settle();
    bench.later(60_000);
    bench.settle();
    bench.looked();
    assert_eq!(bench.fake.changes()[before..], [Call::Reset]);
    let status = bench.driver.monitors(|_| None);
    assert_eq!(status.len(), 2);
    assert!(
        status
            .iter()
            .all(|monitor| monitor.showing == control::Showing::Off)
    );

    let now = bench.now();
    assert!(
        bench
            .driver
            .rouse(&mut bench.fake, now, "a key was pressed")
    );
    assert!(
        !bench
            .driver
            .rouse(&mut bench.fake, now, "a key was pressed")
    );
    bench.settle();
    bench.looked();
    let after = bench.fake.changes()[before + 1..].to_vec();
    let mut lit: Vec<u32> = after
        .iter()
        .filter_map(|call| match call {
            Call::Light(connector, _, FULL_HD) => Some(*connector),
            _ => None,
        })
        .collect();
    lit.sort_unstable();
    assert_eq!((after.len(), lit), (2, vec![7, 8]), "{after:?}");
    assert!(bench.driver.draws(ONE));
    let said = |text: &str| {
        bench
            .fake
            .remarks
            .iter()
            .filter(|said| *said == text)
            .count()
    };
    assert_eq!((said(SCREENS_OFF), said(SCREENS_ON)), (1, 1));
    let reading = memory.counted("power", 2);
    let told: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "power")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(
        told,
        [
            "screens off: asked by bachctl",
            "screens on: a key was pressed"
        ]
    );
}

#[test]
fn screens_asked_off_stay_dark_when_the_session_comes_back_and_when_the_machine_wakes_up() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let before = bench.fake.changes().len();
    let now = bench.now();
    assert!(
        bench
            .driver
            .standby(&mut bench.fake, now, "asked by bachctl")
    );
    bench.settle();
    bench.looked();

    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    bench.looked();
    let changes = bench.fake.changes()[before..].to_vec();
    assert_eq!(changes, [Call::Reset, Call::Reset]);

    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.later(5_000);
    let now = bench.now();
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    bench.looked();
    let changes: Vec<Call> = bench.fake.changes()[before..]
        .iter()
        .filter(|call| **call != Call::LetSleep)
        .cloned()
        .collect();
    assert!(changes.len() >= 3 && only_resets(&changes), "{changes:?}");
    assert_ne!(bench.driver.power(), control::Power::On);

    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.settle();
    bench.looked();
    let changes: Vec<Call> = bench.fake.changes()[before..]
        .iter()
        .filter(|call| **call != Call::LetSleep)
        .cloned()
        .collect();
    assert!(only_resets(&changes), "{changes:?}");

    let now = bench.now();
    assert!(bench.driver.rouse(&mut bench.fake, now, "asked by bachctl"));
    bench.settle();
    bench.looked();
    assert!(matches!(
        bench.fake.changes().last(),
        Some(Call::Light(7, _, FULL_HD))
    ));
}

#[test]
fn screens_asked_off_while_the_session_is_away_go_dark_on_the_way_back() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    let before = bench.fake.changes().len();
    assert!(
        bench
            .driver
            .standby(&mut bench.fake, now, "asked by bachctl")
    );
    bench.settle();
    assert_eq!(bench.fake.changes().len(), before);
    assert_eq!(bench.driver.power(), control::Power::AskedOff);
    assert!(!bench.driver.certain());
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    bench.looked();
    assert_eq!(bench.fake.changes()[before..], [Call::Reset]);
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::Off
    );
    assert_eq!(bench.driver.power(), control::Power::Off);
}

#[test]
fn screens_asked_off_count_as_switched_off_only_once_the_display_was_reset() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert_eq!(bench.driver.power(), control::Power::On);
    bench.fake.refusals.push_back(Call::Reset);
    let now = bench.now();
    assert!(
        bench
            .driver
            .standby(&mut bench.fake, now, "asked by bachctl")
    );
    bench.settle();
    bench.looked();
    assert_eq!(bench.driver.power(), control::Power::AskedOff);
    assert!(
        bench
            .driver
            .monitors(|_| None)
            .iter()
            .all(|monitor| monitor.showing == control::Showing::Unsure)
    );
    bench.later(Config::default().first_backoff);
    bench.settle();
    bench.looked();
    assert_eq!(bench.driver.power(), control::Power::Off);
    assert_eq!(
        bench.driver.monitors(|_| None)[0].showing,
        control::Showing::Off
    );
    let now = bench.now();
    assert!(bench.driver.rouse(&mut bench.fake, now, "asked by bachctl"));
    assert_eq!(bench.driver.power(), control::Power::On);
}

#[test]
fn the_display_is_uncertain_while_a_refused_reset_waits_for_its_retry() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert!(bench.driver.certain());
    bench.fake.refusals.push_back(Call::Reset);
    let now = bench.now();
    assert!(
        bench
            .driver
            .standby(&mut bench.fake, now, "asked by bachctl")
    );
    bench.settle();
    bench.looked();
    assert_eq!(bench.driver.power(), control::Power::AskedOff);
    assert!(!bench.driver.certain());
    bench.later(Config::default().first_backoff);
    bench.settle();
    bench.looked();
    assert_eq!(bench.driver.power(), control::Power::Off);
    assert!(bench.driver.certain());
}

#[test]
fn a_retry_asked_for_before_the_driver_turns_still_records_that_the_screen_was_put_aside() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = offering(&[FULL_HD]);
    bench.driver.keep(journal);
    bench.settle();
    let quick = Config::default().quick_retries;
    for stall in 0..quick {
        assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
        bench.later(Config::default().first_backoff << stall);
        bench.settle();
    }
    assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
    assert_eq!(bench.driver.retry(bench.now()), 1);
    bench.settle();
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
    let reading = memory.counted("quarantine", 2);
    let told: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "quarantine")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].contains("is put aside after"), "{told:?}");
    assert!(told[0].ends_with(&format!("last: {STALLED}")), "{told:?}");
    assert!(told[1].ends_with("is no longer put aside"), "{told:?}");
}

#[test]
fn a_screen_that_came_back_from_a_stall_is_not_reported_degraded() {
    let mut bench = offering(&[FULL_HD]);
    bench.settle();
    assert!(bench.driver.stalled(ONE, lit_crtc(&bench), bench.now()));
    bench.later(Config::default().first_backoff);
    bench.settle();
    bench.later(2 * Config::default().rescan_every);
    bench.settle();
    let status = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&status[0]), Some(FULL_HD));
    assert_eq!(status[0].failures, 0);
    assert_eq!(status[0].why, None);
}

#[test]
fn a_stalled_screen_is_switched_off_and_lit_again() {
    let mut bench = offering(&[FULL_HD]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
    assert!(!bench.driver.stalled(ONE, CrtcId(41), bench.now()));
    assert!(bench.driver.stalled(ONE, CrtcId(40), bench.now()));
    assert!(!bench.driver.stalled(ONE, CrtcId(40), bench.now()));
    bench.later(Config::default().first_backoff);
    bench.settle();
    let changes = bench.fake.changes();
    assert_eq!(changes.get(2), Some(&Call::Off(40)));
    assert!(matches!(changes.get(3), Some(Call::Light(7, _, FULL_HD))));
    assert_eq!(changes.len(), 4);
}

#[test]
fn a_screen_whose_frames_keep_failing_is_switched_off_and_lit_again_and_says_why() {
    const NO_BUFFER: &str = "cannot get a buffer: cannot allocate a buffer: out of memory";
    let mut bench = offering(&[FULL_HD]);
    bench.settle();
    assert!(
        !bench
            .driver
            .failing(ONE, CrtcId(41), bench.now(), NO_BUFFER)
    );
    assert!(
        bench
            .driver
            .failing(ONE, CrtcId(40), bench.now(), NO_BUFFER)
    );
    assert!(
        !bench
            .driver
            .failing(ONE, CrtcId(40), bench.now(), NO_BUFFER)
    );
    let dark = bench.driver.monitors(|_| None);
    assert_eq!(dark[0].showing, control::Showing::Unsure);
    assert_eq!(
        dark[0].why.as_deref(),
        Some(format!("{FAILING}: {NO_BUFFER}").as_str())
    );
    bench.later(Config::default().first_backoff);
    bench.settle();
    let changes = bench.fake.changes();
    assert_eq!(changes.get(2), Some(&Call::Off(40)));
    assert!(matches!(changes.get(3), Some(Call::Light(7, _, FULL_HD))));
    assert_eq!(changes.len(), 4);
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
}

#[test]
fn a_screen_whose_mode_is_lost_is_switched_off_and_lit_again_and_says_why() {
    let mut bench = offering(&[FULL_HD]);
    bench.settle();
    assert!(!bench.driver.lost(ONE, CrtcId(41), bench.now()));
    assert!(bench.driver.lost(ONE, CrtcId(40), bench.now()));
    let dark = bench.driver.monitors(|_| None);
    assert_eq!(dark[0].showing, control::Showing::Unsure);
    assert_eq!(dark[0].why.as_deref(), Some(LOST));
    assert_ne!(dark[0].why.as_deref(), Some(STALLED));
    bench.later(Config::default().first_backoff);
    bench.settle();
    let changes = bench.fake.changes();
    assert_eq!(changes.get(2), Some(&Call::Off(40)));
    assert!(matches!(changes.get(3), Some(Call::Light(7, _, FULL_HD))));
    assert_eq!(lit_at(&bench.driver.monitors(|_| None)[0]), Some(FULL_HD));
}

#[test]
fn a_screen_whose_frames_keep_failing_after_every_new_start_is_put_aside() {
    const NO_BUFFER: &str = "cannot get a buffer: cannot allocate a buffer: out of memory";
    let mut bench = offering(&[FULL_HD]);
    bench.settle();
    let quick = Config::default().quick_retries;
    for failed in 0..quick {
        assert!(
            bench
                .driver
                .failing(ONE, lit_crtc(&bench), bench.now(), NO_BUFFER)
        );
        bench.later(Config::default().first_backoff << failed);
        bench.settle();
    }
    assert!(
        bench
            .driver
            .failing(ONE, lit_crtc(&bench), bench.now(), NO_BUFFER)
    );
    bench.settle();
    let aside = bench.driver.monitors(|_| None);
    assert_eq!(aside[0].showing, control::Showing::PutAside);
    assert_eq!(
        aside[0].why.as_deref(),
        Some(format!("{FAILING}: {NO_BUFFER}").as_str())
    );
}

#[test]
fn a_stalled_screen_that_cannot_be_switched_off_yet_is_tried_again_later() {
    let mut bench = offering(&[FULL_HD]);
    bench.settle();
    bench.fake.refuse(Call::Off(40));
    bench.driver.stalled(ONE, CrtcId(40), bench.now());
    bench.later(Config::default().first_backoff);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD), Call::Off(40)]
    );
    bench.later(10 * Config::default().first_backoff);
    bench.settle();
    let changes = bench.fake.changes();
    assert_eq!(changes.get(3), Some(&Call::Off(40)));
    assert!(matches!(changes.get(4), Some(Call::Light(7, _, FULL_HD))));
}

#[test]
fn a_failure_at_a_mode_is_tried_again_at_the_same_mode() {
    let mut bench = offering(&[FULL_HD, HD]);
    bench.fake.refuse(Call::Light(7, 40, FULL_HD));
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
    let dark = bench.driver.monitors(|_| None);
    assert_eq!(dark[0].showing, control::Showing::Dark);
    assert_eq!(dark[0].failures, 1);
    assert!(
        dark[0]
            .why
            .as_deref()
            .is_some_and(|why| why.contains("was refused"))
    );
    bench.later(Config::default().first_backoff);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![
            Call::Reset,
            Call::Light(7, 40, FULL_HD),
            Call::Light(7, 40, FULL_HD)
        ]
    );
    let lit = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&lit[0]), Some(FULL_HD));
    assert_eq!(lit[0].why, None);
}

#[test]
fn a_slow_failure_is_still_explained_by_a_seat_lost_right_after_it_returned() {
    let mut bench = Bench::new();
    bench.fake.refuse(Call::Reset);
    bench.fake.takes = Duration::from_millis(1_500);
    bench.turn();
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_failure_while_the_kernel_says_the_display_is_not_ours_waits_for_the_seat_however_long() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.disowned = true;
    let asked = bench.fake.asked;
    let now = bench.now();
    bench
        .driver
        .doubt(&mut bench.fake, ONE, now, "a frame was refused".to_string());
    assert_eq!(bench.fake.asked, asked + 1);
    bench.later(2_000);
    tick(&mut bench);
    assert!(bench.fake.notes.is_empty());
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_failure_while_the_kernel_says_the_display_is_not_ours_counts_when_the_seat_never_says_so() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.disowned = true;
    let now = bench.now();
    bench
        .driver
        .doubt(&mut bench.fake, ONE, now, "a frame was refused".to_string());
    bench.later(5_000);
    tick(&mut bench);
    assert!(bench.fake.notes.is_empty());
    bench.driver.finish(&mut bench.fake);
    assert_eq!(bench.fake.notes, vec!["a frame was refused".to_string()]);
}

#[test]
fn a_failure_while_the_display_is_not_ours_outlasts_the_card_and_counts_without_a_notice() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.disowned = true;
    let now = bench.now();
    bench
        .driver
        .doubt(&mut bench.fake, ONE, now, "a frame was refused".to_string());
    bench.later(5_000);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    tick(&mut bench);
    assert!(bench.fake.notes.is_empty());
    bench.driver.finish(&mut bench.fake);
    assert_eq!(bench.fake.notes, vec!["a frame was refused".to_string()]);
}

#[test]
fn a_failure_while_the_display_is_not_ours_is_explained_by_a_notice_after_a_card_change() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.disowned = true;
    let now = bench.now();
    bench
        .driver
        .doubt(&mut bench.fake, ONE, now, "a frame was refused".to_string());
    bench.later(5_000);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.later(100);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_failure_while_the_display_is_ours_is_still_an_error_when_nothing_explains_it() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench
        .driver
        .doubt(&mut bench.fake, ONE, now, "a frame was refused".to_string());
    bench.later(2_000);
    tick(&mut bench);
    assert_eq!(bench.fake.notes, vec!["a frame was refused".to_string()]);
}

#[test]
fn a_failure_right_before_the_card_went_away_is_explained_by_it() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench
        .driver
        .doubt(&mut bench.fake, ONE, now, "a frame was refused".to_string());
    bench.later(500);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn nothing_is_started_after_a_stop_was_asked_for() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let before = bench.fake.calls.len();
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    assert!(bench.driver.due(now));
    bench.driver.stop();
    assert!(!bench.driver.due(now));
    assert_eq!(bench.turn(), None);
    bench.later(60_000);
    let now = bench.now();
    assert!(!bench.driver.due(now));
    bench.turn();
    assert_eq!(bench.fake.calls.len(), before);
}

#[test]
fn every_screen_is_off_before_the_machine_is_let_to_sleep() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.fake.calls.clear();
    bench.later(10);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    assert_eq!(
        bench.fake.calls,
        vec![Call::Reset, Call::Drain, Call::LetSleep]
    );
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn only_a_sleep_waits_until_every_screen_is_dark() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert_eq!(bench.fake.resets_until, [Until::Asked]);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    assert_eq!(bench.fake.resets_until, [Until::Asked, Until::Dark]);
}

#[test]
fn a_reset_that_is_still_under_way_lights_nothing_and_counts_as_no_darkness() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.fake.slowly_dark = true;
    bench.fake.calls.clear();
    bench.driver.resumed(&mut bench.fake, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(bench.fake.changes(), [Call::Reset]);
    assert!(!bench.driver.certain());
    assert!(bench.driver.draws(ONE));
    bench.driver.answered(&mut bench.fake, ONE, Ok(()));
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        [Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
    assert!(bench.driver.certain());
}

#[test]
fn screens_asked_off_are_off_only_when_a_slow_reset_has_ended() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.slowly_dark = true;
    let now = bench.now();
    bench.driver.standby(&mut bench.fake, now, "asked");
    bench.settle();
    assert_eq!(bench.driver.power(), control::Power::AskedOff);
    bench.driver.answered(&mut bench.fake, ONE, Ok(()));
    assert_eq!(bench.driver.power(), control::Power::Off);
}

#[test]
fn nothing_is_sent_while_the_machine_sleeps_and_a_wake_up_starts_afresh() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let before_sleep = bench.last_look();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    let asleep = bench.fake.calls.len();
    let directory = bench.driver.cards[0].directory.clone();
    bench.answer(&before_sleep, &[(7, Some(HD)), (8, Some(HD))]);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    bench.later(60_000);
    bench.settle();
    assert_eq!(bench.fake.calls.len(), asleep);
    assert!(bench.driver.cards[0].directory == directory);

    let now = bench.now();
    bench.driver.woke(&mut bench.fake, now);
    bench.answer(&before_sleep, &[(7, Some(HD)), (8, Some(HD))]);
    bench.settle();
    assert_eq!(
        bench.fake.changes()[asleep_changes(&bench.fake, asleep)..],
        [Call::Reset]
    );
    let after = bench.last_look();
    assert_ne!(after.scan, before_sleep.scan);
    assert!(after.probe_all);
    bench.answer(&after, &[(8, Some(HD))]);
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Light(8, 40, HD)));
}

fn asleep_changes(fake: &Fake, calls: usize) -> usize {
    fake.calls[..calls]
        .iter()
        .filter(|call| !matches!(call, Call::Look(_) | Call::Drain))
        .count()
}

#[test]
fn a_display_that_cannot_be_switched_off_does_not_hold_up_the_sleep() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    bench.fake.refuse(Call::Reset);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    assert_eq!(bench.fake.calls, vec![Call::Reset, Call::LetSleep]);
    bench.later(1_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.fake.notes.len(), 1);

    let mut undrained = Bench::lit(&[(7, Some(FULL_HD))]);
    undrained.fake.calls.clear();
    undrained.fake.drains.push_back(false);
    let now = undrained.now();
    undrained.driver.sleeping(&mut undrained.fake, now);
    assert_eq!(
        undrained.fake.calls,
        vec![Call::Reset, Call::Drain, Call::LetSleep]
    );
    assert!(undrained.driver.cards[0].undrained);
}

#[test]
fn a_display_that_stays_lit_before_a_sleep_is_tried_again_and_holds_the_sleep_until_told() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.darkens_again(&mut bench.fake);
    assert!(!bench.driver.is_asleep() && !bench.driver.sleeps_dark());
    bench.fake.calls.clear();
    bench.fake.refuse(Call::Reset);
    bench.fake.refuse(Call::Reset);
    let now = bench.now();
    bench.driver.falls_asleep(&mut bench.fake, now);
    assert!(bench.driver.is_asleep());
    assert_eq!(bench.fake.calls, vec![Call::Reset]);
    assert!(!bench.driver.sleeps_dark());
    bench.driver.darkens_again(&mut bench.fake);
    assert_eq!(bench.fake.calls, vec![Call::Reset, Call::Reset]);
    assert!(!bench.driver.sleeps_dark());
    bench.driver.darkens_again(&mut bench.fake);
    assert!(bench.driver.sleeps_dark() && bench.driver.dark_while_asleep());
    bench.fake.calls.clear();
    bench.driver.darkens_again(&mut bench.fake);
    assert!(bench.fake.calls.is_empty());
    bench.later(1_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.fake.notes.len(), 1);
    bench.driver.woke(&mut bench.fake, now);
    bench.fake.calls.clear();
    bench.driver.darkens_again(&mut bench.fake);
    assert!(!bench.driver.sleeps_dark());
    assert!(bench.fake.calls.is_empty());

    let mut away = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = away.now();
    away.driver.paused(&mut away.fake, now);
    away.fake.calls.clear();
    away.driver.falls_asleep(&mut away.fake, now);
    assert!(away.driver.sleeps_dark());
    away.driver.darkens_again(&mut away.fake);
    assert!(away.fake.calls.is_empty());
}

#[test]
fn only_a_display_made_dark_for_a_sleep_counts_as_dark_until_the_wake_up() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert!(!bench.driver.dark_while_asleep());
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    assert!(bench.driver.dark_while_asleep());
    assert!(!bench.driver.certain());
    bench.driver.woke(&mut bench.fake, now);
    assert!(!bench.driver.dark_while_asleep());

    let mut refused = Bench::lit(&[(7, Some(FULL_HD))]);
    refused.fake.refuse(Call::Reset);
    let now = refused.now();
    refused.driver.sleeping(&mut refused.fake, now);
    assert!(!refused.driver.dark_while_asleep());

    let mut undrained = Bench::lit(&[(7, Some(FULL_HD))]);
    undrained.fake.drains.push_back(false);
    let now = undrained.now();
    undrained.driver.sleeping(&mut undrained.fake, now);
    assert!(!undrained.driver.dark_while_asleep());

    let mut away = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = away.now();
    away.driver.paused(&mut away.fake, now);
    away.driver.sleeping(&mut away.fake, now);
    assert!(!away.driver.dark_while_asleep());

    let mut replaced = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = replaced.now();
    replaced.driver.sleeping(&mut replaced.fake, now);
    assert!(replaced.driver.dark_while_asleep());
    replaced.driver.card_replaced(&mut replaced.fake, ONE, now);
    assert!(!replaced.driver.dark_while_asleep());
    replaced.driver.sleeping(&mut replaced.fake, now);
    assert!(replaced.driver.dark_while_asleep());

    let mut back = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = back.now();
    back.driver.sleeping(&mut back.fake, now);
    back.driver.paused(&mut back.fake, now);
    back.driver.resumed(&mut back.fake, now);
    assert!(!back.driver.dark_while_asleep());
}

#[test]
fn a_display_bach_does_not_own_is_left_alone_before_a_sleep() {
    let mut away = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = away.now();
    away.driver.paused(&mut away.fake, now);
    away.fake.calls.clear();
    away.driver.sleeping(&mut away.fake, now);
    assert_eq!(away.fake.calls, vec![Call::LetSleep]);

    let now = away.now();
    away.driver.woke(&mut away.fake, now);
    away.settle();
    assert_eq!(away.fake.calls, vec![Call::LetSleep]);
    let now = away.now();
    away.driver.resumed(&mut away.fake, now);
    away.settle();
    assert_eq!(away.fake.changes(), vec![Call::LetSleep, Call::Reset]);
    assert!(away.last_look().probe_all);

    let mut back = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = back.now();
    back.driver.paused(&mut back.fake, now);
    back.driver.resumed(&mut back.fake, now);
    back.settle();
    back.fake.calls.clear();
    back.driver.sleeping(&mut back.fake, now);
    assert_eq!(
        back.fake.calls,
        vec![Call::Reset, Call::Drain, Call::LetSleep]
    );

    let mut stopped = Bench::lit(&[(7, Some(FULL_HD))]);
    stopped.fake.calls.clear();
    stopped.driver.stop();
    let now = stopped.now();
    stopped.driver.sleeping(&mut stopped.fake, now);
    assert_eq!(stopped.fake.calls, vec![Call::LetSleep]);
}

#[test]
fn a_wake_up_without_a_sleep_notice_still_starts_afresh() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    bench.later(10);
    let now = bench.now();
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    let request = bench.last_look();
    assert!(request.probe_all);
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
}

#[test]
fn a_replaced_card_is_reset_looked_at_afresh_and_lit_again() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    bench.later(10);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    let request = bench.last_look();
    assert!(request.probe_all);
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
}

fn planted(_: &Model) -> Option<String> {
    Some("planted for the test".to_string())
}

fn found_faulty(bench: &mut Bench) {
    bench.driver.check = planted;
    bench.driver.retry(bench.now());
    bench.driver.check = Model::broken;
}

#[test]
fn a_fault_found_in_the_model_starts_it_over_and_every_screen_is_lit_again() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let ports = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = Bench::lit(&ports);
    bench.driver.mend(true);
    bench.driver.keep(journal);
    assert!(bench.driver.draws(ONE));
    assert_eq!(bench.driver.mended(), None);
    bench.fake.calls.clear();
    bench.later(10);
    bench.driver.cards[0]
        .troubles
        .insert(InstanceId(u64::MAX), "left from before".to_string());

    found_faulty(&mut bench);
    assert!(bench.driver.cards[0].troubles.is_empty());
    assert!(!bench.driver.draws(ONE));
    assert!(bench.driver.cards[0].model.outputs().is_empty());
    assert_eq!(bench.driver.fault(), None);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    assert_eq!(
        bench
            .fake
            .remarks
            .iter()
            .filter(|r| *r == STARTS_OVER)
            .count(),
        1
    );
    let request = bench.last_look();
    assert!(request.probe_all);
    bench.answer(&request, &ports);
    bench.settle();
    let changes = bench.fake.changes();
    assert!(
        matches!(
            changes.as_slice(),
            [
                Call::Reset,
                Call::Light(7, first, FULL_HD),
                Call::Light(8, second, HD)
            ] if first != second
        ),
        "{changes:?}"
    );
    assert!(bench.driver.draws(ONE));
    assert_eq!(bench.driver.mended(), Some((1, "planted for the test")));
    assert_eq!(bench.driver.session(), "active");

    let reading = memory.saying("event", "Broken", 1);
    let told: Vec<(&str, &str)> = reading
        .records
        .iter()
        .filter(|record| record.kind == "broken" || record.text == "Broken")
        .map(|record| (record.kind.as_str(), record.text.as_str()))
        .collect();
    assert_eq!(
        told,
        vec![("broken", "planted for the test"), ("event", "Broken")]
    );
}

#[test]
fn a_fault_found_again_right_after_the_new_start_waits_before_the_next_one() {
    let ports = [(7, Some(FULL_HD))];
    let mut bench = Bench::lit(&ports);
    bench.driver.mend(true);
    found_faulty(&mut bench);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &ports);
    bench.settle();
    bench.fake.calls.clear();

    found_faulty(&mut bench);
    bench.settle();
    assert_eq!(bench.fake.changes(), Vec::new());
    assert_eq!(bench.driver.mended(), Some((2, "planted for the test")));
    bench.later(Config::default().first_backoff - 1);
    bench.settle();
    assert_eq!(bench.fake.changes(), Vec::new());
    bench.later(1);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
}

fn crowded(model: &Model) -> Option<String> {
    (!model.outputs().is_empty()).then(|| "planted for every monitor found".to_string())
}

#[test]
fn a_fault_that_every_look_brings_back_is_not_looked_for_again_before_its_wait_is_over() {
    let ports = [(7, Some(FULL_HD))];
    let mut bench = Bench::lit(&ports);
    bench.driver.mend(true);
    bench.driver.check = crowded;
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    assert_eq!(bench.driver.mended().map(|(times, _)| times), Some(1));

    for (found, wait) in [(2, 1), (3, 2), (4, 4)] {
        let request = bench.last_look();
        bench.answer(&request, &ports);
        bench.settle();
        assert_eq!(bench.driver.mended().map(|(times, _)| times), Some(found));
        let looks = bench.fake.looks().len();
        bench.later(wait * Config::default().first_backoff - 1);
        bench.settle();
        assert_eq!(bench.fake.looks().len(), looks);
        bench.later(1);
        bench.settle();
        assert_eq!(bench.fake.looks().len(), looks + 1);
        assert_eq!(bench.driver.mended().map(|(times, _)| times), Some(found));
    }
}

#[test]
fn a_look_asked_for_before_the_fault_was_found_changes_nothing() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.mend(true);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let before = bench.last_look();

    found_faulty(&mut bench);
    let directory = bench.driver.cards[0].directory.clone();
    bench.answer(&before, &[(7, Some(HD)), (8, Some(HD))]);
    assert!(bench.driver.cards[0].directory == directory);
    assert!(bench.driver.cards[0].model.outputs().is_empty());
    bench.settle();
    let after = bench.last_look();
    assert_ne!(after.scan, before.scan);
    assert!(after.probe_all);
}

#[test]
fn what_the_model_decided_in_the_turn_its_fault_was_found_is_not_carried_out() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.mend(true);
    bench.fake.calls.clear();
    bench.driver.hotplug(ONE, bench.now());
    bench.driver.check = planted;
    let next = bench.turn();
    bench.driver.check = Model::broken;
    assert_eq!(bench.fake.calls, Vec::new());
    assert_eq!(next, Some(bench.now()));
    assert_eq!(bench.driver.mended(), Some((1, "planted for the test")));
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    assert_eq!(bench.fake.looks().len(), 1);
}

#[test]
fn a_build_for_development_stops_on_a_fault_and_says_what_it_found() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.mend(false);
    assert_eq!(bench.driver.fault(), None);
    bench.fake.calls.clear();

    found_faulty(&mut bench);
    assert_eq!(bench.driver.fault(), Some("planted for the test"));
    assert_eq!(bench.driver.session(), "stopping");
    assert_eq!(bench.driver.mended(), None);
    assert!(!bench.driver.due(bench.now()));
    assert_eq!(bench.turn(), None);
    bench.later(Config::default().rescan_every);
    assert!(!bench.driver.due(bench.now()));
    assert_eq!(bench.fake.calls, Vec::new());
    assert!(bench.fake.remarks.iter().all(|r| r != STARTS_OVER));
}

#[test]
fn only_a_build_for_development_stops_on_a_fault_unless_told_otherwise() {
    let bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert_eq!(bench.driver.mends, cfg!(not(debug_assertions)));
}

#[test]
fn a_fault_found_in_a_turn_of_a_build_for_development_ends_the_turn_with_nothing_done() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.driver.mend(false);
    bench.fake.calls.clear();
    bench.driver.hotplug(ONE, bench.now());
    bench.driver.check = planted;
    assert_eq!(bench.turn(), None);
    assert_eq!(bench.fake.calls, Vec::new());
    assert_eq!(bench.driver.fault(), Some("planted for the test"));
}

#[test]
fn the_models_own_check_finds_nothing_in_a_driver_that_runs_as_usual() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    bench.later(50);
    let now = bench.now();
    bench.driver.resumed(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.driver.fault(), None);
    assert_eq!(bench.driver.mended(), None);
}

#[test]
fn two_sleeps_in_a_row_each_go_dark_and_each_wake_up_starts_afresh() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    for _ in 0..2 {
        bench.later(1_000);
        let now = bench.now();
        bench.driver.sleeping(&mut bench.fake, now);
        bench.later(1_000);
        let now = bench.now();
        bench.driver.woke(&mut bench.fake, now);
        bench.settle();
        let request = bench.last_look();
        bench.answer(&request, &[(7, Some(FULL_HD))]);
        bench.settle();
    }
    let round = [
        Call::Reset,
        Call::LetSleep,
        Call::Reset,
        Call::Light(7, 40, FULL_HD),
    ];
    assert_eq!(bench.fake.changes(), [round.clone(), round].concat());
}

#[test]
fn a_second_sleep_notice_before_any_wake_up_lets_the_machine_sleep_again() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.driver.sleeping(&mut bench.fake, now);
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::LetSleep, Call::Reset, Call::LetSleep]
    );
}

#[test]
fn losing_logind_while_asleep_opens_the_gate_and_does_nothing_while_awake() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.calls.clear();
    let now = bench.now();
    bench.driver.deaf(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());

    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.settle();
    bench.fake.calls.clear();
    let now = bench.now();
    bench.driver.deaf(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    assert!(bench.last_look().probe_all);

    bench.fake.calls.clear();
    let now = bench.now();
    bench.driver.deaf(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());
}

#[test]
fn no_frame_is_drawn_from_a_sleep_notice_until_the_display_was_reset_again() {
    let mut bench = Bench::new();
    assert!(!bench.driver.draws(ONE));
    bench.settle();
    assert!(bench.driver.draws(ONE));
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert!(bench.driver.draws(ONE));

    bench.fake.refuse(Call::Reset);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    assert!(!bench.driver.draws(ONE));
    bench.later(60_000);
    bench.settle();
    assert!(!bench.driver.draws(ONE));

    bench.fake.refuse(Call::Reset);
    let now = bench.now();
    bench.driver.woke(&mut bench.fake, now);
    assert!(!bench.driver.draws(ONE));
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Reset));
    assert!(!bench.driver.draws(ONE));
    bench.later(Config::default().first_backoff);
    bench.settle();
    assert!(bench.driver.draws(ONE));
}

#[test]
fn no_frame_is_drawn_while_switched_away_or_before_the_reset_after_it() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    assert!(!bench.driver.draws(ONE));
    bench.fake.refuse(Call::Reset);
    bench.driver.resumed(&mut bench.fake, now);
    assert!(!bench.driver.draws(ONE));
    bench.settle();
    assert!(!bench.driver.draws(ONE));
    bench.later(Config::default().first_backoff);
    bench.settle();
    assert!(bench.driver.draws(ONE));

    let mut unpaused = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = unpaused.now();
    unpaused.driver.resumed(&mut unpaused.fake, now);
    assert!(!unpaused.driver.draws(ONE));

    let mut woken = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = woken.now();
    woken.driver.woke(&mut woken.fake, now);
    assert!(!woken.driver.draws(ONE));
    woken.settle();
    assert!(woken.driver.draws(ONE));
}

fn resets(fake: &Fake) -> usize {
    fake.calls
        .iter()
        .filter(|call| **call == Call::Reset)
        .count()
}

fn watched() -> Bench {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.asleep_total = Some(Duration::from_secs(100));
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    bench.fake.calls.clear();
    bench
}

fn nap(bench: &mut Bench) {
    let total = bench.fake.asleep_total.unwrap() + Duration::from_secs(30);
    bench.fake.asleep_total = Some(total);
}

#[test]
fn a_sleep_nobody_announced_shows_on_the_clocks_and_starts_afresh() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());
    assert!(bench.fake.remarks.is_empty());

    nap(&mut bench);
    assert!(bench.driver.draws(ONE));
    bench.driver.tick(&mut bench.fake, now);
    assert!(!bench.driver.draws(ONE));
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    assert!(bench.last_look().probe_all);
    assert_eq!(bench.fake.remarks.len(), 1);

    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);
    assert_eq!(bench.fake.remarks.len(), 1);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn a_sleep_that_nobody_announced_is_found_once_by_the_clocks_or_the_wake_up() {
    let mut bench = watched();
    assert!(!bench.driver.found_a_sleep());
    nap(&mut bench);
    let now = bench.now();
    bench.driver.watch(&mut bench.fake, now);
    assert!(bench.driver.found_a_sleep());
    assert!(!bench.driver.found_a_sleep());
    bench.driver.woke(&mut bench.fake, now);
    assert!(!bench.driver.found_a_sleep());

    for clocks in [true, false] {
        let mut unheard = watched();
        if !clocks {
            unheard.fake.asleep_total = None;
        }
        let now = unheard.now();
        unheard.driver.woke(&mut unheard.fake, now);
        assert!(unheard.driver.found_a_sleep(), "{clocks}");
        assert!(!unheard.driver.found_a_sleep(), "{clocks}");
    }
}

#[test]
fn a_wake_up_counts_as_a_sleep_once_whatever_the_clocks_say() {
    for (before, after) in [
        (Some(0), Some(0)),
        (Some(0), Some(60)),
        (Some(0), None),
        (None, Some(60)),
        (None, None),
    ] {
        let mut bench = watched();
        bench.fake.refuse(Call::Reset);
        bench.fake.refuse(Call::Reset);
        let asleep = bench.fake.asleep_total;
        bench.fake.asleep_total = before.and(asleep);
        let now = bench.now();
        bench.driver.falls_asleep(&mut bench.fake, now);
        bench.driver.darkens_again(&mut bench.fake);
        assert!(bench.driver.is_asleep() && !bench.driver.sleeps_dark());
        assert!(!bench.driver.has_slept());
        bench.fake.asleep_total =
            after.and_then(|seconds| asleep.map(|total| total + Duration::from_secs(seconds)));
        let now = bench.now();
        bench.driver.watch(&mut bench.fake, now);
        let seen = bench.driver.has_slept();
        assert_eq!(seen, before.is_some() && after == Some(60));
        bench.driver.woke(&mut bench.fake, now);
        assert!(bench.driver.has_slept(), "{before:?} {after:?}");
        assert!(!bench.driver.has_slept());
    }
}

#[test]
fn a_sleep_since_the_login_is_told_at_the_first_look_and_not_found_again() {
    let total = Some(Duration::from_secs(100));
    for (noted, read, clocks) in [
        (Some(100), total, Clocks::Steady),
        (Some(70), total, Clocks::Jumped),
        (Some(70), None, Clocks::Unread),
        (None, total, Clocks::Steady),
    ] {
        let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
        bench.fake.asleep_total = read;
        let now = bench.now();
        let noted = noted.map(Duration::from_secs);
        let seen = bench.driver.looks_since(noted, &mut bench.fake, now);
        assert_eq!(seen, clocks);
        bench.fake.asleep_total = total;
        bench.driver.watch(&mut bench.fake, now);
        assert!(!bench.driver.found_a_sleep(), "{noted:?} {read:?}");
        nap(&mut bench);
        bench.driver.watch(&mut bench.fake, now);
        assert!(bench.driver.found_a_sleep(), "{noted:?} {read:?}");
    }
}

#[test]
fn a_sleep_that_was_announced_is_never_found() {
    for (slept, told) in [(true, true), (false, true), (true, false)] {
        let mut bench = watched();
        let now = bench.now();
        bench.driver.sleeping(&mut bench.fake, now);
        if slept {
            nap(&mut bench);
        }
        bench.driver.watch(&mut bench.fake, now);
        assert!(!bench.driver.found_a_sleep());
        if told {
            bench.driver.woke(&mut bench.fake, now);
        } else {
            bench.later(30_000);
            let now = bench.now();
            bench.driver.watch(&mut bench.fake, now);
        }
        assert!(!bench.driver.is_asleep());
        assert!(!bench.driver.found_a_sleep(), "{slept} {told}");
        assert!(bench.driver.has_slept(), "{slept} {told}");
        assert!(!bench.driver.has_slept());
    }
}

#[test]
fn the_clocks_alone_do_not_wake_bach_while_logind_says_the_machine_sleeps() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    bench.later(29_999);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());
    assert!(bench.fake.remarks.is_empty());
    assert!(!bench.driver.draws(ONE));

    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    bench.later(60_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);
    assert!(bench.fake.remarks.is_empty());
}

#[test]
fn a_wake_up_logind_never_announces_is_assumed_after_half_a_minute_awake() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.later(29_999);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());

    bench.later(1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    assert!(bench.last_look().probe_all);
    assert_eq!(bench.fake.remarks.len(), 1);

    bench.driver.woke(&mut bench.fake, now);
    bench.later(60_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);
    assert_eq!(bench.fake.remarks.len(), 1);
}

#[test]
fn a_sleep_notice_with_no_sleep_after_it_is_never_ended_by_the_clocks() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    for _ in 0..10 {
        bench.later(60_000);
        let now = bench.now();
        bench.driver.tick(&mut bench.fake, now);
        bench.settle();
    }
    assert!(bench.fake.calls.is_empty());
    assert!(bench.fake.remarks.is_empty());
}

#[test]
fn each_further_sleep_gives_logind_another_half_minute_to_announce_the_wake_up() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.later(20_000);
    nap(&mut bench);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.later(29_999);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());

    bench.later(1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
}

#[test]
fn a_new_sleep_notice_forgets_the_wake_up_that_was_overdue() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.later(20_000);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    bench.later(20_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());
    assert!(bench.fake.remarks.is_empty());
}

#[test]
fn one_sleep_starts_afresh_once_whichever_way_it_is_noticed_first() {
    let mut clocks_first = watched();
    nap(&mut clocks_first);
    let now = clocks_first.now();
    clocks_first.driver.tick(&mut clocks_first.fake, now);
    clocks_first.settle();
    clocks_first.driver.woke(&mut clocks_first.fake, now);
    clocks_first.settle();
    assert_eq!(resets(&clocks_first.fake), 1);

    clocks_first.driver.woke(&mut clocks_first.fake, now);
    clocks_first.settle();
    assert_eq!(resets(&clocks_first.fake), 2);

    let mut notice_first = watched();
    nap(&mut notice_first);
    let now = notice_first.now();
    notice_first.driver.woke(&mut notice_first.fake, now);
    notice_first.settle();
    notice_first.driver.tick(&mut notice_first.fake, now);
    notice_first.settle();
    assert_eq!(resets(&notice_first.fake), 1);
    assert!(notice_first.fake.remarks.is_empty());
}

#[test]
fn a_sleep_found_at_the_return_from_another_vt_is_dealt_with_before_the_screens_are_lit() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    nap(&mut bench);
    bench.driver.resumed(&mut bench.fake, now);
    assert_eq!(bench.fake.remarks.len(), 1);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );

    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);
    assert!(bench.driver.draws(ONE));
    assert_eq!(bench.fake.remarks.len(), 1);
    assert!(bench.fake.notes.is_empty());
}

#[test]
fn the_half_minute_for_logind_counts_from_a_sleep_found_at_the_return_from_another_vt() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.driver.paused(&mut bench.fake, now);
    nap(&mut bench);
    bench.driver.resumed(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.remarks.is_empty());
    assert!(!bench.driver.draws(ONE));

    bench.later(WAKE_UP_OVERDUE.as_millis() as u64 - 1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert!(bench.fake.remarks.is_empty());
    bench.later(1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.fake.remarks.len(), 1);
    bench.settle();
    assert!(bench.last_look().probe_all);
}

#[test]
fn a_second_sleep_right_after_an_unannounced_one_is_not_mistaken_for_it() {
    let mut bench = watched();
    nap(&mut bench);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    nap(&mut bench);
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 2);

    let mut announced = watched();
    nap(&mut announced);
    let now = announced.now();
    announced.driver.tick(&mut announced.fake, now);
    announced.settle();
    announced.driver.sleeping(&mut announced.fake, now);
    announced.fake.calls.clear();
    announced.driver.woke(&mut announced.fake, now);
    announced.settle();
    assert_eq!(resets(&announced.fake), 1);
}

#[test]
fn clocks_that_cannot_be_read_change_nothing() {
    let mut bench = watched();
    bench.fake.asleep_total = None;
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
}

fn minutes_pass(bench: &mut Bench, minutes: usize) {
    for _ in 0..minutes {
        bench.later(60_000);
        let now = bench.now();
        bench.driver.tick(&mut bench.fake, now);
        bench.settle();
    }
}

#[test]
fn a_sleep_right_after_the_first_display_work_is_noticed() {
    let mut bench = Bench::new();
    bench.fake.asleep_total = Some(Duration::from_secs(100));
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);

    nap(&mut bench);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.fake.remarks.len(), 1);
    bench.settle();
    assert_eq!(resets(&bench.fake), 2);
}

#[test]
fn a_sleep_from_before_a_sleep_notice_is_not_taken_for_the_sleep_it_announces() {
    let mut bench = watched();
    nap(&mut bench);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    assert_eq!(bench.fake.remarks.len(), 1);
    bench.fake.calls.clear();
    minutes_pass(&mut bench, 10);
    assert!(bench.fake.calls.is_empty());
    assert_eq!(bench.fake.remarks.len(), 1);
    assert!(!bench.driver.draws(ONE));

    let mut twice = watched();
    let now = twice.now();
    twice.driver.sleeping(&mut twice.fake, now);
    nap(&mut twice);
    twice.driver.sleeping(&mut twice.fake, now);
    twice.fake.calls.clear();
    minutes_pass(&mut twice, 10);
    assert!(twice.fake.calls.is_empty());
    assert!(twice.fake.remarks.is_empty());
}

#[test]
fn a_sleep_notice_with_the_clocks_unread_forgets_what_they_showed_before() {
    let mut bench = watched();
    nap(&mut bench);
    let total = bench.fake.asleep_total.take();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.asleep_total = total;
    bench.fake.calls.clear();
    minutes_pass(&mut bench, 10);
    assert!(bench.fake.calls.is_empty());
    assert!(bench.fake.remarks.is_empty());

    nap(&mut bench);
    minutes_pass(&mut bench, 2);
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
}

#[test]
fn the_half_minute_for_logind_does_not_run_out_while_the_clocks_are_unread() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.later(29_999);
    let total = bench.fake.asleep_total.take();
    bench.later(1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());

    bench.fake.asleep_total = total;
    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.later(29_999);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert!(bench.fake.calls.is_empty());
    assert!(bench.fake.remarks.is_empty());

    bench.later(1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
}

#[test]
fn a_wake_up_notice_with_the_clocks_unread_still_starts_afresh_only_once() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    nap(&mut bench);
    let total = bench.fake.asleep_total.take();
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);

    bench.fake.asleep_total = total;
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);
    assert!(bench.fake.remarks.is_empty());

    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 2);
}

#[test]
fn a_sleep_right_after_a_wake_up_notice_is_noticed() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.fake.calls.clear();
    nap(&mut bench);
    bench.driver.woke(&mut bench.fake, now);
    assert!(bench.fake.remarks.is_empty());

    nap(&mut bench);
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.fake.remarks.len(), 1);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
}

#[test]
fn an_unread_wake_up_notice_after_the_clocks_acted_does_not_hide_a_further_sleep() {
    let mut bench = watched();
    nap(&mut bench);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);

    nap(&mut bench);
    let total = bench.fake.asleep_total.take();
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 1);

    bench.fake.asleep_total = total;
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    assert_eq!(resets(&bench.fake), 2);
}

#[test]
fn a_scan_answer_that_arrives_before_the_tick_after_a_sleep_is_not_acted_on() {
    let mut bench = watched();
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.fake.calls.clear();

    nap(&mut bench);
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(bench.fake.remarks.len(), 1);
    assert!(!bench.driver.draws(ONE));
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    let afresh = bench.last_look();
    assert!(afresh.probe_all);
    assert_ne!(afresh.scan, request.scan);
}

#[test]
fn a_turn_that_comes_before_the_tick_after_a_sleep_starts_afresh_first() {
    let mut bench = watched();
    nap(&mut bench);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    assert_eq!(bench.fake.remarks.len(), 1);
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    assert!(bench.last_look().probe_all);
}

fn places(bench: &Bench) -> Vec<u64> {
    bench.driver.given().0.iter().map(|place| place.0).collect()
}

fn rescan(bench: &mut Bench, after: u64, ports: &[(u32, Option<(u32, u32)>)]) {
    bench.later(after);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
}

fn reread_due(bench: &mut Bench) -> Option<Request> {
    let wake = bench.turn()?;
    bench.fake.clock = Some(wake);
    let looks = bench.fake.looks().len();
    bench.settle();
    let request = bench.fake.looks().get(looks)?.clone();
    Some(request)
}

#[test]
fn a_monitor_that_does_not_say_who_it_is_is_asked_again_four_times() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, None)]);
    let answered = bench.now();
    let mut asked = Vec::new();
    while let Some(request) = reread_due(&mut bench) {
        if request.probe.is_empty() {
            break;
        }
        assert_eq!(request.probe, vec![7]);
        assert!(!request.probe_all);
        asked.push(bench.now().duration_since(answered).as_millis());
        bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    }
    assert_eq!(asked, vec![500, 1_000, 2_000, 4_000]);
    assert_eq!(places(&bench), vec![1]);
}

#[test]
fn a_name_that_arrives_late_keeps_the_place_and_ends_the_asking() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let request = reread_due(&mut bench).unwrap();
    assert_eq!(request.probe, vec![7]);
    bench.edids.insert(7, super::super::edid(77));
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1]);
    let next = reread_due(&mut bench).unwrap();
    assert!(next.probe.is_empty());
    assert_eq!(
        bench.now().duration_since(bench.start).as_millis(),
        u128::from(Config::default().rescan_every)
    );
}

#[test]
fn a_blocked_crtc_is_left_out_and_the_monitor_is_lit_on_another() {
    let mut bench = Bench::new();
    bench.fake.blocked = vec![40];
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 41, FULL_HD)]
    );
}

#[test]
fn a_paid_crtc_is_used_again_from_the_next_ordinary_look() {
    let mut bench = Bench::new();
    bench.fake.blocked = vec![40];
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40], &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(bench.fake.changes(), vec![Call::Reset]);
    bench.fake.blocked.clear();
    bench.later(Config::default().rescan_every);
    bench.settle();
    let rescan = bench.last_look();
    assert_ne!(rescan.scan, request.scan);
    bench.answer_with(&rescan, &[40], &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
}

#[test]
fn a_light_refused_on_a_crtc_that_became_blocked_looks_again_without_it() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.fake.blocked = vec![40];
    bench.fake.refuse(Call::Light(7, 40, FULL_HD));
    bench.settle();
    let again = bench.last_look();
    assert_ne!(again.scan, request.scan);
    bench.answer(&again, &[(7, Some(FULL_HD))]);
    bench.settle();
    bench.later(Config::default().first_backoff);
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![
            Call::Reset,
            Call::Light(7, 40, FULL_HD),
            Call::Light(7, 41, FULL_HD)
        ]
    );
}

#[test]
fn two_nameless_monitors_are_both_asked_again_after_an_earlier_look_ends() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.at(400);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let pending = bench.last_look();
    assert!(pending.probe.is_empty());
    let looks = bench.fake.looks().len();
    bench.at(1_200);
    bench.turn();
    bench.settle();
    assert_eq!(bench.fake.looks().len(), looks);
    bench.answer(&pending, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.settle();
    assert_eq!(bench.last_look().probe, vec![7, 8]);
}

#[test]
fn a_reread_that_falls_due_during_a_turn_wakes_the_driver_at_once() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.at(499);
    bench.fake.creep = Duration::from_millis(1);
    bench.fake.crept.set(0);
    let wake = bench.turn().unwrap();
    bench.fake.creep = Duration::ZERO;
    bench.at(500);
    assert!(wake <= bench.now());
    assert!(bench.driver.due(bench.now()));
    bench.settle();
    assert_eq!(bench.last_look().probe, vec![7]);
}

#[test]
fn a_look_the_worker_turns_away_keeps_its_rereads() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.fake.busy = 1;
    let looks = bench.fake.looks().len();
    let wake = bench.turn().unwrap();
    bench.fake.clock = Some(wake);
    bench.settle();
    assert_eq!(bench.fake.looks().len(), looks);
    assert_eq!(bench.fake.turned_away.len(), 1);
    assert_eq!(bench.fake.turned_away[0].probe, vec![7]);
    let request = reread_due(&mut bench).unwrap();
    assert_eq!(request.probe, vec![7]);
}

#[test]
fn a_pause_spends_no_rereads() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.at(100);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    bench.at(10_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    let resume = bench.last_look();
    assert_eq!(resume.probe, vec![7]);
    bench.answer(&resume, &[(7, Some(FULL_HD))]);
    bench.settle();
    let back = bench.now();
    let mut asked = Vec::new();
    while let Some(request) = reread_due(&mut bench) {
        if request.probe.is_empty() {
            break;
        }
        asked.push(bench.now().duration_since(back).as_millis());
        bench.answer(&request, &[(7, Some(FULL_HD))]);
    }
    assert_eq!(asked, vec![500, 1_500, 3_500]);
}

#[test]
fn a_replaced_card_asks_a_nameless_monitor_again_from_the_start() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    while let Some(request) = reread_due(&mut bench) {
        if request.probe.is_empty() {
            break;
        }
        bench.answer(&request, &[(7, Some(FULL_HD))]);
    }
    assert!(reread_due(&mut bench).is_none_or(|request| request.probe.is_empty()));
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    let again = reread_due(&mut bench).unwrap();
    assert_eq!(again.probe, vec![7]);
}

#[test]
fn a_monitor_that_says_who_it_is_keeps_its_place_on_another_card_within_the_grace_period() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    bench.later(100);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.card = "pci-0000:05:00.0";
    bench.edids.clear();
    bench.edids.insert(9, super::super::edid(77));
    rescan(&mut bench, 100, &[]);
    rescan(&mut bench, 2_000, &[(9, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1]);

    bench.later(100);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.card = "pci-0000:00:02.0";
    rescan(&mut bench, 100, &[]);
    rescan(&mut bench, GRACE, &[(9, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1, 2]);
}

#[test]
fn a_monitor_that_says_nothing_gets_a_new_place_on_another_card() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.later(100);
    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.card = "pci-0000:05:00.0";
    rescan(&mut bench, 100, &[]);
    rescan(&mut bench, 500, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 2]);
}

#[test]
fn a_monitor_that_is_back_within_the_grace_period_keeps_its_place() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1]);
    rescan(&mut bench, 100, &[(7, None)]);
    rescan(&mut bench, GRACE - 200, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1]);
}

#[test]
fn a_monitor_that_stays_away_longer_gets_a_new_place() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    rescan(&mut bench, 100, &[(7, None)]);
    rescan(&mut bench, GRACE, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 2]);
}

fn behind_a_hub(grace: Grace, ports: &[(u32, Option<(u32, u32)>)], hub: u32) -> Bench {
    let mut bench = Bench::under(grace, Vec::new());
    for (id, _) in ports {
        bench.edids.insert(*id, super::super::edid(70 + *id));
    }
    bench.paths.insert(hub, "mst:30-1".to_string());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

#[test]
fn a_monitor_behind_a_hub_and_a_monitor_on_a_cable_keep_their_places_six_seconds() {
    let mut bench = behind_a_hub(Grace::Usual, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))], 8);
    assert_eq!(places(&bench), vec![1, 2]);
    rescan(&mut bench, 100, &[(7, None), (8, None)]);
    rescan(&mut bench, 5_800, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 2, 1, 2]);
    rescan(&mut bench, 100, &[(7, None), (8, None)]);
    rescan(&mut bench, 6_000, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 2, 1, 2, 3, 4]);
}

#[test]
fn a_grace_period_from_the_settings_counts_for_a_monitor_behind_a_hub_too() {
    let mut bench = behind_a_hub(Grace::Set(1_000), &[(7, Some(FULL_HD))], 7);
    rescan(&mut bench, 100, &[(7, None)]);
    rescan(&mut bench, 1_000, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 2]);

    let mut bench = behind_a_hub(Grace::Set(9_000), &[(7, Some(FULL_HD))], 7);
    rescan(&mut bench, 100, &[(7, None)]);
    rescan(&mut bench, 8_800, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1]);
}

#[test]
fn the_grace_period_is_the_one_the_driver_was_given() {
    let mut short = Bench::lit_with_grace(1_000, &[(7, Some(FULL_HD))]);
    rescan(&mut short, 100, &[(7, None)]);
    rescan(&mut short, 800, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&short), vec![1, 1]);
    rescan(&mut short, 100, &[(7, None)]);
    rescan(&mut short, 1_000, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&short), vec![1, 1, 2]);

    let mut long = Bench::lit_with_grace(5_000, &[(7, Some(FULL_HD))]);
    rescan(&mut long, 100, &[(7, None)]);
    rescan(&mut long, 4_800, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&long), vec![1, 1]);
    rescan(&mut long, 100, &[(7, None)]);
    rescan(&mut long, 5_000, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&long), vec![1, 1, 2]);

    let mut none = Bench::lit_with_grace(0, &[(7, Some(FULL_HD))]);
    rescan(&mut none, 100, &[(7, None)]);
    rescan(&mut none, 1, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&none), vec![1, 2]);
}

#[test]
fn a_monitor_keeps_its_place_in_another_socket_when_it_says_who_it_is() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    rescan(&mut bench, 100, &[(7, None), (8, None)]);
    rescan(&mut bench, 500, &[(7, None), (8, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1]);

    bench.edids.insert(7, super::super::edid(78));
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1, 2]);
}

#[test]
fn a_monitor_that_says_nothing_gets_a_new_place_in_another_socket() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, None)]);
    rescan(&mut bench, 100, &[(7, None), (8, None)]);
    rescan(&mut bench, 500, &[(7, None), (8, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 2]);
}

#[test]
fn the_grace_period_does_not_run_while_the_session_is_away() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, None)]);
    bench.later(100);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    bench.later(60_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 2, 1, 2]);
}

#[test]
fn a_monitor_gone_after_the_session_is_back_gets_its_grace_period_from_then() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    bench.later(60_000);
    let now = bench.now();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, None)]);
    bench.settle();
    rescan(&mut bench, GRACE - 100, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1]);

    rescan(&mut bench, 100, &[(7, None)]);
    rescan(&mut bench, GRACE + 100, &[(7, Some(FULL_HD))]);
    assert_eq!(places(&bench), vec![1, 1, 2]);
}

#[test]
fn the_grace_period_does_not_run_through_a_sleep() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    rescan(&mut bench, 100, &[(7, None)]);
    bench.later(100);
    let now = bench.now();
    bench.driver.sleeping(&mut bench.fake, now);
    bench.settle();
    bench.later(60_000);
    let now = bench.now();
    bench.driver.woke(&mut bench.fake, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 1]);
}

#[test]
fn a_sleep_nobody_announced_holds_every_place_until_the_next_look() {
    let mut bench = watched();
    assert_eq!(places(&bench), vec![1]);
    rescan(&mut bench, 100, &[(7, None)]);
    bench.later(2_000);
    nap(&mut bench);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.later(5_000);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 1]);
}

#[test]
fn a_place_whose_time_is_over_is_not_brought_back_by_a_pause() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    rescan(&mut bench, 100, &[(7, None)]);
    bench.later(GRACE);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 2]);
}

#[test]
fn a_give_back_with_no_take_away_before_it_holds_every_place_too() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    rescan(&mut bench, 100, &[(7, None)]);
    bench.later(GRACE - 100);
    let now = bench.now();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    bench.later(500);
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 1]);
}

#[test]
fn the_tick_closes_a_place_whose_grace_period_is_over() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    rescan(&mut bench, 100, &[(7, None)]);
    bench.later(GRACE - 1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert_eq!(bench.driver.places.places().len(), 1);
    bench.later(1);
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
    assert!(bench.driver.places.places().is_empty());
}

#[test]
fn a_look_that_a_hotplug_notice_overtook_is_told_to_the_places_like_the_model_and_a_fresh_one_follows()
 {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    bench.later(100);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let overtaken = bench.last_look();
    bench.later(10);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.answer(&overtaken, &[(7, None)]);
    bench.settle();
    assert_eq!(bench.fake.changes().last(), Some(&Call::Off(40)));
    let fresh = bench.last_look();
    assert_ne!(fresh, overtaken);
    assert!(fresh.probe_all);

    bench.later(500);
    bench.answer(&fresh, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 1]);
}

#[test]
fn after_every_look_the_display_is_told_which_place_each_socket_has() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, None)]);
    assert_eq!(bench.fake.placed, vec![(7, 1)]);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(bench.fake.placed, vec![(7, 1), (8, 2)]);
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    assert_eq!(bench.fake.placed, vec![(8, 2)]);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(bench.fake.placed, vec![(7, 1), (8, 2)]);
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    rescan(&mut bench, GRACE, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(bench.fake.placed, vec![(7, 3), (8, 2)]);
}

#[test]
fn a_screen_is_told_its_place_before_it_is_lit() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    assert_eq!(bench.fake.placed, vec![(7, 1)]);
    assert!(
        !bench
            .fake
            .changes()
            .iter()
            .any(|call| matches!(call, Call::Light(..)))
    );
    bench.settle();
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
    );
    assert_eq!(bench.fake.lit_as, vec![(7, Some(1))]);
}

#[test]
fn a_monitor_that_comes_back_late_is_lit_under_its_new_place() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    bench.settle();
    rescan(
        &mut bench,
        GRACE + 1_000,
        &[(7, Some(FULL_HD)), (8, Some(HD))],
    );
    bench.settle();
    assert_eq!(
        bench.fake.lit_as,
        vec![(7, Some(1)), (8, Some(2)), (7, Some(3))]
    );
}

#[test]
fn no_more_than_a_fixed_number_of_places_is_told_at_the_end() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    for _ in 0..40 {
        rescan(&mut bench, 100, &[(7, None)]);
        rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    }
    let (told, untold) = bench.driver.given();
    assert_eq!(told.len(), PLACES_TOLD);
    assert_eq!(untold, 41 - PLACES_TOLD as u64);
}
fn desktop(bench: &Bench) -> Vec<(u64, i32, u32)> {
    let mut spots: Vec<(u64, i32, u32)> = bench
        .driver
        .desktop()
        .iter()
        .map(|spot| (spot.place.0, spot.at.x, spot.size.width))
        .collect();
    spots.sort_by_key(|spot| spot.1);
    spots
}

fn named(ports: &[(u32, Option<(u32, u32)>)]) -> Bench {
    let mut bench = Bench::new();
    for (id, _) in ports {
        bench.edids.insert(*id, super::super::edid(70 + *id));
    }
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

fn tick(bench: &mut Bench) {
    let now = bench.now();
    bench.driver.tick(&mut bench.fake, now);
}

fn stand_still(bench: &mut Bench, millis: u64) {
    bench.later(millis);
    tick(bench);
    bench.settle();
    bench.looked();
}

#[test]
fn every_screen_that_shows_a_picture_gets_a_spot_in_a_row() {
    let bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    assert_eq!(
        bench.fake.desktops.last().unwrap(),
        &vec![(1, 0, 0, 1920), (2, 1920, 0, 1280)]
    );
    assert!(bench.fake.remembered.is_empty());
}

#[test]
fn a_screen_lit_just_before_the_stop_has_its_spot_in_the_end() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    for _ in 0..50 {
        if bench.driver.cards[0].model.published().len() == 2 {
            break;
        }
        bench.turn();
    }
    assert_eq!(bench.driver.cards[0].model.published().len(), 2);
    assert!(bench.driver.desktop().len() < 2);
    bench.driver.stop();
    assert!(bench.turn().is_none());
    assert!(bench.driver.desktop().len() < 2);
    bench.driver.finish(&mut bench.fake);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

#[test]
fn a_screen_lit_just_before_the_display_is_taken_away_keeps_its_spot_while_its_place_is_held() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD))]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);
    bench.later(100);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    for _ in 0..50 {
        if bench.driver.cards[0].model.published().len() == 2 {
            break;
        }
        bench.turn();
    }
    assert_eq!(bench.driver.cards[0].model.published().len(), 2);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);

    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    stand_still(&mut bench, GRACE - 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    stand_still(&mut bench, 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);
}

#[test]
fn a_monitor_swapped_in_a_lit_socket_just_before_the_display_is_taken_away_keeps_its_spot() {
    let mut bench = named(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    let lights = bench.fake.changes().len();
    bench.edids.insert(8, super::super::edid(99));
    bench.later(100);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(places(&bench), vec![1, 2, 3]);
    assert_eq!(bench.driver.cards[0].model.published().len(), 2);

    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.fake.changes().len(), lights);
    assert!(bench.driver.resumed(&mut bench.fake, now));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    let held = vec![(1, 0, 1920), (2, 1920, 1280), (3, 3200, 1280)];
    assert_eq!(desktop(&bench), held);
    stand_still(&mut bench, GRACE - 1);
    assert_eq!(desktop(&bench), held);
    stand_still(&mut bench, 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);
}

#[test]
fn a_set_is_not_remembered_between_the_loss_of_the_card_and_the_next_look() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = named(&both);
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.remembered.is_empty());

    let now = bench.now();
    bench.driver.card_replaced(&mut bench.fake, ONE, now);
    bench.later(1);
    tick(&mut bench);
    assert!(bench.fake.remembered.is_empty());
    bench.settle();
    bench.later(100);
    tick(&mut bench);
    bench.turn();
    assert!(bench.fake.remembered.is_empty());

    let request = bench.last_look();
    bench.answer(&request, &both);
    tick(&mut bench);
    assert!(bench.fake.remembered.is_empty());
    bench.settle();
    assert_eq!(bench.fake.remembered.len(), 1);
    assert_eq!(bench.fake.remembered[0][0].members.len(), 2);
}

#[test]
fn a_sleep_nobody_announced_is_noticed_before_a_set_is_remembered() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = named(&both);
    bench.fake.asleep_total = Some(Duration::from_secs(100));
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.remembered.is_empty());
    assert!(bench.fake.remarks.is_empty());

    nap(&mut bench);
    bench.later(1);
    tick(&mut bench);
    assert_eq!(bench.fake.remarks.len(), 1);
    assert!(bench.fake.remembered.is_empty());
    bench.settle();
    bench.later(100);
    tick(&mut bench);
    bench.turn();
    assert!(bench.fake.remembered.is_empty());

    let request = bench.last_look();
    bench.answer(&request, &both);
    bench.settle();
    assert_eq!(bench.fake.remembered.len(), 1);
}

#[test]
fn a_set_is_remembered_once_it_stood_still_for_the_grace_period() {
    let mut bench = named(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    assert_eq!(bench.fake.remembered.len(), 1);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].members.len(), 2);
    assert_eq!(known[0].members[0].monitor.port.number, 7);
    assert_eq!(known[0].members[1].at.x, 1920);
    stand_still(&mut bench, 1);
    stand_still(&mut bench, 10 * GRACE);
    bench.turn();
    assert_eq!(bench.fake.remembered.len(), 1);
}

#[test]
fn a_set_with_a_monitor_behind_a_hub_is_remembered_after_the_grace_period() {
    let mut bench = behind_a_hub(Grace::Usual, &[(7, Some(FULL_HD)), (8, Some(HD))], 8);
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    assert_eq!(bench.fake.remembered.len(), 1);
}

#[test]
fn a_change_starts_the_wait_again() {
    let mut bench = named(&[(7, Some(FULL_HD))]);
    bench.edids.insert(8, super::super::edid(78));
    rescan(
        &mut bench,
        GRACE - 500,
        &[(7, Some(FULL_HD)), (8, Some(HD))],
    );
    stand_still(&mut bench, 500);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, GRACE - 501);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].members.len(), 2);
}

#[test]
fn a_set_with_a_monitor_that_is_away_is_not_remembered_until_it_is_back() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = named(&both);
    rescan(&mut bench, GRACE - 1_000, &[(7, Some(FULL_HD)), (8, None)]);
    stand_still(&mut bench, 1_000);
    stand_still(&mut bench, 500);
    assert!(bench.fake.remembered.is_empty());
    rescan(&mut bench, 500, &both);
    assert_eq!(places(&bench), vec![1, 2, 2]);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].members.len(), 2);
}

#[test]
fn a_monitor_that_stays_away_leaves_a_set_of_its_own_to_remember() {
    let mut bench = named(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    rescan(&mut bench, 1_000, &[(7, Some(FULL_HD)), (8, None)]);
    stand_still(&mut bench, GRACE - 1);
    assert_eq!(desktop(&bench).len(), 2);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, GRACE);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].members.len(), 1);
}

#[test]
fn a_set_with_a_monitor_whose_name_may_still_come_is_not_remembered() {
    let mut bench = Bench::lit_with_grace(3_000, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    stand_still(&mut bench, 3_000);
    stand_still(&mut bench, 3_000 - 1);
    assert!(bench.fake.remembered.is_empty());

    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(78));
    rescan(&mut bench, 0, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(places(&bench), vec![1, 2]);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 3_000 - 1);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert!(
        known[0]
            .members
            .iter()
            .all(|member| member.monitor.key.is_some())
    );
}

#[test]
fn a_name_that_has_arrived_is_never_remembered_as_none() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = Bench::lit_with_grace(3_000, &both);
    stand_still(&mut bench, 3_000 + 1_000);
    assert!(bench.fake.remembered.is_empty());

    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(78));
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &both);
    tick(&mut bench);
    assert!(bench.fake.remembered.is_empty());
    bench.settle();
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 3_000 - 1);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    assert_eq!(bench.fake.remembered.len(), 1);
    let known = bench.fake.remembered.last().unwrap();
    assert!(
        known[0]
            .members
            .iter()
            .all(|member| member.monitor.key.is_some())
    );
}

#[test]
fn a_screen_that_is_dark_when_its_name_arrives_is_remembered_by_that_name() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = Bench::lit(&both);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(78));
    for _ in 0..40 {
        bench.fake.refuse(Call::Light(8, 40, FULL_HD));
    }
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    stand_still(&mut bench, GRACE);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].members.len(), 2);
    assert!(
        known[0]
            .members
            .iter()
            .all(|member| member.monitor.key.is_some())
    );
}

#[test]
fn a_dark_screen_that_is_unplugged_keeps_the_name_its_place_has() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = Bench::lit(&both);
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(78));
    for _ in 0..40 {
        bench.fake.refuse(Call::Light(8, 40, FULL_HD));
    }
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    let named = bench.driver.desk.clone();
    assert_eq!(named.len(), 2);
    assert!(named.iter().all(|screen| screen.monitor.key.is_some()));

    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, None)]);
    assert_eq!(bench.driver.desk, named);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

#[test]
fn a_set_is_not_remembered_at_the_stop() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = named(&both);
    bench.fake.asleep_total = Some(Duration::from_secs(100));
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.remembered.is_empty());
    assert!(bench.fake.remarks.is_empty());

    nap(&mut bench);
    bench.later(1);
    bench.driver.stop();
    bench.driver.finish(&mut bench.fake);
    assert!(bench.fake.remembered.is_empty());
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

#[test]
fn a_place_given_up_between_two_screens_of_a_dock_does_not_split_them() {
    let known = nine_left_of_eight();
    let mut bench = Bench::with(GRACE, known);
    for id in [6, 7, 8, 9] {
        bench.edids.insert(id, super::super::edid(70 + id));
    }
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(
        &request,
        &[40, 41, 42],
        &[(6, Some(HD)), (7, Some(FULL_HD))],
    );
    bench.settle();
    assert_eq!(desktop(&bench), vec![(1, 0, 1280), (2, 1280, 1920)]);
    rescan_with_three(&mut bench, 100, &[(7, Some(FULL_HD))]);

    bench.later(GRACE - 1);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(
        &request,
        &[40, 41, 42],
        &[(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(HD))],
    );
    for _ in 0..50 {
        if bench.driver.cards[0].model.published().len() == 2 {
            break;
        }
        bench.turn();
    }
    assert_eq!(bench.driver.cards[0].model.published().len(), 2);
    bench.later(2);
    tick(&mut bench);
    assert_eq!(places(&bench).len(), 4);
    assert_eq!(desktop(&bench), vec![(1, 0, 1280), (2, 1280, 1920)]);
    bench.settle();
    assert_eq!(
        desktop(&bench),
        vec![(4, 0, 1280), (3, 1280, 1920), (2, 3200, 1920)]
    );
}

#[test]
fn monitors_that_never_say_who_they_are_are_remembered_by_their_sockets_in_the_end() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    stand_still(&mut bench, bach_model::UNNAMED - 1);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, 1);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known[0].members.len(), 2);
    assert!(
        known[0]
            .members
            .iter()
            .all(|member| member.monitor.key.is_none())
    );
}

#[test]
fn nothing_is_remembered_while_the_display_is_taken_away() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = named(&both);
    bench.later(100);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    stand_still(&mut bench, 10 * GRACE);
    bench.turn();
    assert!(bench.fake.remembered.is_empty());
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

fn rescan_with_three(bench: &mut Bench, after: u64, ports: &[(u32, Option<(u32, u32)>)]) {
    bench.later(after);
    let now = bench.now();
    bench.driver.hotplug(ONE, now);
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40, 41, 42], ports);
    bench.settle();
}

fn nine_left_of_eight() -> Vec<Arrangement> {
    let mut bench = named(&[(9, Some(HD))]);
    bench.edids.insert(8, super::super::edid(78));
    rescan(&mut bench, 100, &[(8, Some(FULL_HD)), (9, Some(HD))]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1280), (2, 1280, 1920)]);
    stand_still(&mut bench, GRACE);
    bench.fake.remembered.last().unwrap().clone()
}

fn seven_alone_remembering(known: Vec<Arrangement>) -> Bench {
    let mut bench = Bench::with(GRACE, known);
    for id in [7, 8, 9] {
        bench.edids.insert(id, super::super::edid(70 + id));
    }
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40, 41, 42], &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);
    bench
}

#[test]
fn while_a_monitor_is_away_what_bach_remembers_moves_nothing_that_stands() {
    let dock = [(8, Some(FULL_HD)), (9, Some(HD))];
    let all = [(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(HD))];
    let mut bench = seven_alone_remembering(nine_left_of_eight());
    rescan_with_three(&mut bench, 1_000, &dock);
    assert_eq!(
        desktop(&bench),
        vec![(1, 0, 1920), (2, 1920, 1920), (3, 3840, 1280)]
    );
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.remembered.is_empty());

    rescan_with_three(&mut bench, 0, &all);
    assert_eq!(places(&bench), vec![1, 2, 3, 1]);
    assert_eq!(
        desktop(&bench),
        vec![(3, 0, 1280), (2, 1280, 1920), (1, 3200, 1920)]
    );
    stand_still(&mut bench, GRACE);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.last().unwrap().members.len(), 3);
}

#[test]
fn a_monitor_that_stays_away_lets_the_memory_place_the_rest_when_its_place_is_given_up() {
    let dock = [(8, Some(FULL_HD)), (9, Some(HD))];
    let mut bench = seven_alone_remembering(nine_left_of_eight());
    rescan_with_three(&mut bench, 1_000, &dock);
    assert_eq!(
        desktop(&bench),
        vec![(1, 0, 1920), (2, 1920, 1920), (3, 3840, 1280)]
    );
    stand_still(&mut bench, GRACE);
    assert_eq!(desktop(&bench), vec![(3, 0, 1280), (2, 1280, 1920)]);
}

fn three_in_a_row_and_nine_left_of_seven() -> Vec<Arrangement> {
    let all = [(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(HD))];
    let mut row = Bench::with(GRACE, Vec::new());
    for id in [7, 8, 9] {
        row.edids.insert(id, super::super::edid(70 + id));
    }
    row.settle();
    let request = row.last_look();
    row.answer_with(&request, &[40, 41, 42], &all);
    row.settle();
    assert_eq!(
        desktop(&row),
        vec![(1, 0, 1920), (2, 1920, 1920), (3, 3840, 1280)]
    );
    stand_still(&mut row, GRACE);
    let known = row.fake.remembered.last().unwrap().clone();

    let mut pair = Bench::with(GRACE, known);
    for id in [7, 9] {
        pair.edids.insert(id, super::super::edid(70 + id));
    }
    pair.settle();
    let request = pair.last_look();
    pair.answer_with(&request, &[40, 41, 42], &[(9, Some(HD))]);
    pair.settle();
    rescan_with_three(&mut pair, 100, &[(7, Some(FULL_HD)), (9, Some(HD))]);
    assert_eq!(desktop(&pair), vec![(1, 0, 1280), (2, 1280, 1920)]);
    stand_still(&mut pair, GRACE);
    let known = pair.fake.remembered.last().unwrap().clone();
    assert_eq!(
        known
            .iter()
            .map(|set| set.members.len())
            .collect::<Vec<_>>(),
        [3, 2]
    );
    known
}

#[test]
fn a_monitor_given_up_while_another_is_away_is_made_up_for_when_that_one_is_back() {
    let all = [(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(HD))];
    let known = three_in_a_row_and_nine_left_of_seven();
    let mut bench = Bench::with(GRACE, known);
    for id in [7, 8, 9] {
        bench.edids.insert(id, super::super::edid(70 + id));
    }
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40, 41, 42], &all);
    bench.settle();
    let row = vec![(1, 0, 1920), (2, 1920, 1920), (3, 3840, 1280)];
    assert_eq!(desktop(&bench), row);

    rescan_with_three(&mut bench, 100, &[(7, Some(FULL_HD)), (9, Some(HD))]);
    rescan_with_three(&mut bench, GRACE / 2, &[(7, Some(FULL_HD))]);
    assert_eq!(desktop(&bench), row);
    stand_still(&mut bench, GRACE / 2 + 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (3, 1920, 1280)]);
    assert!(bench.fake.remembered.is_empty());

    rescan_with_three(&mut bench, 100, &[(7, Some(FULL_HD)), (9, Some(HD))]);
    assert_eq!(places(&bench), vec![1, 2, 3, 3]);
    assert_eq!(desktop(&bench), vec![(3, 0, 1280), (1, 1280, 1920)]);
    assert!(bench.fake.remembered.is_empty());
    stand_still(&mut bench, GRACE);
    assert!(
        bench.fake.remembered.is_empty(),
        "the pair is in the memory as it stands"
    );
}

#[test]
fn with_nobody_away_what_bach_remembers_places_the_newcomers_at_once() {
    let all = [(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(HD))];
    let mut bench = seven_alone_remembering(nine_left_of_eight());
    rescan_with_three(&mut bench, 1_000, &all);
    assert_eq!(
        desktop(&bench),
        vec![(3, 0, 1280), (2, 1280, 1920), (1, 3200, 1920)]
    );
}

#[test]
fn a_set_used_again_counts_as_used_last() {
    let pair = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut first = named(&pair);
    stand_still(&mut first, GRACE);
    rescan(&mut first, 0, &[(7, Some(FULL_HD)), (8, None)]);
    stand_still(&mut first, GRACE);
    stand_still(&mut first, GRACE);
    let known = first.fake.remembered.last().unwrap().clone();
    assert_eq!(
        known
            .iter()
            .map(|set| set.members.len())
            .collect::<Vec<_>>(),
        [2, 1]
    );

    let mut second = Bench::with(GRACE, known);
    second.edids.insert(7, super::super::edid(77));
    second.edids.insert(8, super::super::edid(78));
    second.settle();
    let request = second.last_look();
    second.answer(&request, &pair);
    second.settle();
    assert!(second.fake.remembered.is_empty());
    stand_still(&mut second, GRACE);
    let known = second.fake.remembered.last().unwrap();
    assert_eq!(
        known
            .iter()
            .map(|set| set.members.len())
            .collect::<Vec<_>>(),
        [1, 2]
    );
}

#[test]
fn a_monitor_that_got_no_picture_has_no_spot() {
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40], &[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 2]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920)]);
}

#[test]
fn a_monitor_that_blinks_away_leaves_its_spot_empty_and_moves_nobody() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    let told = bench.fake.desktops.len();
    let kept = bench.fake.remembered.len();
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    rescan(&mut bench, 2_000, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    assert_eq!(bench.fake.desktops.len(), told);
    assert_eq!(bench.fake.remembered.len(), kept);
}

#[test]
fn when_a_place_is_given_up_the_others_close_the_gap() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    stand_still(&mut bench, GRACE);
    assert_eq!(desktop(&bench), vec![(2, 0, 1280)]);
    assert_eq!(bench.fake.desktops.last().unwrap(), &vec![(2, 0, 0, 1280)]);
    assert_eq!(bench.driver.lit.len(), 1);
}

#[test]
fn a_monitor_that_comes_back_after_its_place_was_given_up_gets_its_old_spot() {
    let mut bench = named(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    stand_still(&mut bench, GRACE);
    assert_eq!(bench.fake.remembered.len(), 1);
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    stand_still(&mut bench, GRACE);
    assert_eq!(desktop(&bench), vec![(2, 0, 1280)]);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(places(&bench), vec![1, 2, 3]);
    assert_eq!(desktop(&bench), vec![(3, 0, 1920), (2, 1920, 1280)]);

    let mut unsettled = named(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    rescan(&mut unsettled, 100, &[(7, None), (8, Some(HD))]);
    rescan(&mut unsettled, GRACE, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(places(&unsettled), vec![1, 2, 3]);
    assert_eq!(desktop(&unsettled), vec![(2, 0, 1280), (3, 1280, 1920)]);
}

#[test]
fn the_desktop_stays_while_the_display_is_taken_away() {
    let mut bench = Bench::lit(&[(7, Some(FULL_HD)), (8, Some(HD))]);
    let told = bench.fake.desktops.len();
    bench.later(100);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    bench.turn();
    assert!(bench.driver.cards[0].model.published().is_empty());
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    assert_eq!(bench.fake.desktops.len(), told);
}

#[test]
fn a_set_remembered_from_an_earlier_run_comes_back_as_it_was() {
    let both = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut first = Bench::lit(&[(7, None), (8, Some(HD))]);
    rescan(&mut first, 100, &both);
    assert_eq!(desktop(&first), vec![(1, 0, 1280), (2, 1280, 1920)]);
    stand_still(&mut first, bach_model::UNNAMED);
    let known = first.fake.remembered.last().unwrap().clone();

    let second = Bench::remembering(known, &both);
    assert_eq!(places(&second), vec![1, 2]);
    assert_eq!(desktop(&second), vec![(2, 0, 1280), (1, 1280, 1920)]);

    let without = Bench::lit(&both);
    assert_eq!(desktop(&without), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

const FOUR_K: (u32, u32) = (3840, 2160);

fn wish(name: &str, scale: Option<u32>, turn: Option<Turn>) -> Wish {
    Wish {
        name: name.to_string(),
        scale: scale.and_then(Scale::new),
        turn,
        mirror: None,
        mode: None,
        position: None,
        off: None,
        flipped: None,
    }
}

fn wishing(
    wishes: Vec<Wish>,
    millimetres: &[(u32, (u32, u32))],
    ports: &[(u32, Option<(u32, u32)>)],
) -> Bench {
    let mut bench = Bench::new();
    bench.driver.wish(wishes);
    bench.sizes = millimetres.iter().copied().collect();
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

fn sizes(bench: &Bench) -> Vec<(u64, u32, u32)> {
    let mut spots: Vec<_> = bench.driver.desktop().to_vec();
    spots.sort_by_key(|spot| spot.at);
    spots
        .iter()
        .map(|spot| (spot.place.0, spot.size.width, spot.size.height))
        .collect()
}

fn looks(bench: &Bench) -> Vec<(u64, u32, Turn, bool)> {
    bench
        .driver
        .looks()
        .iter()
        .map(|(place, look)| (place.0, look.scale.in_120ths(), look.turn, look.guessed))
        .collect()
}

#[test]
fn a_block_gives_its_monitor_its_scale_and_its_turn_on_the_desktop() {
    let bench = wishing(
        vec![
            wish("port:HDMI-A-7", Some(180), None),
            wish("port:HDMI-A-8", None, Some(Turn::Right)),
        ],
        &[],
        &[(7, Some(FULL_HD)), (8, Some(HD))],
    );
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);
    assert_eq!(
        looks(&bench),
        vec![(1, 180, Turn::Upright, false), (2, 120, Turn::Right, true)]
    );
    assert_eq!(
        bench.fake.desktops.last().unwrap(),
        &vec![(1, 0, 0, 1280), (2, 1280, 0, 720)]
    );
}

#[test]
fn a_monitor_without_a_block_gets_the_scale_bach_guesses_from_its_size() {
    let bench = wishing(
        Vec::new(),
        &[(7, (597, 336))],
        &[(7, Some(FOUR_K)), (8, Some(FOUR_K))],
    );
    assert_eq!(sizes(&bench), vec![(1, 2560, 1440), (2, 3840, 2160)]);
    assert_eq!(
        looks(&bench),
        vec![(1, 180, Turn::Upright, true), (2, 120, Turn::Upright, true)]
    );
    let shape = wishing(Vec::new(), &[(7, (160, 90))], &[(7, Some(FOUR_K))]);
    assert_eq!(sizes(&shape), vec![(1, 3840, 2160)]);
}

#[test]
fn a_block_that_only_turns_leaves_the_scale_to_the_guess_and_one_that_only_scales_does_not_turn() {
    let bench = wishing(
        vec![
            wish("port:HDMI-A-7", None, Some(Turn::Left)),
            wish("port:HDMI-A-8", Some(120), None),
        ],
        &[(7, (597, 336)), (8, (597, 336))],
        &[(7, Some(FOUR_K)), (8, Some(FOUR_K))],
    );
    assert_eq!(sizes(&bench), vec![(1, 1440, 2560), (2, 3840, 2160)]);
    assert_eq!(
        looks(&bench),
        vec![(1, 180, Turn::Left, true), (2, 120, Turn::Upright, false)]
    );
    let empty = wishing(
        vec![wish("port:HDMI-A-7", None, None)],
        &[(7, (597, 336))],
        &[(7, Some(FOUR_K))],
    );
    assert_eq!(sizes(&empty), vec![(1, 2560, 1440)]);
    assert_eq!(looks(&empty), vec![(1, 180, Turn::Upright, true)]);
}

#[test]
fn two_monitors_that_carry_one_name_both_obey_its_block() {
    let mut bench = Bench::new();
    bench
        .driver
        .wish(vec![wish("DEL-4242-77", Some(240), Some(Turn::UpsideDown))]);
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(sizes(&bench), vec![(1, 960, 540), (2, 960, 540)]);
}

#[test]
fn a_block_for_a_monitor_that_is_not_there_changes_nothing() {
    let bench = wishing(
        vec![
            wish("port:HDMI-A-9", Some(240), Some(Turn::Right)),
            wish("port:hdmi-a-7", Some(240), None),
            wish("HDMI-A-7", Some(240), None),
        ],
        &[],
        &[(7, Some(FULL_HD))],
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(looks(&bench), vec![(1, 120, Turn::Upright, true)]);
}

#[test]
fn bach_tells_the_name_of_a_monitor_once_and_the_black_box_never_gets_it() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::new();
    bench.driver.keep(journal.clone());
    bench
        .driver
        .wish(vec![wish("DEL-4242-77", Some(180), None)]);
    bench.edids.insert(7, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.settle();
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"DEL-4242-77\": scale 1.5 (from the settings), not turned",
            "place 2 is the monitor \"port:HDMI-A-8\": scale 1 (Bach's guess), not turned",
        ]
    );
    journal.record("end", "");
    let reading = memory.until("end");
    let written: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "look")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(
        written,
        vec![
            "place 1 scale_120 180 turn Upright guessed false",
            "place 2 scale_120 120 turn Upright guessed true",
        ]
    );
    assert!(
        reading
            .records
            .iter()
            .all(|record| !record.text.contains("4242-77") && !record.text.contains("port:"))
    );
    assert!(bench.fake.remarks.iter().all(|said| !said.contains("4242")));
}

#[test]
fn a_monitor_that_says_who_it_is_late_obeys_its_block_from_then_on() {
    let mut bench = Bench::new();
    bench
        .driver
        .wish(vec![wish("DEL-4242-77", Some(180), Some(Turn::Right))]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    bench.edids.insert(7, super::super::edid(77));
    rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    assert_eq!(sizes(&bench), vec![(1, 720, 1280)]);
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned",
            "place 1 is the monitor \"DEL-4242-77\": scale 1.5 (from the settings), turned right",
        ]
    );
}

#[test]
fn a_monitor_that_is_gone_for_good_leaves_no_scale_and_turn_behind() {
    let mut bench = wishing(
        vec![wish("port:HDMI-A-8", Some(240), None)],
        &[],
        &[(7, Some(FULL_HD)), (8, Some(HD))],
    );
    assert_eq!(
        looks(&bench),
        vec![
            (1, 120, Turn::Upright, true),
            (2, 240, Turn::Upright, false)
        ]
    );
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, None)]);
    assert_eq!(looks(&bench).len(), 2);
    stand_still(&mut bench, GRACE + 100);
    assert_eq!(looks(&bench), vec![(1, 120, Turn::Upright, true)]);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
}

#[test]
fn the_display_knows_how_a_screen_is_turned_before_it_lights_it() {
    let bench = wishing(
        vec![
            wish("port:HDMI-A-8", Some(180), Some(Turn::Right)),
            wish("port:HDMI-A-9", None, Some(Turn::Left)),
        ],
        &[],
        &[(7, Some(FULL_HD)), (8, Some(HD))],
    );
    assert_eq!(bench.fake.turns, vec![(7, Turn::Upright), (8, Turn::Right)]);
    assert_eq!(bench.fake.turns_when_lit.len(), 2);
    assert!(
        bench
            .fake
            .turns_when_lit
            .iter()
            .all(|known| known == &bench.fake.turns)
    );
}

#[test]
fn the_display_knows_which_screen_is_flipped_before_it_lights_it_and_says_so() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::new();
    bench.driver.keep(journal.clone());
    bench.driver.wish(vec![
        Wish {
            flipped: Some(true),
            ..wish("port:HDMI-A-8", None, Some(Turn::Right))
        },
        Wish {
            flipped: Some(false),
            ..wish("port:HDMI-A-7", None, None)
        },
    ]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, Some(HD))]);
    bench.settle();
    assert_eq!(bench.fake.flips, vec![8]);
    assert_eq!(bench.fake.flips_when_lit, vec![vec![8], vec![8]]);
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned",
            "place 2 is the monitor \"port:HDMI-A-8\": scale 1 (Bach's guess), turned right, flipped",
        ]
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 720, 1280)]);
    journal.record("end", "");
    let reading = memory.until("end");
    let written: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "look")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(
        written,
        vec![
            "place 1 scale_120 120 turn Upright guessed true",
            "place 2 scale_120 120 turn Right flipped guessed true",
        ]
    );
}

#[test]
fn a_mirror_is_flipped_by_its_own_block_and_not_by_that_of_the_monitor_it_copies() {
    let bench = wishing(
        vec![
            Wish {
                flipped: Some(true),
                ..wish("port:HDMI-A-7", None, None)
            },
            mirror("port:HDMI-A-8", "port:HDMI-A-7", None),
        ],
        &[],
        &BOTH,
    );
    assert_eq!(bench.fake.flips, vec![7]);
    assert_eq!(
        bench.fake.told[1],
        "place 2 is the monitor \"port:HDMI-A-8\": mirrors place 1, not turned"
    );

    let bench = wishing(
        vec![Wish {
            flipped: Some(true),
            ..mirror("port:HDMI-A-8", "port:HDMI-A-7", None)
        }],
        &[],
        &BOTH,
    );
    assert_eq!(bench.fake.flips, vec![8]);
    assert_eq!(
        bench.fake.told[1],
        "place 2 is the monitor \"port:HDMI-A-8\": mirrors place 1, not turned, flipped"
    );
}

#[test]
fn a_monitor_that_says_who_it_is_late_is_turned_from_then_on() {
    let mut bench = Bench::new();
    bench
        .driver
        .wish(vec![wish("DEL-4242-77", None, Some(Turn::UpsideDown))]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(bench.fake.turns, vec![(7, Turn::Upright)]);
    bench.edids.insert(7, super::super::edid(77));
    rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    assert_eq!(bench.fake.turns, vec![(7, Turn::UpsideDown)]);
    rescan(&mut bench, 100, &[(7, None)]);
    assert_eq!(bench.fake.turns, Vec::new());
}

fn mirror(name: &str, copied: &str, turn: Option<Turn>) -> Wish {
    Wish {
        name: name.to_string(),
        scale: None,
        turn,
        mirror: Some(copied.to_string()),
        mode: None,
        position: None,
        off: None,
        flipped: None,
    }
}

fn shown(bench: &Bench) -> Vec<(u64, Shows)> {
    bench
        .driver
        .looks()
        .iter()
        .map(|(place, look)| (place.0, look.shows))
        .collect()
}

const BOTH: [(u32, Option<(u32, u32)>); 2] = [(7, Some(FULL_HD)), (8, Some(HD))];

fn eight_mirrors_seven() -> Bench {
    wishing(
        vec![mirror("port:HDMI-A-8", "port:HDMI-A-7", Some(Turn::Right))],
        &[],
        &BOTH,
    )
}

#[test]
fn a_monitor_that_mirrors_takes_no_spot_and_the_display_is_told_what_it_copies() {
    let bench = eight_mirrors_seven();
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.desktops, vec![vec![(1, 0, 0, 1920)]]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    assert_eq!(bench.fake.copies_told, 1);
    assert_eq!(
        shown(&bench),
        vec![(1, Shows::Own), (2, Shows::Copy(PlaceId(1)))]
    );
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned",
            "place 2 is the monitor \"port:HDMI-A-8\": mirrors place 1, turned right",
        ]
    );
    assert_eq!(bench.driver.cards[0].model.published().len(), 2);
}

#[test]
fn the_display_knows_what_a_mirror_copies_before_it_lights_it() {
    let bench = eight_mirrors_seven();
    assert_eq!(
        bench.fake.lit_as,
        vec![(7, Some(1)), (8, Some(2))],
        "the monitor that is copied was lit first"
    );
    assert_eq!(
        bench.fake.copies_when_lit,
        vec![vec![], vec![(8, 1, 1920, 1080)]]
    );
}

#[test]
fn the_copied_picture_is_as_big_as_the_copied_screen_is_on_the_desktop() {
    let bench = wishing(
        vec![
            wish("port:HDMI-A-7", Some(180), Some(Turn::Left)),
            mirror("port:HDMI-A-8", "port:HDMI-A-7", None),
        ],
        &[],
        &BOTH,
    );
    assert_eq!(sizes(&bench), vec![(1, 720, 1280)]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 720, 1280)]);
}

#[test]
fn a_mirror_whose_monitor_is_not_there_is_an_ordinary_screen_until_it_comes() {
    let mut bench = wishing(
        vec![mirror("port:HDMI-A-8", "port:HDMI-A-7", Some(Turn::Right))],
        &[],
        &[(8, Some(HD))],
    );
    assert_eq!(sizes(&bench), vec![(1, 720, 1280)]);
    assert_eq!(shown(&bench), vec![(1, Shows::Own)]);
    assert_eq!(bench.fake.copies_told, 0);

    rescan(&mut bench, 100, &BOTH);
    assert_eq!(sizes(&bench), vec![(2, 1920, 1080)]);
    assert_eq!(bench.fake.copies, vec![(8, 2, 1920, 1080)]);
    assert_eq!(
        shown(&bench),
        vec![(1, Shows::Copy(PlaceId(2))), (2, Shows::Own)]
    );
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"port:HDMI-A-8\": scale 1 (Bach's guess), turned right",
            "place 2 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned",
            "place 1 is the monitor \"port:HDMI-A-8\": mirrors place 2, turned right",
        ]
    );
}

#[test]
fn a_mirror_goes_on_copying_a_monitor_that_is_held_and_is_ordinary_once_its_place_is_closed() {
    let mut bench = eight_mirrors_seven();
    let told = bench.fake.told.len();
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    stand_still(&mut bench, GRACE - 1);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    assert_eq!(bench.fake.copies_told, 1);
    assert_eq!(bench.fake.told.len(), told);

    stand_still(&mut bench, 1);
    assert_eq!(sizes(&bench), vec![(2, 720, 1280)]);
    assert_eq!(bench.fake.copies, vec![]);
    assert_eq!(bench.fake.copies_told, 2);
    assert_eq!(shown(&bench), vec![(2, Shows::Own)]);
    assert_eq!(
        bench.fake.told[told..],
        ["place 2 is the monitor \"port:HDMI-A-8\": scale 1 (Bach's guess), turned right"]
    );
}

#[test]
fn a_monitor_that_is_back_within_the_grace_period_is_copied_as_before() {
    let mut bench = eight_mirrors_seven();
    let told = bench.fake.told.len();
    rescan(&mut bench, 100, &[(7, None), (8, Some(HD))]);
    rescan(&mut bench, 1_000, &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.desktops, vec![vec![(1, 0, 0, 1920)]]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    assert_eq!(bench.fake.copies_told, 1);
    assert_eq!(bench.fake.told.len(), told);
}

#[test]
fn a_mirror_that_leaves_and_comes_back_never_touches_the_desktop() {
    let mut bench = eight_mirrors_seven();
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, None)]);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.copies, vec![]);
    rescan(&mut bench, 1_000, &BOTH);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, None)]);
    stand_still(&mut bench, 10 * GRACE);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    assert_eq!(
        shown(&bench),
        vec![(1, Shows::Own), (3, Shows::Copy(PlaceId(1)))]
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.desktops, vec![vec![(1, 0, 0, 1920)]]);
}

#[test]
fn a_mirror_is_not_part_of_the_set_bach_remembers() {
    let mut bench = Bench::new();
    bench.driver.wish(vec![mirror(
        "port:HDMI-A-8",
        "DEL-4242-77",
        Some(Turn::Right),
    )]);
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(9, super::super::edid(79));
    bench.settle();
    let request = bench.last_look();
    let three = [(7, Some(FULL_HD)), (8, Some(HD)), (9, Some(HD))];
    bench.answer_with(&request, &[40, 41, 42], &three);
    bench.settle();
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (3, 1280, 720)]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    bench.later(GRACE);
    tick(&mut bench);
    let known = bench.fake.remembered.last().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].members.len(), 2);
}

#[test]
fn a_monitor_that_says_who_it_is_late_is_copied_from_then_on() {
    let mut bench = Bench::new();
    bench
        .driver
        .wish(vec![mirror("port:HDMI-A-8", "DEL-4242-77", None)]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
    assert_eq!(bench.fake.copies_told, 0);
    bench.edids.insert(7, super::super::edid(77));
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    assert_eq!(
        bench.fake.told.last().unwrap(),
        "place 2 is the monitor \"port:HDMI-A-8\": mirrors place 1, not turned"
    );
}

#[test]
fn of_two_monitors_with_the_name_the_lower_place_is_copied_and_both_keep_their_spots() {
    let mut bench = Bench::new();
    bench
        .driver
        .wish(vec![mirror("port:HDMI-A-7", "DEL-4242-77", None)]);
    bench.edids.insert(8, super::super::edid(77));
    bench.edids.insert(9, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    let three = [(7, Some(HD)), (8, Some(FULL_HD)), (9, Some(FULL_HD))];
    bench.answer_with(&request, &[40, 41, 42], &three);
    bench.settle();
    assert_eq!(
        shown(&bench),
        vec![
            (1, Shows::Copy(PlaceId(2))),
            (2, Shows::Own),
            (3, Shows::Own)
        ]
    );
    assert_eq!(sizes(&bench), vec![(2, 1920, 1080), (3, 1920, 1080)]);
    assert_eq!(bench.fake.copies, vec![(7, 2, 1920, 1080)]);
}

#[test]
fn a_mirror_of_a_monitor_that_mirrors_shows_its_own_picture() {
    let bench = wishing(
        vec![
            mirror("port:HDMI-A-7", "port:HDMI-A-8", None),
            mirror("port:HDMI-A-8", "port:HDMI-A-7", None),
        ],
        &[],
        &BOTH,
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
    assert_eq!(bench.fake.copies_told, 0);
    assert_eq!(shown(&bench), vec![(1, Shows::Own), (2, Shows::Own)]);
}

#[test]
fn the_black_box_tells_a_mirror_by_places_and_never_by_a_name() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::new();
    bench.driver.keep(journal.clone());
    bench.driver.wish(vec![mirror(
        "port:HDMI-A-8",
        "DEL-4242-77",
        Some(Turn::Right),
    )]);
    bench.edids.insert(7, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    journal.record("end", "");
    let reading = memory.until("end");
    let written: Vec<&str> = reading
        .records
        .iter()
        .filter(|record| record.kind == "look")
        .map(|record| record.text.as_str())
        .collect();
    assert_eq!(
        written,
        [
            "place 1 scale_120 120 turn Upright guessed true",
            "place 2 mirrors 1 turn Right"
        ]
    );
    assert!(
        reading
            .records
            .iter()
            .all(|record| !record.text.contains("4242-77") && !record.text.contains("port:"))
    );
}

#[test]
fn a_scale_is_told_the_way_the_settings_file_writes_it() {
    for (text, in_120ths) in bach_config::SCALES {
        let look = Look {
            scale: Scale::new(in_120ths).unwrap(),
            turn: Turn::Upright,
            flipped: false,
            guessed: false,
            shows: Shows::Own,
        };
        assert_eq!(scale_as_written(look), text);
    }
    assert_eq!(
        [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown].map(turn_as_written),
        [None, Some("right"), Some("left"), Some("upside-down")]
    );
    assert_eq!(
        bach_config::TURNS.map(|(text, _)| text),
        ["right", "left", "upside-down"]
    );
}

const SEVEN: &str = "port:HDMI-A-7";
const EIGHT: &str = "port:HDMI-A-8";

fn plain(name: &str) -> Wish {
    wish(name, None, None)
}

fn sized(name: &str, mode: (u32, u32), hz: Option<u32>) -> Wish {
    Wish {
        mode: Some(Wanted {
            width: mode.0,
            height: mode.1,
            refresh_mhz: hz.map(|hz| hz * 1_000),
        }),
        ..plain(name)
    }
}

fn placed_at(name: &str, x: i32, y: i32) -> Wish {
    Wish {
        position: Some(bach_model::Point { x, y }),
        ..plain(name)
    }
}

fn off(name: &str) -> Wish {
    Wish {
        off: Some(true),
        ..plain(name)
    }
}

fn wishing_more(
    wishes: Vec<Wish>,
    more: &[(u32, &[(u32, u32)])],
    ports: &[(u32, Option<(u32, u32)>)],
) -> Bench {
    let mut bench = Bench::new();
    bench.driver.wish(wishes);
    bench.more = more
        .iter()
        .map(|(id, modes)| (*id, modes.to_vec()))
        .collect();
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

fn lights(bench: &Bench) -> Vec<(u32, (u32, u32))> {
    bench
        .fake
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Light(connector, _, mode) => Some((*connector, *mode)),
            _ => None,
        })
        .collect()
}

fn told_about(bench: &Bench, what: &str) -> Vec<String> {
    let told = bench.fake.told.iter();
    told.filter(|line| line.contains(what)).cloned().collect()
}

#[test]
fn a_monitor_is_lit_with_the_mode_its_block_wants() {
    let bench = wishing_more(
        vec![sized(SEVEN, HD, None)],
        &[(7, &[FOUR_K, HD, (1024, 768)])],
        &[(7, Some(FULL_HD)), (8, Some(FULL_HD))],
    );
    assert_eq!(lights(&bench), vec![(7, HD), (8, FULL_HD)]);
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 1920, 1080)]);
    assert_eq!(told_about(&bench, "has no mode"), Vec::<String>::new());

    let exact = wishing_more(
        vec![sized(SEVEN, FOUR_K, Some(60))],
        &[(7, &[FOUR_K, HD])],
        &[(7, Some(FULL_HD))],
    );
    assert_eq!(lights(&exact), vec![(7, FOUR_K)]);
    assert_eq!(told_about(&exact, "has no mode"), Vec::<String>::new());
}

#[test]
fn a_mode_the_monitor_lacks_gives_the_closest_and_bach_says_so_once() {
    let mut bench = wishing_more(
        vec![
            sized(SEVEN, (2560, 1440), Some(144)),
            sized(EIGHT, HD, Some(75)),
        ],
        &[(7, &[HD]), (8, &[HD])],
        &[(7, Some(FULL_HD)), (8, Some(FULL_HD))],
    );
    assert_eq!(lights(&bench), vec![(7, FULL_HD), (8, HD)]);
    let said = vec![
            "the monitor \"port:HDMI-A-7\" (place 1) has no mode of 2560x1440; it gets 1920x1080 at 60 Hz, its own best mode".to_string(),
            "the monitor \"port:HDMI-A-8\" (place 2) has no mode 1280x720 at 75 Hz; it gets 1280x720 at 60 Hz, the nearest rate at that size".to_string(),
        ];
    assert_eq!(told_about(&bench, "has no mode"), said);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD)), (8, Some(FULL_HD))]);
    assert_eq!(told_about(&bench, "has no mode"), said);
    assert_eq!(lights(&bench), vec![(7, FULL_HD), (8, HD)]);
}

#[test]
fn a_wanted_mode_the_display_refuses_steps_down_and_never_up() {
    let mut bench = Bench::new();
    bench.driver.wish(vec![sized(SEVEN, FULL_HD, None)]);
    bench.more = BTreeMap::from([(7, vec![FULL_HD, HD])]);
    bench.fake.too_much = vec![FULL_HD];
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FOUR_K))]);
    bench.settle();
    assert_eq!(lights(&bench), vec![(7, FULL_HD), (7, HD)]);
    assert_eq!(sizes(&bench), vec![(1, 1280, 720)]);
}

#[test]
fn rates_are_written_the_way_a_person_writes_them() {
    assert_eq!(hertz(60_000), "60");
    assert_eq!(hertz(59_940), "59.94");
    assert_eq!(hertz(143_998), "143.998");
    assert_eq!(hertz(120_500), "120.5");
    assert_eq!(hertz(1_005), "1.005");
}

#[test]
fn a_monitor_the_settings_switch_off_stays_dark_and_takes_no_spot() {
    let mut bench = wishing(vec![off(EIGHT)], &[], &BOTH);
    assert_eq!(lights(&bench), vec![(7, FULL_HD)]);
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    let sizes_of = |bench: &Bench, connector| {
        bench
            .driver
            .modes_of(ONE.socket(ConnectorId(connector)))
            .iter()
            .map(|mode| (mode.width, mode.height))
            .collect::<Vec<_>>()
    };
    assert_eq!(sizes_of(&bench, 8), vec![HD]);
    assert_eq!(sizes_of(&bench, 7), vec![FULL_HD]);
    assert_eq!(sizes_of(&bench, 9), Vec::<(u32, u32)>::new());
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    assert_eq!(
        bench.fake.told,
        vec![
            "place 2 is the monitor \"port:HDMI-A-8\": switched off by the settings",
            "place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned",
        ]
    );
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(bench.fake.told.len(), 2);
    assert_eq!(lights(&bench), vec![(7, FULL_HD)]);
}

#[test]
fn the_settings_never_switch_off_the_last_screen() {
    let mut both_off = wishing(vec![off(SEVEN), off(EIGHT)], &[], &BOTH);
    rescan(&mut both_off, 100, &BOTH);
    assert_eq!(lights(&both_off), vec![(7, FULL_HD)]);
    assert_eq!(sizes(&both_off), vec![(1, 1920, 1080)]);
    assert_eq!(
        told_about(&both_off, "stays on"),
        vec![
            "the settings switch off every monitor that can show a picture; the monitor \"port:HDMI-A-7\" (place 1) stays on"
        ]
    );
    assert_eq!(
        told_about(&both_off, "switched off"),
        vec!["place 2 is the monitor \"port:HDMI-A-8\": switched off by the settings"]
    );

    let alone = wishing(vec![off(SEVEN), off(EIGHT)], &[], &[(8, Some(HD))]);
    assert_eq!(lights(&alone), vec![(8, HD)]);
    assert_eq!(told_about(&alone, "stays on").len(), 1);
    assert_eq!(told_about(&alone, "switched off"), Vec::<String>::new());
}

#[test]
fn a_switched_off_monitor_comes_on_when_the_last_other_one_is_given_up_and_not_before() {
    let mut bench = wishing(vec![off(SEVEN)], &[], &BOTH);
    assert_eq!(lights(&bench), vec![(8, HD)]);

    rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    assert_eq!(lights(&bench), vec![(8, HD)], "the other is only held");
    assert_eq!(told_about(&bench, "stays on"), Vec::<String>::new());

    let unplugged = bench.now();
    for _ in 0..3 {
        let request = reread_due(&mut bench).unwrap();
        bench.answer(&request, &[(7, Some(FULL_HD))]);
        bench.settle();
    }
    let waited = bench.now().duration_since(unplugged).as_millis();
    let waited = u64::try_from(waited).unwrap();
    assert!(waited < GRACE);
    assert_eq!(lights(&bench), vec![(8, HD)], "the other is still held");

    let looks = bench.fake.looks().len();
    bench.later(GRACE - waited);
    tick(&mut bench);
    bench.settle();
    let request = bench.fake.looks().get(looks).cloned();
    let request = request.expect("a place that is given up makes Bach look again");
    bench.answer(&request, &[(7, Some(FULL_HD))]);
    bench.settle();
    assert_eq!(lights(&bench), vec![(8, HD), (7, FULL_HD)]);
    assert_eq!(
        told_about(&bench, "stays on"),
        vec![
            "the settings switch off every monitor that can show a picture; the monitor \"port:HDMI-A-7\" (place 1) stays on"
        ]
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);

    rescan(&mut bench, 100, &BOTH);
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    assert_eq!(sizes(&bench), vec![(3, 1280, 720)]);
    assert_eq!(lights(&bench).last(), Some(&(8, HD)));
}

const PANEL: &str = "port:eDP-7";
const PANEL_ALONE: [(u32, Option<(u32, u32)>); 1] = [(7, Some(FULL_HD))];
const DARK_UNDER_THE_LID: &str =
    "place 1 is the monitor \"port:eDP-7\": dark, because the lid is closed";

fn laptop(wishes: Vec<Wish>, ports: &[(u32, Option<(u32, u32)>)]) -> Bench {
    let mut bench = Bench::new();
    bench.kinds = BTreeMap::from([(7, 14)]);
    bench.driver.wish(wishes);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

fn lid(bench: &mut Bench, closed: bool) {
    bench.later(10);
    let now = bench.now();
    bench.driver.lid(&mut bench.fake, closed, now);
    bench.settle();
    bench.looked();
}

fn waits_out_the_grace(bench: &mut Bench, ports: &[(u32, Option<(u32, u32)>)]) {
    bench.later(GRACE);
    tick(bench);
    assert!(
        !bench.driver.dark_under_the_lid(),
        "nothing is decided before the next look"
    );
    bench.settle();
    assert!(!bench.driver.dark_under_the_lid());
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
}

fn published(bench: &Bench) -> usize {
    bench.driver.cards[0].model.published().len()
}

#[test]
fn a_closed_lid_makes_the_laptops_own_panel_dark_and_an_opened_one_lights_it_where_it_was() {
    let mut bench = laptop(Vec::new(), &BOTH);
    stand_still(&mut bench, bach_model::UNNAMED);
    let before = desktop(&bench);
    lid(&mut bench, false);
    assert_eq!(lights(&bench), vec![(7, FULL_HD), (8, HD)]);
    assert_eq!(bench.driver.lid_told(), None);

    lid(&mut bench, true);
    assert_eq!(sizes(&bench), vec![(2, 1280, 720)]);
    assert_eq!(published(&bench), 1);
    assert_eq!(told_about(&bench, "lid"), [LID_CLOSED, DARK_UNDER_THE_LID]);
    assert_eq!(bench.driver.lid_told(), Some(vec![1]));
    assert!(!bench.driver.dark_under_the_lid());
    let standing = |bench: &Bench| bench.driver.monitors_told()[0].standing;
    assert_eq!(standing(&bench), LID_STANDING);

    lid(&mut bench, true);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(told_about(&bench, "lid").len(), 2, "said once");

    lid(&mut bench, false);
    assert_eq!(desktop(&bench), before);
    assert_eq!(lights(&bench), vec![(7, FULL_HD), (8, HD), (7, FULL_HD)]);
    assert_eq!(standing(&bench), LIT);
    assert_eq!(bench.driver.lid_told(), None);
}

#[test]
fn a_closed_lid_makes_the_only_screen_dark_unless_the_settings_keep_it_lit() {
    let mut bench = laptop(Vec::new(), &PANEL_ALONE);
    lid(&mut bench, true);
    assert_eq!(published(&bench), 0);
    assert!(bench.driver.dark_under_the_lid());
    lid(&mut bench, false);
    assert_eq!(published(&bench), 1);
    assert!(!bench.driver.dark_under_the_lid());

    let mut kept = laptop(Vec::new(), &PANEL_ALONE);
    kept.driver.keeps_the_panel_lit_when_alone(true);
    lid(&mut kept, true);
    assert_eq!(lights(&kept), vec![(7, FULL_HD)]);
    assert_eq!(published(&kept), 1);
    assert_eq!(kept.driver.lid_told(), Some(Vec::new()));
    assert!(!kept.driver.dark_under_the_lid());

    rescan(&mut kept, 100, &BOTH);
    assert_eq!(sizes(&kept), vec![(2, 1280, 720)]);
    assert_eq!(kept.driver.lid_told(), Some(vec![1]));

    rescan(&mut kept, 100, &PANEL_ALONE);
    assert_eq!(
        lights(&kept).last(),
        Some(&(8, HD)),
        "the other is only held"
    );
    waits_out_the_grace(&mut kept, &PANEL_ALONE);
    assert_eq!(lights(&kept).last(), Some(&(7, FULL_HD)));
    assert_eq!(kept.driver.lid_told(), Some(Vec::new()));
}

#[test]
fn under_a_closed_lid_the_last_other_monitor_leaves_all_dark_only_after_the_grace_period() {
    let mut bench = laptop(Vec::new(), &BOTH);
    assert!(!bench.driver.docked(), "no lid was heard of");
    lid(&mut bench, true);
    assert!(bench.driver.docked());
    rescan(&mut bench, 100, &PANEL_ALONE);
    assert!(bench.driver.docked());
    assert!(!bench.driver.dark_under_the_lid());
    waits_out_the_grace(&mut bench, &PANEL_ALONE);
    assert!(!bench.driver.docked());
    assert!(bench.driver.dark_under_the_lid());
    assert_eq!(published(&bench), 0);
}

#[test]
fn a_monitor_the_settings_switch_off_comes_on_when_the_lid_leaves_no_other() {
    let mut bench = laptop(vec![off(EIGHT)], &BOTH);
    assert_eq!(lights(&bench), vec![(7, FULL_HD)]);
    lid(&mut bench, true);
    assert_eq!(sizes(&bench), vec![(2, 1280, 720)]);
    assert!(!bench.driver.dark_under_the_lid());
    assert_eq!(told_about(&bench, "stays on").len(), 1);
    lid(&mut bench, false);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
}

#[test]
fn a_panel_the_settings_switch_off_is_said_to_be_so_again_once_the_lid_opens() {
    let mut bench = laptop(vec![off(PANEL)], &BOTH);
    lid(&mut bench, true);
    lid(&mut bench, false);
    assert_eq!(
        told_about(&bench, "place 1 is"),
        [
            "place 1 is the monitor \"port:eDP-7\": switched off by the settings",
            DARK_UNDER_THE_LID,
            "place 1 is the monitor \"port:eDP-7\": switched off by the settings",
        ]
    );
    assert_eq!(lights(&bench), vec![(8, HD)]);
}

#[test]
fn a_panel_under_a_closed_lid_is_not_switched_on_by_a_command() {
    let mut bench = laptop(Vec::new(), &BOTH);
    lid(&mut bench, true);
    let told = order(&mut bench, control::Who::Place(1), Setting::Off(false));
    assert!(
        told.contains(
            "the lid is closed; open it, and ask again if the monitor of place 1 is dark then"
        ),
        "{told}"
    );
    assert_eq!(published(&bench), 1);
}

#[test]
fn a_mirror_of_a_switched_off_monitor_is_an_ordinary_screen() {
    let bench = wishing(vec![off(SEVEN), mirror(EIGHT, SEVEN, None)], &[], &BOTH);
    assert_eq!(lights(&bench), vec![(8, HD)]);
    assert_eq!(shown(&bench), vec![(2, Shows::Own)]);
    assert_eq!(sizes(&bench), vec![(2, 1280, 720)]);
    assert_eq!(bench.fake.copies, Vec::new());
}

fn seven_off_beside_an_eight_that_cannot_be_lit(bench: &mut Bench) {
    bench.driver.wish(vec![off(SEVEN)]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(lights(bench), vec![(7, FULL_HD)]);
    assert_eq!(sizes(bench), vec![(1, 1920, 1080)]);
    assert_eq!(
        told_about(bench, "stays on"),
        vec![
            "the settings switch off every monitor that can show a picture; the monitor \"port:HDMI-A-7\" (place 1) stays on"
        ]
    );
    assert_eq!(told_about(bench, "switched off"), Vec::<String>::new());
    let open: Vec<u64> = bench
        .driver
        .places
        .places()
        .iter()
        .map(|place| place.id.0)
        .collect();
    assert_eq!(open, vec![1, 2], "the other monitor keeps its place");

    rescan(bench, 100, &BOTH);
    assert_eq!(lights(bench), vec![(7, FULL_HD)]);
    assert_eq!(told_about(bench, "stays on").len(), 1, "said once");
}

fn eight_can_be_lit_and_seven_goes_dark(bench: &mut Bench) {
    rescan(bench, 100, &BOTH);
    assert_eq!(lights(bench), vec![(7, FULL_HD), (8, HD)]);
    assert_eq!(sizes(bench), vec![(2, 1280, 720)]);
    assert_eq!(
        told_about(bench, "switched off"),
        vec!["place 1 is the monitor \"port:HDMI-A-7\": switched off by the settings"]
    );
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
}

#[test]
fn a_monitor_without_a_mode_does_not_keep_the_switched_off_one_dark() {
    let mut bench = Bench::new();
    bench.bare = vec![8];
    seven_off_beside_an_eight_that_cannot_be_lit(&mut bench);
    bench.bare.clear();
    eight_can_be_lit_and_seven_goes_dark(&mut bench);
}

#[test]
fn a_monitor_no_controller_can_drive_does_not_keep_the_switched_off_one_dark() {
    let mut bench = Bench::new();
    bench.pipes.insert(8, Vec::new());
    seven_off_beside_an_eight_that_cannot_be_lit(&mut bench);
    bench.pipes.clear();
    eight_can_be_lit_and_seven_goes_dark(&mut bench);
}

#[test]
fn controllers_that_are_busy_for_a_moment_do_not_bring_the_switched_off_monitor_on() {
    let mut bench = Bench::new();
    bench.pipes.insert(7, vec![40]);
    bench.pipes.insert(8, vec![41]);
    bench.fake.blocked = vec![41];
    bench.driver.wish(vec![off(SEVEN)]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(lights(&bench), Vec::new());
    assert_eq!(told_about(&bench, "stays on"), Vec::<String>::new());
    assert_eq!(
        told_about(&bench, "switched off"),
        vec!["place 1 is the monitor \"port:HDMI-A-7\": switched off by the settings"]
    );

    bench.fake.blocked.clear();
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(lights(&bench), vec![(8, HD)]);
}

#[test]
fn when_all_are_switched_off_the_one_that_stays_on_is_one_that_can_be_lit() {
    let mut bench = Bench::new();
    bench.bare = vec![7];
    bench.driver.wish(vec![off(SEVEN), off(EIGHT)]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(lights(&bench), vec![(8, HD)]);
    assert_eq!(
        told_about(&bench, "stays on"),
        vec![
            "the settings switch off every monitor that can show a picture; the monitor \"port:HDMI-A-8\" (place 2) stays on"
        ]
    );
    assert_eq!(
        told_about(&bench, "switched off"),
        vec!["place 1 is the monitor \"port:HDMI-A-7\": switched off by the settings"]
    );

    rescan(&mut bench, 100, &[(8, Some(HD))]);
    let unplugged = bench.now();
    assert_eq!(bench.driver.places.places().len(), 2, "the other is held");
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    for _ in 0..3 {
        let request = reread_due(&mut bench).unwrap();
        bench.answer(&request, &[(8, Some(HD))]);
        bench.settle();
        assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    }
    let waited = bench.now().duration_since(unplugged).as_millis();
    let waited = u64::try_from(waited).unwrap();
    assert!(waited < GRACE);
    assert_eq!(
        bench.driver.places.places().len(),
        2,
        "the other is still held"
    );
    let looks = bench.fake.looks().len();
    bench.later(GRACE - waited);
    tick(&mut bench);
    bench.settle();
    let request = bench.fake.looks().get(looks).cloned().unwrap();
    bench.answer(&request, &[(8, Some(HD))]);
    bench.settle();
    assert_eq!(
        bench.driver.places.places().len(),
        1,
        "the other is given up"
    );
    assert_eq!(
        lights(&bench),
        vec![(8, HD)],
        "the picture was never taken away"
    );
    assert_eq!(told_about(&bench, "stays on").len(), 1);
    assert_eq!(told_about(&bench, "switched off").len(), 1);
}

#[test]
fn a_held_monitor_that_could_not_be_lit_does_not_switch_the_lit_one_off() {
    let mut bench = Bench::new();
    bench.bare = vec![8];
    seven_off_beside_an_eight_that_cannot_be_lit(&mut bench);

    rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    assert_eq!(bench.driver.places.places().len(), 2, "the other is held");
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    assert_eq!(lights(&bench), vec![(7, FULL_HD)]);
    assert_eq!(
        bench.fake.changes(),
        vec![Call::Reset, Call::Light(7, 40, FULL_HD)],
        "nothing but the one lighting"
    );

    bench.bare.clear();
    eight_can_be_lit_and_seven_goes_dark(&mut bench);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    assert_eq!(
        lights(&bench),
        vec![(7, FULL_HD), (8, HD)],
        "held after it could be lit, it counts"
    );
    assert_eq!(told_about(&bench, "stays on").len(), 1);
}

#[test]
fn a_switched_off_monitor_is_told_its_other_mode_only_when_it_comes_on() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::new();
    bench.driver.keep(journal.clone());
    bench.driver.wish(vec![Wish {
        off: Some(true),
        ..sized(SEVEN, (2560, 1440), None)
    }]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(lights(&bench), vec![(8, HD)]);
    assert_eq!(told_about(&bench, "has no mode"), Vec::<String>::new());
    journal.record("dark", "");
    let modes = |until: &str| {
        let reading = memory.until(until);
        let kept = reading
            .records
            .iter()
            .filter(|record| record.kind == "mode");
        kept.map(|record| record.text.clone())
            .collect::<Vec<String>>()
    };
    assert_eq!(modes("dark"), Vec::<String>::new());

    bench.bare = vec![8];
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(lights(&bench), vec![(8, HD), (7, FULL_HD)]);
    let said = vec![
            "the monitor \"port:HDMI-A-7\" (place 1) has no mode of 2560x1440; it gets 1920x1080 at 60 Hz, its own best mode".to_string(),
        ];
    assert_eq!(told_about(&bench, "has no mode"), said);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(told_about(&bench, "has no mode"), said, "said once");
    journal.record("lit", "");
    assert_eq!(
        modes("lit"),
        vec!["place 1 wanted 2560x1440 mhz None gets 1920x1080 mhz 60000 OtherSize"]
    );
}

#[test]
fn a_switched_off_monitor_that_asks_to_mirror_copies_nobody() {
    let wishes = vec![
        Wish {
            off: Some(true),
            ..mirror(SEVEN, EIGHT, None)
        },
        plain(EIGHT),
    ];
    let bench = wishing(wishes, &[], &BOTH);
    assert_eq!(lights(&bench), vec![(8, HD)]);
    assert_eq!(shown(&bench), vec![(2, Shows::Own)]);
    assert_eq!(bench.fake.copies, Vec::new());
    assert_eq!(told_about(&bench, "mirrors"), Vec::<String>::new());
}

#[test]
fn a_name_that_arrives_late_brings_its_block_with_it() {
    let mut bench = Bench::new();
    bench.driver.wish(vec![off("DEL-4242-77")]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(lights(&bench), vec![(7, FULL_HD), (8, HD)]);

    bench.edids.insert(7, super::super::edid(77));
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(bench.driver.cards[0].model.published().len(), 1);
    assert_eq!(sizes(&bench), vec![(2, 1280, 720)]);
    assert_eq!(
        told_about(&bench, "switched off"),
        vec!["place 1 is the monitor \"DEL-4242-77\": switched off by the settings"]
    );
    assert_eq!(bench.driver.names.len(), 2);
}

#[test]
fn the_name_of_a_place_goes_when_the_place_is_given_up() {
    let mut bench = wishing(vec![off(SEVEN)], &[], &BOTH);
    assert_eq!(bench.driver.names.len(), 2);
    rescan(&mut bench, 100, &[(8, Some(HD))]);
    assert_eq!(bench.driver.names.len(), 2, "held, so still known");
    bench.later(GRACE);
    tick(&mut bench);
    bench.settle();
    bench.looked();
    rescan(&mut bench, 100, &[(8, Some(HD))]);
    let names: Vec<u64> = bench
        .driver
        .names
        .iter()
        .map(|(place, _)| place.0)
        .collect();
    assert_eq!(names, vec![2]);
}

fn settings_change(bench: &mut Bench, wishes: Vec<Wish>, ports: &[(u32, Option<(u32, u32)>)]) {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    bench
        .driver
        .settings_changed(&mut bench.fake, wishes, Grace::Usual, now);
    bench.settle();
    let request = bench.fake.looks().get(looks).cloned();
    let request = request.expect("new settings make Bach look at the hardware");
    bench.answer(&request, ports);
    bench.settle();
}

fn acts(bench: &Bench) -> Vec<&Call> {
    let calls = bench.fake.calls.iter();
    calls
        .filter(|call| matches!(call, Call::Light(..) | Call::Off(_)))
        .collect()
}

#[test]
fn new_settings_make_bach_look_and_the_screens_follow_their_blocks() {
    let mut bench = wishing(vec![], &[], &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
    let told = bench.fake.told.len();
    let acted = acts(&bench).len();

    let turned = vec![wish(SEVEN, Some(180), Some(Turn::Right))];
    settings_change(&mut bench, turned.clone(), &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 720, 1280), (2, 1280, 720)]);
    assert_eq!(
        bench.fake.told[told..],
        ["place 1 is the monitor \"port:HDMI-A-7\": scale 1.5 (from the settings), turned right"]
    );
    assert_eq!(acts(&bench).len(), acted, "no screen is set up again");

    settings_change(&mut bench, turned, &BOTH);
    assert_eq!(
        bench.fake.told.len(),
        told + 1,
        "the same settings say nothing"
    );
    assert_eq!(acts(&bench).len(), acted);

    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
    assert_eq!(
        bench.fake.told[told + 1..],
        ["place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned"]
    );
}

#[test]
fn new_settings_switch_a_lit_screen_off_and_on_again() {
    let mut bench = wishing(vec![], &[], &BOTH);
    let acted = acts(&bench).len();
    settings_change(&mut bench, vec![off(SEVEN)], &BOTH);
    assert_eq!(acts(&bench)[acted..], [&Call::Off(41)]);
    assert_eq!(sizes(&bench), vec![(2, 1280, 720)]);
    assert_eq!(
        told_about(&bench, "switched off"),
        vec!["place 1 is the monitor \"port:HDMI-A-7\": switched off by the settings"]
    );
    assert_eq!(places(&bench), vec![1, 2], "it keeps its place");

    let told = bench.fake.told.len();
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(acts(&bench)[acted + 1..], [&Call::Light(7, 41, FULL_HD)]);
    assert_eq!(sizes(&bench), vec![(2, 1280, 720), (1, 1920, 1080)]);
    assert_eq!(
        bench.fake.told[told..],
        ["place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned"]
    );
}

#[test]
fn new_settings_change_the_mode_of_a_lit_screen_in_place() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    settings_change(&mut bench, vec![sized(SEVEN, HD, None)], &BOTH);
    assert_eq!(
        acts(&bench)[acted..],
        [&Call::Light(7, 41, HD)],
        "the screen is never switched off for it"
    );
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 1280, 720)]);
    assert_eq!(places(&bench), vec![1, 2]);

    settings_change(&mut bench, vec![sized(SEVEN, HD, None)], &BOTH);
    assert_eq!(
        acts(&bench).len(),
        acted + 1,
        "the same mode again changes nothing"
    );

    settings_change(&mut bench, vec![sized(SEVEN, (640, 480), None)], &BOTH);
    assert_eq!(
        acts(&bench)[acted + 1..],
        [&Call::Light(7, 41, FULL_HD)],
        "a size it lacks gives its own best mode"
    );
    assert_eq!(told_about(&bench, "has no mode of 640x480").len(), 1);
}

#[test]
fn new_settings_begin_and_end_a_mirror() {
    let mut bench = wishing(vec![], &[], &BOTH);
    let acted = acts(&bench).len();
    settings_change(&mut bench, vec![mirror(EIGHT, SEVEN, None)], &BOTH);
    let mut showing = shown(&bench);
    showing.sort_by_key(|(place, _)| *place);
    assert_eq!(showing, vec![(1, Shows::Own), (2, Shows::Copy(PlaceId(1)))]);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
    settings_change(&mut bench, vec![], &BOTH);
    let mut showing = shown(&bench);
    showing.sort_by_key(|(place, _)| *place);
    assert_eq!(showing, vec![(1, Shows::Own), (2, Shows::Own)]);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
    assert_eq!(acts(&bench).len(), acted, "no screen is set up again");
}

#[test]
fn new_settings_move_the_screens_and_positions_that_go_leave_them_standing() {
    let mut bench = wishing(vec![], &[], &BOTH);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    let swapped = vec![placed_at(SEVEN, 1280, 0), placed_at(EIGHT, 0, 0)];
    settings_change(&mut bench, swapped, &BOTH);
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);

    let overlapping = vec![placed_at(SEVEN, 0, 0), placed_at(EIGHT, 10, 10)];
    settings_change(&mut bench, overlapping, &BOTH);
    assert_eq!(told_about(&bench, "overlap").len(), 1);
}

#[test]
fn new_settings_that_ask_another_mode_of_a_screen_put_aside_start_it_afresh() {
    let seven = [(7, Some(FULL_HD))];
    let mut bench = Bench::new();
    bench.more = [(7, vec![HD])].into_iter().collect();
    let quick = Config::default().quick_retries;
    for _ in 0..quick + 2 {
        bench.fake.refuse(Call::Light(7, 40, FULL_HD));
    }
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &seven);
    bench.settle();
    for _ in 0..=quick {
        bench.later(Config::default().rescan_every);
        bench.settle();
        bench.looked();
    }
    let aside = bench.driver.monitors(|_| None);
    assert_eq!(aside[0].showing, control::Showing::PutAside);
    let tried = lights(&bench).len();

    settings_change(&mut bench, vec![sized(SEVEN, HD, None)], &seven);
    assert_eq!(lights(&bench).get(tried..), Some(&[(7, HD)][..]));
    let lit = bench.driver.monitors(|_| None);
    assert_eq!(lit_at(&lit[0]), Some(HD));
    assert_eq!(lit[0].failures, 0);
}

#[test]
fn a_new_grace_period_counts_for_the_monitors_that_leave_after_it() {
    let open = |bench: &Bench| -> Vec<u64> {
        let places = bench.driver.places.places().iter();
        places.map(|place| place.id.0).collect()
    };
    let mut bench = wishing(vec![], &[], &BOTH);
    rescan(&mut bench, 100, &[(7, Some(FULL_HD))]);
    bench.later(100);
    let now = bench.now();
    bench
        .driver
        .settings_changed(&mut bench.fake, Vec::new(), Grace::Set(10_000), now);
    bench.settle();
    bench.looked();
    bench.later(GRACE);
    tick(&mut bench);
    assert_eq!(open(&bench), vec![1], "it left under the old period");

    rescan(&mut bench, 100, &[]);
    bench.later(GRACE);
    tick(&mut bench);
    assert_eq!(open(&bench), vec![1], "this one left under the new period");
    bench.later(10_000 - GRACE);
    tick(&mut bench);
    assert_eq!(open(&bench), Vec::<u64>::new());
}

#[test]
fn positions_from_the_settings_place_the_screens_and_are_not_remembered() {
    let mut bench = wishing(
        vec![placed_at(SEVEN, 1280, 0), placed_at(EIGHT, 0, 360)],
        &[],
        &BOTH,
    );
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
    let spots: Vec<(u64, i32, i32)> = bench
        .driver
        .desktop()
        .iter()
        .map(|spot| (spot.place.0, spot.at.x, spot.at.y))
        .collect();
    assert_eq!(spots, vec![(1, 1280, 0), (2, 0, 360)]);
    assert_eq!(told_about(&bench, "position"), Vec::<String>::new());
    stand_still(&mut bench, GRACE + 1);
    assert_eq!(bench.fake.remembered, Vec::<Vec<Arrangement>>::new());
}

#[test]
fn positions_that_do_not_fit_together_are_not_obeyed_and_bach_says_which() {
    let mut overlapping = wishing(
        vec![placed_at(SEVEN, 0, 0), placed_at(EIGHT, 100, 100)],
        &[],
        &BOTH,
    );
    assert_eq!(desktop(&overlapping), vec![(1, 0, 1920), (2, 1920, 1280)]);
    let said = vec![
            "the positions the settings give the monitors \"port:HDMI-A-7\" (place 1) and \"port:HDMI-A-8\" (place 2) overlap; Bach obeys no position and arranges the screens itself".to_string(),
        ];
    assert_eq!(told_about(&overlapping, "position"), said);
    let three = [(7, Some(FULL_HD)), (8, Some(HD)), (9, Some(HD))];
    rescan_with_three(&mut overlapping, 100, &three);
    assert_eq!(
        desktop(&overlapping),
        vec![(1, 0, 1920), (2, 1920, 1280), (3, 3200, 1280)]
    );
    assert_eq!(told_about(&overlapping, "position"), said);

    let apart = wishing(
        vec![placed_at(SEVEN, 0, 0), placed_at(EIGHT, 5000, 0)],
        &[],
        &BOTH,
    );
    assert_eq!(desktop(&apart), vec![(1, 0, 1920), (2, 1920, 1280)]);
    assert_eq!(
        told_about(&apart, "position"),
        vec![
            "the position the settings give the monitor \"port:HDMI-A-8\" (place 2) leaves it apart from the others; Bach obeys no position and arranges the screens itself"
        ]
    );
}

#[test]
fn three_monitors_obey_a_file_that_switches_one_off_and_shapes_and_places_two() {
    let small = (800, 600);
    let own = (1024, 768);
    let bench = wishing_more(
        vec![
            off(SEVEN),
            Wish {
                position: Some(bach_model::Point { x: 1024, y: 0 }),
                ..sized(EIGHT, small, None)
            },
            Wish {
                position: Some(bach_model::Point { x: 0, y: 0 }),
                ..sized("port:HDMI-A-9", (1234, 567), None)
            },
        ],
        &[(8, &[small]), (9, &[small])],
        &[(7, Some(own)), (8, Some(own)), (9, Some(own))],
    );
    assert_eq!(lights(&bench), vec![(8, small), (9, own)]);
    assert_eq!(desktop(&bench), vec![(3, 0, 1024), (2, 1024, 800)]);
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"port:HDMI-A-7\": switched off by the settings",
            "the monitor \"port:HDMI-A-9\" (place 3) has no mode of 1234x567; it gets 1024x768 at 60 Hz, its own best mode",
            "place 2 is the monitor \"port:HDMI-A-8\": scale 1 (Bach's guess), not turned",
            "place 3 is the monitor \"port:HDMI-A-9\": scale 1 (Bach's guess), not turned",
        ]
    );
}

fn order(bench: &mut Bench, who: control::Who, setting: Setting) -> String {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    let answer = bench.driver.command(&mut bench.fake, now, &who, setting);
    bench.settle();
    if let Some(request) = bench.fake.looks().get(looks).cloned() {
        bench.answer(&request, &BOTH);
        bench.settle();
    }
    answer
}

fn as_seen(bench: &mut Bench, millis: u64) {
    bench.later(millis);
    tick(bench);
    bench.settle();
    if let Some(request) = bench.fake.looks().last().cloned()
        && bench.driver.cards[0].model.scanning()
    {
        bench.answer(&request, &BOTH);
        bench.settle();
    }
}

fn hd() -> Setting {
    Setting::Mode(Wanted {
        width: HD.0,
        height: HD.1,
        refresh_mhz: None,
    })
}

#[test]
fn a_mode_changed_with_bachctl_is_put_back_when_it_is_not_kept() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    let answer = order(&mut bench, control::Who::Place(1), hd());
    assert_eq!(
        answer,
        format!(
            "place 1 ({SEVEN}): mode 1280x720; it is put back in 15 s unless `bachctl keep` keeps it\n{}",
            control::DONE
        )
    );
    assert_eq!(acts(&bench)[acted..], [&Call::Light(7, 41, HD)]);
    assert_eq!(told_about(&bench, "bachctl changed place 1").len(), 1);
    assert_eq!(bench.driver.commanded(bench.now()).left_ms, Some(TRIAL_MS));

    as_seen(&mut bench, TRIAL_MS - 100);
    assert_eq!(acts(&bench).len(), acted + 1, "not before its time");
    as_seen(&mut bench, 100);
    assert_eq!(
        acts(&bench)[acted + 1..],
        [&Call::Light(7, 41, FULL_HD)],
        "the old mode comes back in place"
    );
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
    let now = bench.now();
    assert_eq!(
        bench.driver.keep_trial(&mut bench.fake, now),
        control::answered(NO_TRIAL)
    );
}

fn order_all(bench: &mut Bench, asked: &[(u32, Vec<Setting>)], test: bool) -> Result<(), String> {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    let asked: Vec<(Socket, Vec<Setting>)> = asked
        .iter()
        .map(|(connector, settings)| (ONE.socket(ConnectorId(*connector)), settings.clone()))
        .collect();
    let answer = bench
        .driver
        .screen_tool_asks(&mut bench.fake, now, asked, test);
    bench.settle();
    if let Some(request) = bench.fake.looks().get(looks).cloned() {
        bench.answer(&request, &BOTH);
        bench.settle();
    }
    answer
}

#[test]
fn a_screen_tool_changes_several_monitors_in_one_trial_or_none_of_them() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    let both = [(7, vec![hd()]), (8, vec![Setting::Turn(Turn::Right)])];
    assert_eq!(order_all(&mut bench, &both, true), Ok(()));
    assert_eq!(acts(&bench).len(), acted, "a test changes nothing");
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
    let lacking = Setting::Mode(Wanted {
        width: 1234,
        height: 567,
        refresh_mhz: None,
    });
    let refused = [(7, vec![hd()]), (8, vec![lacking])];
    assert!(order_all(&mut bench, &refused, false).is_err());
    assert!(order_all(&mut bench, &refused, true).is_err());
    assert!(order_all(&mut bench, &[(99, vec![hd()])], false).is_err());
    assert_eq!(
        acts(&bench).len(),
        acted,
        "a refused change changes nothing"
    );
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
    let before = bench.fake.looks().len();
    bench.later(100);
    bench.settle();
    if bench.fake.looks().len() > before {
        let request = bench.last_look();
        bench.answer(&request, &BOTH);
        bench.settle();
    }
    let looks = bench.fake.looks().len();
    let calls = bench.fake.calls.len();
    let now = bench.now();
    let empty = vec![
        (ONE.socket(ConnectorId(7)), vec![]),
        (ONE.socket(ConnectorId(8)), vec![]),
    ];
    assert_eq!(
        bench
            .driver
            .screen_tool_asks(&mut bench.fake, now, empty, false),
        Ok(())
    );
    bench.settle();
    assert_eq!(bench.driver.commanded(bench.now()).left_ms, None);
    assert_eq!(
        (bench.fake.looks().len(), bench.fake.calls.len()),
        (looks, calls),
        "nothing to change looks at nothing"
    );

    assert_eq!(order_all(&mut bench, &both, false), Ok(()));
    let commanded = bench.driver.commanded(bench.now());
    assert_eq!(commanded.settings.len(), 2);
    assert_eq!(commanded.left_ms, Some(TRIAL_MS));
    assert_eq!(
        acts(&bench)[acted..].first(),
        Some(&&Call::Light(7, 41, HD))
    );
    assert_eq!(told_about(&bench, "a screen tool changed place").len(), 2);
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);

    as_seen(&mut bench, TRIAL_MS);
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
}

#[test]
fn a_screen_tool_changes_one_monitor_beside_two_that_share_a_name() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(77));
    bench.settle();
    let three = [(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(FULL_HD))];
    let request = bench.last_look();
    bench.answer(&request, &three);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 2, 3]);
    let acted = acts(&bench).len();
    let twins = [
        (7, vec![Setting::Turn(Turn::Right)]),
        (8, vec![]),
        (9, vec![]),
    ];
    assert!(order_all(&mut bench, &twins, true).is_err());
    assert!(order_all(&mut bench, &twins, false).is_err());
    assert_eq!(acts(&bench).len(), acted);
    let panel = [
        (7, vec![]),
        (8, vec![]),
        (9, vec![Setting::Turn(Turn::Right)]),
    ];
    assert_eq!(order_all(&mut bench, &panel, true), Ok(()));
    assert_eq!(order_all(&mut bench, &panel, false), Ok(()));
    let commanded = bench.driver.commanded(bench.now());
    assert_eq!(commanded.settings.len(), 1);
    assert_eq!(commanded.left_ms, Some(TRIAL_MS));
}

#[test]
fn a_screen_tool_is_refused_when_bach_keeps_no_more_monitors_even_in_a_test() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    bench.driver.commanded = Commanded::remembered(
        (0..COMMANDED).map(|n| (format!("gone-{n}"), Setting::Turn(Turn::Right))),
    );
    let acted = acts(&bench).len();
    let both = [(7, vec![hd()]), (8, vec![Setting::Turn(Turn::Right)])];
    for test in [true, false] {
        assert!(order_all(&mut bench, &both, test).is_err(), "test {test}");
    }
    assert_eq!(acts(&bench).len(), acted);
    let commanded = bench.driver.commanded(bench.now());
    assert_eq!(commanded.settings.len(), COMMANDED);
    assert_eq!(commanded.left_ms, None);
}

fn told_number(bench: &Bench, place: u64) -> u64 {
    bench.driver.number_of(place).unwrap()
}

fn sets(monitor: u64, setting: Setting) -> changing::Asked {
    changing::Asked {
        monitor,
        what: What::Setting(setting),
    }
}

fn mirrors(monitor: u64, copied: u64) -> changing::Asked {
    changing::Asked {
        monitor,
        what: What::Mirror(copied),
    }
}

fn tries(bench: &mut Bench, tried: Tried) -> Result<Done, (Code, Option<usize>)> {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    let answer = bench.driver.tried(&mut bench.fake, now, tried);
    bench.settle();
    if let Some(request) = bench.fake.looks().get(looks).cloned() {
        bench.answer(&request, &BOTH);
        bench.settle();
    }
    answer.map_err(|no| (no.code, no.line))
}

fn changes(
    bench: &mut Bench,
    saw: Option<u64>,
    asked: &[changing::Asked],
) -> Result<Done, (Code, Option<usize>)> {
    let asked = asked.to_vec();
    tries(bench, Tried::Change { saw, asked })
}

fn trial_now(bench: &Bench) -> Option<(u64, u64)> {
    bench
        .driver
        .trial(bench.now())
        .map(|trial| (trial.number, trial.left))
}

fn lacking() -> Setting {
    Setting::Mode(Wanted {
        width: 1234,
        height: 567,
        refresh_mhz: None,
    })
}

#[test]
fn a_program_changes_several_monitors_in_one_trial_or_none_of_them() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    let (first, second) = (told_number(&bench, 1), told_number(&bench, 2));
    let turned = sets(second, Setting::Turn(Turn::Right));
    for (last, refused) in [
        (sets(second, lacking()), (Code::Setting, Some(3))),
        (sets(99, hd()), (Code::Monitor, Some(3))),
        (mirrors(second, 99), (Code::Monitor, Some(3))),
        (mirrors(second, second), (Code::Setting, Some(3))),
    ] {
        let asked = [sets(first, hd()), turned.clone(), last];
        assert_eq!(changes(&mut bench, None, &asked), Err(refused));
    }
    assert_eq!(trial_now(&bench), None);
    assert_eq!(acts(&bench).len(), acted, "nothing changed");
    assert_eq!(changes(&mut bench, None, &[]), Ok(Done::Changed(None)));
    assert_eq!(trial_now(&bench), None);

    let asked = [sets(first, hd()), turned];
    let answer = changes(&mut bench, None, &asked);
    let (number, left) = trial_now(&bench).unwrap();
    assert_eq!(answer, Ok(Done::Changed(Some(number))));
    assert_eq!(left, TRIAL_MS);
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);
    assert_eq!(told_about(&bench, "a program changed place").len(), 2);
    let written = bench.driver.commanded(bench.now()).settings;
    assert_eq!(written.len(), 2);
}

#[test]
fn a_program_joins_keeps_and_reverts_only_the_trial_it_saw() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let (first, second) = (told_number(&bench, 1), told_number(&bench, 2));
    let turned = |turn| [sets(second, Setting::Turn(turn))];
    assert!(changes(&mut bench, None, &[sets(first, hd())]).is_ok());
    let (seen, _) = trial_now(&bench).unwrap();
    let other = Err((Code::Trial, None));
    assert_eq!(changes(&mut bench, None, &turned(Turn::Right)), other);
    assert_eq!(
        changes(&mut bench, Some(seen + 1), &turned(Turn::Right)),
        other
    );
    assert_eq!(trial_now(&bench).unwrap().0, seen);
    let joined = changes(&mut bench, Some(seen), &turned(Turn::Right));
    let (now, _) = trial_now(&bench).unwrap();
    assert_ne!(now, seen);
    assert_eq!(joined, Ok(Done::Changed(Some(now))));
    bench.later(1_000);
    assert_eq!(
        changes(&mut bench, Some(now), &turned(Turn::Right)),
        Ok(Done::Changed(Some(now))),
        "the same again leaves the number as it is"
    );
    assert_eq!(trial_now(&bench), Some((now, TRIAL_MS)));
    assert_eq!(tries(&mut bench, Tried::Keep(seen)), other);
    assert_eq!(tries(&mut bench, Tried::Revert(seen)), other);
    assert_eq!(trial_now(&bench).unwrap().0, now, "the trial goes on");
    assert_eq!(tries(&mut bench, Tried::Keep(now)), Ok(Done::Settled));
    assert_eq!(trial_now(&bench), None);
    assert_eq!(bench.driver.commanded(bench.now()).settings.len(), 2);
    assert_eq!(tries(&mut bench, Tried::Keep(now)), other);

    assert!(changes(&mut bench, None, &turned(Turn::Left)).is_ok());
    let (again, _) = trial_now(&bench).unwrap();
    assert!(again > now);
    assert_eq!(
        changes(&mut bench, Some(again), &turned(Turn::Right)),
        Ok(Done::Changed(None)),
        "it is back at what was kept"
    );
    assert_eq!(trial_now(&bench), None);
    assert_eq!(tries(&mut bench, Tried::Keep(again)), other);

    assert!(changes(&mut bench, None, &turned(Turn::Left)).is_ok());
    let (last, _) = trial_now(&bench).unwrap();
    assert_eq!(tries(&mut bench, Tried::Revert(last)), Ok(Done::Settled));
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);

    assert!(changes(&mut bench, None, &turned(Turn::Left)).is_ok());
    let (late, _) = trial_now(&bench).unwrap();
    bench.later(TRIAL_MS);
    assert_eq!(tries(&mut bench, Tried::Keep(late)), other, "it ran out");
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);
}

#[test]
fn a_monitor_unplugged_a_moment_ago_is_refused_while_its_place_is_held() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let (first, second) = (told_number(&bench, 1), told_number(&bench, 2));
    bench.later(100);
    bench.driver.hotplug(ONE, bench.now());
    tick(&mut bench);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    assert_eq!(told_number(&bench, 2), second, "its place is held");
    let acted = acts(&bench).len();
    let time = bench.now();
    for gone in [
        sets(second, Setting::Turn(Turn::Right)),
        mirrors(first, second),
    ] {
        let asked = vec![sets(first, hd()), gone];
        let told = bench
            .driver
            .tried(&mut bench.fake, time, Tried::Change { saw: None, asked });
        assert_eq!(
            told.err().map(|no| (no.code, no.line)),
            Some((Code::Monitor, Some(2)))
        );
    }
    assert_eq!(trial_now(&bench), None);
    assert_eq!(acts(&bench).len(), acted, "nothing changed");
}

#[test]
fn a_trial_that_loses_a_monitor_is_kept_only_by_its_new_number() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let (first, second) = (told_number(&bench, 1), told_number(&bench, 2));
    let asked = [sets(second, Setting::Turn(Turn::Right)), sets(first, hd())];
    assert!(changes(&mut bench, None, &asked).is_ok());
    let (seen, _) = trial_now(&bench).unwrap();
    for wait in [100, GRACE] {
        bench.later(wait);
        bench.driver.hotplug(ONE, bench.now());
        tick(&mut bench);
        bench.settle();
        let request = bench.last_look();
        bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
        bench.settle();
    }
    let (now, left) = trial_now(&bench).unwrap();
    assert_ne!(now, seen);
    assert!(left < TRIAL_MS, "the same clock runs on");
    let time = bench.now();
    for (tried, answer) in [
        (Tried::Keep(seen), Some(Code::Trial)),
        (Tried::Revert(seen), Some(Code::Trial)),
        (
            Tried::Change {
                saw: Some(now),
                asked: vec![sets(second, Setting::Turn(Turn::Left))],
            },
            Some(Code::Monitor),
        ),
        (Tried::Keep(now), None),
    ] {
        let told = bench.driver.tried(&mut bench.fake, time, tried);
        assert_eq!(told.err().map(|no| no.code), answer);
    }
    assert_eq!(trial_now(&bench), None);
}

#[test]
fn whoever_asks_is_refused_two_monitors_with_one_name_also_as_what_is_copied() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(77));
    bench.settle();
    let three = [(7, Some(FULL_HD)), (8, Some(FULL_HD)), (9, Some(FULL_HD))];
    let request = bench.last_look();
    bench.answer(&request, &three);
    bench.settle();
    let ids: Vec<u64> = (1..=3).map(|place| told_number(&bench, place)).collect();
    let right = || Setting::Turn(Turn::Right);
    for asked in [
        [sets(ids[2], right()), sets(ids[0], right())],
        [sets(ids[2], right()), mirrors(ids[2], ids[1])],
    ] {
        assert_eq!(
            changes(&mut bench, None, &asked),
            Err((Code::Ambiguous, Some(2)))
        );
    }
    let twin = bench.driver.name(PlaceId(1)).unwrap().to_string();
    for (place, setting) in [(1, right()), (3, Setting::Mirror(Some(twin)))] {
        let (who, now) = (control::Who::Place(place), bench.now());
        let answer = (bench.driver).command(&mut bench.fake, now, &who, setting);
        let refused = "refused: more than one monitor is called";
        assert!(answer.starts_with(refused), "{answer}");
    }
    let both = [9, 7].map(|connector| (ONE.socket(ConnectorId(connector)), vec![right()]));
    let now = bench.now();
    let tool = (bench.driver).screen_tool_asks(&mut bench.fake, now, both.to_vec(), false);
    assert!(tool.is_err());
    assert_eq!(trial_now(&bench), None);
    assert!(changes(&mut bench, None, &[sets(ids[2], right())]).is_ok());
}

#[test]
fn a_program_mirrors_a_monitor_by_its_number() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let (first, second) = (told_number(&bench, 1), told_number(&bench, 2));
    assert!(changes(&mut bench, None, &[mirrors(second, first)]).is_ok());
    assert_eq!(
        bench.driver.commanded(bench.now()).settings[0].2,
        format!("mirror {SEVEN}")
    );
    assert_eq!(sizes(&bench).len(), 1);
}

#[test]
fn a_program_mirrors_the_monitor_it_numbers_whatever_the_file_names() {
    let mut bench = eight_copying_seven_by_its_own_name();
    bench.driver.give_names(vec![bach_config::Name {
        name: SEVENS_OWN.to_string(),
        monitors: vec![EIGHT.to_string()],
    }]);
    let (first, second) = (told_number(&bench, 1), told_number(&bench, 2));
    assert!(changes(&mut bench, None, &[mirrors(second, first)]).is_ok());
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
}

#[test]
fn a_program_is_refused_when_bach_keeps_no_more_monitors() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    bench.driver.commanded = Commanded::remembered(
        (0..COMMANDED).map(|n| (format!("gone-{n}"), Setting::Turn(Turn::Right))),
    );
    let first = told_number(&bench, 1);
    assert_eq!(
        changes(&mut bench, None, &[sets(first, hd())]),
        Err((Code::Full, None))
    );
    assert_eq!(trial_now(&bench), None);
}

#[test]
fn a_kept_change_stays_and_a_reverted_one_goes_at_once() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    order(&mut bench, control::Who::Named(SEVEN.to_string()), hd());
    let now = bench.now();
    assert_eq!(
        bench.driver.keep_trial(&mut bench.fake, now),
        control::answered(TRIAL_KEPT)
    );
    as_seen(&mut bench, TRIAL_MS * 2);
    assert_eq!(acts(&bench)[acted..], [&Call::Light(7, 41, HD)]);
    let kept = bench.driver.commanded(bench.now());
    assert_eq!(
        kept.settings,
        vec![(Some(1), SEVEN.to_string(), "mode 1280x720".to_string())]
    );
    assert_eq!(kept.left_ms, None);

    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Mode(Wanted {
            width: FULL_HD.0,
            height: FULL_HD.1,
            refresh_mhz: Some(60_000),
        }),
    );
    assert_eq!(acts(&bench)[acted + 1..], [&Call::Light(7, 41, FULL_HD)]);
    bench.later(1_000);
    let now = bench.now();
    assert_eq!(
        bench.driver.revert_trial(&mut bench.fake, now),
        control::answered(TRIAL_REVERTED)
    );
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(
        acts(&bench)[acted + 2..],
        [&Call::Light(7, 41, HD)],
        "back to the kept change, not to the file"
    );
    let now = bench.now();
    assert_eq!(
        bench.driver.revert_trial(&mut bench.fake, now),
        control::answered(NO_TRIAL)
    );
}

#[test]
fn a_change_bach_cannot_make_is_refused_and_starts_no_trial() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    let lacking = order(
        &mut bench,
        control::Who::Place(1),
        Setting::Mode(Wanted {
            width: 2560,
            height: 1440,
            refresh_mhz: None,
        }),
    );
    assert_eq!(
        lacking,
        format!(
            "refused: the monitor of place 1 has no mode 2560x1440; it has 1920x1080@60, 1280x720@60; nothing changes\n{}",
            control::DONE
        )
    );
    let rate = order(
        &mut bench,
        control::Who::Place(1),
        Setting::Mode(Wanted {
            width: HD.0,
            height: HD.1,
            refresh_mhz: Some(144_000),
        }),
    );
    assert!(
        rate.starts_with("refused: the monitor of place 1 has no mode 1280x720@144;"),
        "{rate}"
    );
    let nobody = order(&mut bench, control::Who::Place(3), Setting::Off(true));
    assert!(
        nobody.starts_with("refused: place 3 is not a monitor Bach knows;"),
        "{nobody}"
    );
    let stranger = order(
        &mut bench,
        control::Who::Named("DEL-1".to_string()),
        Setting::Off(true),
    );
    assert!(
        stranger.starts_with("refused: DEL-1 is not a monitor Bach knows;"),
        "{stranger}"
    );
    let itself = order(
        &mut bench,
        control::Who::Place(1),
        Setting::Mirror(Some(SEVEN.to_string())),
    );
    assert!(
        itself.starts_with("refused: a monitor cannot mirror itself;"),
        "{itself}"
    );
    let absent = order(
        &mut bench,
        control::Who::Place(1),
        Setting::Mirror(Some("DEL-1".to_string())),
    );
    assert!(
        absent.starts_with("refused: DEL-1 is not a monitor Bach knows;"),
        "{absent}"
    );
    assert_eq!(acts(&bench).len(), acted);
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
}

#[test]
fn a_save_of_the_file_ends_the_trial_and_the_file_wins_for_what_it_gives() {
    let mut bench = wishing_more(vec![], &[(7, &[HD]), (8, &[(1024, 768)])], &BOTH);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Right),
    );
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    order(&mut bench, control::Who::Place(1), hd());
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Scale(Scale::new(150).unwrap()),
    );
    let turned = Wish {
        turn: Some(Turn::Left),
        ..sized(EIGHT, (1024, 768), None)
    };
    settings_change(&mut bench, vec![turned], &BOTH);
    assert_eq!(told_about(&bench, TRIAL_ENDED_BY_A_SAVE).len(), 1);
    let left = bench.driver.commanded(bench.now());
    assert_eq!(left.left_ms, None);
    assert_eq!(
        left.settings,
        Vec::new(),
        "the file gives a turn, so the kept one goes"
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 768, 1024)]);

    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Right),
    );
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    settings_change(&mut bench, vec![sized(SEVEN, HD, None)], &BOTH);
    assert_eq!(told_about(&bench, TRIAL_ENDED_BY_A_SAVE).len(), 0);
    assert_eq!(
        bench.driver.commanded(bench.now()).settings,
        vec![(Some(2), EIGHT.to_string(), "turned right".to_string())],
        "a kept setting the file does not give stays"
    );
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);
}

#[test]
fn a_flip_asked_by_bachctl_reaches_the_display_and_is_put_back_after_its_trial() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    assert_eq!(bench.fake.flips, Vec::<u32>::new());
    let answer = order(&mut bench, control::Who::Place(2), Setting::Flip(true));
    assert!(answer.starts_with(&format!("place 2 ({EIGHT}): flipped yes;")));
    assert_eq!(bench.fake.flips, vec![8]);
    assert_eq!(
        bench.driver.commanded(bench.now()).settings,
        vec![(Some(2), EIGHT.to_string(), "flipped yes".to_string())]
    );
    as_seen(&mut bench, TRIAL_MS);
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(bench.fake.flips, Vec::<u32>::new());

    let flipped = Wish {
        flipped: Some(true),
        ..sized(SEVEN, HD, None)
    };
    let mut bench = wishing_more(vec![flipped], &[(7, &[HD])], &BOTH);
    assert_eq!(bench.fake.flips, vec![7]);
    order(&mut bench, control::Who::Place(1), Setting::Flip(false));
    assert_eq!(bench.fake.flips, Vec::<u32>::new());
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    as_seen(&mut bench, TRIAL_MS);
    assert_eq!(bench.fake.flips, Vec::<u32>::new());
    assert_eq!(
        bench.fake.kept.last().unwrap(),
        &vec![(SEVEN.to_string(), Setting::Flip(false))]
    );

    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(&mut bench, control::Who::Place(2), Setting::Flip(true));
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    assert_eq!(bench.fake.flips, vec![8]);
    let unflipped = Wish {
        flipped: Some(false),
        ..sized(EIGHT, (1024, 768), None)
    };
    settings_change(&mut bench, vec![unflipped], &BOTH);
    assert_eq!(bench.fake.flips, Vec::<u32>::new(), "the file wins");
    assert_eq!(bench.fake.kept.last().unwrap(), &Vec::new());
    assert_eq!(bench.driver.commanded(bench.now()).settings, Vec::new());
}

#[test]
fn the_trial_clock_stands_while_the_screens_are_asked_off() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let acted = acts(&bench).len();
    order(&mut bench, control::Who::Place(1), hd());
    bench.later(5_000);
    let now = bench.now();
    bench
        .driver
        .standby(&mut bench.fake, now, "asked by bachctl");
    as_seen(&mut bench, 1);
    let stood = bench.driver.commanded(bench.now());
    assert!(stood.stopped);
    assert_eq!(stood.left_ms, Some(TRIAL_MS - 5_000));
    as_seen(&mut bench, 60_000);
    assert_eq!(
        bench.driver.commanded(bench.now()).left_ms,
        Some(TRIAL_MS - 5_000)
    );
    let now = bench.now();
    bench.driver.rouse(&mut bench.fake, now, "asked by bachctl");
    as_seen(&mut bench, 1);
    assert!(!bench.driver.commanded(bench.now()).stopped);
    as_seen(&mut bench, TRIAL_MS - 5_000);
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(acts(&bench)[acted], &Call::Light(7, 41, HD));
}

#[test]
fn an_unplugged_monitor_takes_its_change_out_of_the_trial() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Right),
    );
    order(&mut bench, control::Who::Place(1), hd());
    bench.later(100);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    assert!(bench.driver.commanded(bench.now()).left_ms.is_some());
    bench.later(GRACE);
    tick(&mut bench);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    assert_eq!(
        told_about(&bench, "its changes made with bachctl are put back").len(),
        1
    );
    let left = bench.driver.commanded(bench.now());
    assert_eq!(
        left.settings,
        vec![(Some(1), SEVEN.to_string(), "mode 1280x720".to_string())]
    );
    assert!(
        left.left_ms.is_some(),
        "the other monitor's change still waits"
    );
}

fn last_light(bench: &Bench) -> Option<Call> {
    acts(bench)
        .into_iter()
        .rev()
        .find(|call| matches!(call, Call::Light(7, ..)))
        .cloned()
}

#[test]
fn a_trial_that_runs_out_as_the_screens_go_off_is_put_back_before_they_wake() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(&mut bench, control::Who::Place(1), hd());
    assert_eq!(last_light(&bench), Some(Call::Light(7, 41, HD)));
    bench.later(TRIAL_MS);
    let now = bench.now();
    bench
        .driver
        .standby(&mut bench.fake, now, "asked by bachctl");
    bench.settle();
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded {
            stopped: true,
            ..control::Commanded::default()
        }
    );
    let now = bench.now();
    bench.driver.rouse(&mut bench.fake, now, "asked by bachctl");
    as_seen(&mut bench, 1);
    assert_eq!(last_light(&bench), Some(Call::Light(7, 41, FULL_HD)));
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);

    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(&mut bench, control::Who::Place(1), hd());
    bench.later(TRIAL_MS);
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    bench.settle();
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(bench.driver.commanded(bench.now()).left_ms, None);
}

#[test]
fn a_monitor_whose_place_closes_takes_its_change_out_with_no_look_after() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Right),
    );
    bench.later(100);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
    bench.settle();
    assert!(bench.driver.commanded(bench.now()).left_ms.is_some());
    bench.later(GRACE);
    let looks = bench.fake.looks().len();
    tick(&mut bench);
    bench.settle();
    assert_eq!(
        told_about(&bench, "its changes made with bachctl are put back").len(),
        1
    );
    let now = bench.now();
    assert_eq!(
        bench.driver.keep_trial(&mut bench.fake, now),
        control::answered(NO_TRIAL)
    );
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
    let gone = bench.driver.command(
        &mut bench.fake,
        now,
        &control::Who::Place(2),
        Setting::Turn(Turn::Left),
    );
    assert!(
        gone.starts_with("refused: place 2 is not a monitor Bach knows;"),
        "{gone}"
    );
    assert!(bench.fake.looks().len() >= looks);
}

#[test]
fn a_change_is_refused_for_a_monitor_whose_name_another_one_has_too() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.edids.insert(8, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(places(&bench), vec![1, 2]);
    let name = bench
        .driver
        .names
        .first()
        .map(|(_, name)| name.clone())
        .unwrap();
    assert!(bench.driver.names.iter().all(|(_, known)| *known == name));
    let acted = acts(&bench).len();
    for who in [control::Who::Place(2), control::Who::Named(name.clone())] {
        let answer = order(&mut bench, who, Setting::Turn(Turn::Right));
        assert!(
            answer.starts_with(&format!("refused: more than one monitor is called {name};")),
            "{answer}"
        );
    }
    assert_eq!(acts(&bench).len(), acted);
    assert_eq!(
        bench.driver.commanded(bench.now()),
        control::Commanded::default()
    );
}

#[test]
fn a_screen_the_file_switches_on_wins_over_a_kept_screen_off() {
    for (screen, kept) in [(Some(false), false), (None, true)] {
        let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
        order(&mut bench, control::Who::Place(2), Setting::Off(true));
        let now = bench.now();
        bench.driver.keep_trial(&mut bench.fake, now);
        assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
        let wish = Wish {
            off: screen,
            ..sized(EIGHT, HD, None)
        };
        settings_change(&mut bench, vec![wish], &BOTH);
        let left = bench.driver.commanded(bench.now()).settings;
        if kept {
            assert_eq!(
                left,
                vec![(Some(2), EIGHT.to_string(), "screen off".to_string())]
            );
            assert_eq!(sizes(&bench), vec![(1, 1920, 1080)]);
        } else {
            assert_eq!(left, Vec::new());
            assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
        }
    }
}

#[test]
fn a_position_that_is_put_back_brings_back_the_desktop_it_changed() {
    for timed_out in [true, false] {
        let mut bench = wishing_more(vec![], &[], &BOTH);
        assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
        order(
            &mut bench,
            control::Who::Place(2),
            Setting::Position(bach_model::Point { x: 0, y: 0 }),
        );
        assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
        if timed_out {
            as_seen(&mut bench, TRIAL_MS);
            assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
        } else {
            bench.later(1_000);
            let now = bench.now();
            bench.driver.revert_trial(&mut bench.fake, now);
            bench.settle();
        }
        assert_eq!(
            desktop(&bench),
            vec![(1, 0, 1920), (2, 1920, 1280)],
            "timed out: {timed_out}"
        );
    }
}

#[test]
fn a_change_back_to_what_was_kept_promises_no_countdown() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Scale(Scale::new(180).unwrap()),
    );
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Scale(Scale::new(240).unwrap()),
    );
    let back = order(
        &mut bench,
        control::Who::Place(1),
        Setting::Scale(Scale::new(180).unwrap()),
    );
    assert_eq!(
        back,
        control::answered(&format!("place 1 ({SEVEN}): scale 1.5; {NOTHING_ON_TRIAL}"))
    );
    assert_eq!(bench.driver.commanded(bench.now()).left_ms, None);
}

#[test]
fn a_kept_change_lets_go_of_the_desktop_held_for_its_trial() {
    let mut bench = wishing_more(vec![], &[], &BOTH);
    let scaled = || Setting::Scale(Scale::new(180).unwrap());
    order(&mut bench, control::Who::Place(1), scaled());
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    let again = order(&mut bench, control::Who::Place(1), scaled());
    assert!(again.contains(NOTHING_ON_TRIAL), "{again}");
    for _ in 0..4 {
        as_seen(&mut bench, GRACE);
    }
    let last = bench.fake.remembered.last().cloned().unwrap_or_default();
    let widths: Vec<u32> = last
        .last()
        .map(|set| set.members.iter().map(|member| member.size.width).collect())
        .unwrap_or_default();
    assert_eq!(widths, vec![1280, 1280]);
}

fn reverted(bench: &mut Bench) {
    bench.later(1_000);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    bench.driver.revert_trial(&mut bench.fake, now);
    bench.settle();
    if let Some(request) = bench.fake.looks().get(looks).cloned() {
        bench.answer(&request, &BOTH);
        bench.settle();
    }
}

#[test]
fn a_screen_switched_off_on_trial_comes_back_to_its_old_spot() {
    let mut bench = wishing_more(vec![], &[], &BOTH);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    order(&mut bench, control::Who::Place(1), Setting::Off(true));
    assert_eq!(desktop(&bench), vec![(2, 0, 1280)]);
    reverted(&mut bench);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

#[test]
fn a_trial_begun_as_another_runs_out_starts_from_the_desktop_given_back() {
    let mut bench = wishing_more(vec![], &[], &BOTH);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Position(bach_model::Point { x: 0, y: 0 }),
    );
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
    bench.later(TRIAL_MS - 100);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Scale(Scale::new(180).unwrap()),
    );
    assert_eq!(told_about(&bench, TRIAL_RAN_OUT).len(), 1);
    assert_eq!(desktop(&bench), vec![(1, 0, 1280), (2, 1280, 1280)]);
    reverted(&mut bench);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

#[test]
fn a_trial_after_a_monitor_is_gone_puts_back_the_desktop_of_those_left() {
    let three = [(7, Some(FULL_HD)), (8, Some(HD)), (9, Some(HD))];
    let mut bench = Bench::new();
    bench.settle();
    let request = bench.last_look();
    bench.answer_with(&request, &[40, 41, 42], &three);
    bench.settle();
    assert_eq!(
        desktop(&bench),
        vec![(1, 0, 1920), (2, 1920, 1280), (3, 3200, 1280)]
    );
    order(
        &mut bench,
        control::Who::Place(3),
        Setting::Turn(Turn::Right),
    );
    bench.later(GRACE);
    tick(&mut bench);
    bench.settle();
    assert_eq!(
        told_about(&bench, "its changes made with bachctl are put back").len(),
        1
    );
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Position(bach_model::Point { x: 0, y: 0 }),
    );
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
    reverted(&mut bench);
    assert_eq!(desktop(&bench), vec![(1, 0, 1920), (2, 1920, 1280)]);
}

fn without(changes: Vec<(String, Setting)>) -> Kept {
    Kept {
        without: changes,
        within: BTreeMap::new(),
        ..Kept::default()
    }
}

fn wishing_kept(
    wishes: Vec<Wish>,
    kept: Vec<(String, Setting)>,
    ports: &[(u32, Option<(u32, u32)>)],
) -> Bench {
    let mut bench = Bench::new();
    bench.driver.wish(wishes);
    bench.driver.restore(&mut bench.fake, without(kept));
    bench.more = BTreeMap::from([(7, vec![HD])]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

#[test]
fn only_a_kept_change_is_written_down_for_the_next_start() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    order(&mut bench, control::Who::Place(1), hd());
    assert!(bench.fake.kept.is_empty(), "a trial is not written");
    reverted(&mut bench);
    assert!(bench.fake.kept.is_empty());
    order(&mut bench, control::Who::Place(1), hd());
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Right),
    );
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    assert_eq!(
        bench.fake.kept,
        vec![vec![
            (SEVEN.to_string(), hd()),
            (EIGHT.to_string(), Setting::Turn(Turn::Right)),
        ]]
    );
    let turned = Wish {
        turn: Some(Turn::Left),
        ..sized(EIGHT, HD, None)
    };
    settings_change(&mut bench, vec![turned], &BOTH);
    assert_eq!(
        bench.fake.kept.last(),
        Some(&vec![(SEVEN.to_string(), hd())]),
        "the file gives the turn now"
    );
    let written = bench.fake.kept.len();
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(bench.fake.kept.len(), written, "nothing new to write");
}

#[test]
fn changes_kept_before_a_start_come_back_and_the_file_still_wins() {
    let kept = vec![
        (SEVEN.to_string(), hd()),
        (EIGHT.to_string(), Setting::Turn(Turn::Right)),
    ];
    let bench = wishing_kept(vec![], kept.clone(), &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);
    assert!(bench.fake.kept.is_empty(), "nothing to write again");
    assert_eq!(bench.driver.commanded(bench.now()).left_ms, None);

    let turned = Wish {
        turn: Some(Turn::Left),
        ..sized(EIGHT, HD, None)
    };
    let bench = wishing_kept(vec![turned], kept, &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1280, 720), (2, 720, 1280)]);
    assert_eq!(
        bench.fake.kept,
        vec![vec![(SEVEN.to_string(), hd())]],
        "the file gives a turn, so the kept one is dropped and that is written"
    );
}

#[test]
fn a_kept_position_is_written_down_even_when_kept_before_the_desktop_moved() {
    let mut bench = wishing_more(vec![], &[], &BOTH);
    as_seen(&mut bench, GRACE * 2);
    let left = Setting::Position(bach_model::Point { x: -1280, y: 0 });
    bench.later(100);
    let now = bench.now();
    bench
        .driver
        .command(&mut bench.fake, now, &control::Who::Place(2), left.clone());
    bench.driver.keep_trial(&mut bench.fake, now);
    assert_eq!(bench.fake.kept, vec![vec![(EIGHT.to_string(), left)]]);
    bench.settle();
    if let Some(request) = bench.fake.looks().last().cloned() {
        bench.answer(&request, &BOTH);
        bench.settle();
    }
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
    assert_eq!(bench.driver.commanded(bench.now()).left_ms, None);
}

#[test]
fn a_kept_position_comes_back_beside_a_position_from_the_file() {
    let kept = vec![(
        EIGHT.to_string(),
        Setting::Position(bach_model::Point { x: -1280, y: 0 }),
    )];
    let bench = wishing_kept(vec![placed_at(SEVEN, 0, 0)], kept, &BOTH);
    assert_eq!(desktop(&bench), vec![(2, 0, 1280), (1, 1280, 1920)]);
    assert!(bench.fake.kept.is_empty(), "nothing to write again");
}

fn naming(names: &[(&str, &[&str])], wishes: Vec<Wish>) -> Bench {
    let mut bench = Bench::new();
    bench.driver.give_names(
        names
            .iter()
            .map(|(name, monitors)| bach_config::Name {
                name: (*name).to_string(),
                monitors: monitors.iter().map(|known| (*known).to_string()).collect(),
            })
            .collect(),
    );
    bench.driver.wish(wishes);
    bench.more = BTreeMap::from([(7, vec![HD]), (8, vec![(1024, 768)])]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    bench
}

#[test]
fn a_monitor_with_a_name_is_told_by_it_with_its_own_and_the_black_box_gets_neither() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut bench = Bench::new();
    bench.driver.keep(journal.clone());
    bench.driver.give_names(vec![bach_config::Name {
        name: "big".to_string(),
        monitors: vec![SEVEN.to_string(), EIGHT.to_string()],
    }]);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(
        bench.fake.told,
        vec![
            "place 1 is the monitor \"big\" (\"port:HDMI-A-7\"): scale 1 (Bach's guess), not turned",
            "place 2 is the monitor \"big-2\" (\"port:HDMI-A-8\"): scale 1 (Bach's guess), not turned",
        ]
    );
    let told = |bench: &Bench| -> Vec<Option<String>> {
        let places = bench.driver.named_places().into_iter();
        places.map(|(_, _, given)| given).collect()
    };
    let big = Some("big".to_string());
    assert_eq!(told(&bench), [big.clone(), big]);
    bench.driver.give_names(vec![bach_config::Name {
        name: "desk".to_string(),
        monitors: vec![EIGHT.to_string()],
    }]);
    assert_eq!(told(&bench), [None, Some("desk".to_string())]);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(
        bench.fake.told[2..],
        [
            "place 1 is the monitor \"port:HDMI-A-7\": scale 1 (Bach's guess), not turned",
            "place 2 is the monitor \"desk\" (\"port:HDMI-A-8\"): scale 1 (Bach's guess), not turned",
        ]
    );
    journal.record("end", "");
    let reading = memory.until("end");
    assert!(
        reading
            .records
            .iter()
            .all(|record| { !record.text.contains("big") && !record.text.contains("desk") })
    );
}

#[test]
fn bachctl_finds_a_monitor_by_the_name_it_is_given_and_keeps_the_change_for_the_monitor() {
    let mut bench = naming(&[("big", &[EIGHT])], vec![]);
    let answer = order(
        &mut bench,
        control::Who::Named("big".to_string()),
        Setting::Scale(Scale::new(150).unwrap()),
    );
    assert!(answer.starts_with("place 2 (big): scale 1.25;"), "{answer}");
    assert_eq!(
        bench.driver.commanded(bench.now()).settings,
        vec![(Some(2), "big".to_string(), "scale 1.25".to_string())]
    );
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    assert_eq!(
        bench.fake.kept.last().unwrap(),
        &vec![(EIGHT.to_string(), Setting::Scale(Scale::new(150).unwrap()))],
        "kept for the monitor itself, not for its name"
    );
    let answer = order(
        &mut bench,
        control::Who::Named(EIGHT.to_string()),
        Setting::Flip(true),
    );
    assert!(
        answer.starts_with("place 2 (big): flipped yes;"),
        "{answer}"
    );
    let answer = order(&mut bench, control::Who::Named("big-2".to_string()), hd());
    assert!(answer.contains("not a monitor Bach knows"), "{answer}");
    bench.driver.give_names(vec![bach_config::Name {
        name: "desk".to_string(),
        monitors: vec![EIGHT.to_string()],
    }]);
    let answer = order(
        &mut bench,
        control::Who::Named("desk".to_string()),
        Setting::Flip(false),
    );
    assert!(
        answer.starts_with("place 2 (desk): flipped no;"),
        "a new name counts at once: {answer}"
    );
}

#[test]
fn a_mirror_of_a_name_copies_the_monitor_of_that_name_that_is_plugged_in() {
    let bench = naming(
        &[("big", &["DEL-0000-NONE", SEVEN])],
        vec![mirror(EIGHT, "big", None)],
    );
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    let mut bench = naming(&[("big", &[SEVEN])], vec![]);
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Mirror(Some("big".to_string())),
    );
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    assert_eq!(
        bench.fake.kept.last().unwrap(),
        &vec![(EIGHT.to_string(), Setting::Mirror(Some(SEVEN.to_string())))],
        "kept as the copied monitor itself, not as its name"
    );
    bench.driver.give_names(vec![bach_config::Name {
        name: "desk".to_string(),
        monitors: vec![SEVEN.to_string()],
    }]);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    let answer = order(
        &mut bench,
        control::Who::Named("desk".to_string()),
        Setting::Mirror(Some(SEVEN.to_string())),
    );
    assert!(
        answer.contains("a monitor cannot mirror itself"),
        "{answer}"
    );
}

#[test]
fn a_mirror_of_a_name_in_the_file_copies_the_lowest_place_that_is_plugged_in() {
    let mut bench = Bench::new();
    bench.driver.give_names(vec![bach_config::Name {
        name: "big".to_string(),
        monitors: vec![SEVEN.to_string(), EIGHT.to_string()],
    }]);
    bench
        .driver
        .wish(vec![mirror("port:HDMI-A-9", "big", None)]);
    bench.settle();
    let request = bench.last_look();
    let three = [(7, Some(FULL_HD)), (8, Some(HD)), (9, Some(HD))];
    bench.answer_with(&request, &[40, 41, 42], &three);
    bench.settle();
    assert_eq!(bench.fake.copies, vec![(9, 1, 1920, 1080)]);
    rescan_with_three(&mut bench, 100, &[(7, None), (8, Some(HD)), (9, Some(HD))]);
    assert_eq!(
        bench.fake.copies,
        vec![(9, 2, 1280, 720)],
        "the monitor that is held is not plugged in"
    );
}
#[test]
fn a_name_that_now_stands_for_another_monitor_takes_its_place_at_once() {
    let mut bench = naming(&[("big-2", &[SEVEN])], vec![]);
    bench.driver.give_names(vec![bach_config::Name {
        name: "big".to_string(),
        monitors: vec![SEVEN.to_string()],
    }]);
    let answer = order(
        &mut bench,
        control::Who::Named("big".to_string()),
        Setting::Flip(true),
    );
    assert!(
        answer.starts_with("place 1 (big): flipped yes;"),
        "{answer}"
    );
    let mut bench = naming(&[("big", &[SEVEN, EIGHT])], vec![]);
    bench.driver.give_names(vec![
        bach_config::Name {
            name: "big".to_string(),
            monitors: vec![SEVEN.to_string(), EIGHT.to_string()],
        },
        bach_config::Name {
            name: "panel".to_string(),
            monitors: vec!["port:eDP-1".to_string()],
        },
    ]);
    let answer = order(
        &mut bench,
        control::Who::Named("big-2".to_string()),
        Setting::Flip(true),
    );
    assert!(
        answer.starts_with("place 2 (big-2): flipped yes;"),
        "a second monitor keeps its number: {answer}"
    );
}

const SEVENS_OWN: &str = "DEL-4242-77";

#[test]
fn a_mirror_of_a_name_whose_monitors_are_all_gone_copies_nobody() {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.driver.give_names(vec![bach_config::Name {
        name: SEVENS_OWN.to_string(),
        monitors: vec!["port:HDMI-A-9".to_string()],
    }]);
    bench.driver.wish(vec![mirror(EIGHT, SEVENS_OWN, None)]);
    bench.settle();
    let request = bench.last_look();
    let three = [(7, Some(FULL_HD)), (8, Some(HD)), (9, Some(HD))];
    bench.answer_with(&request, &[40, 41, 42], &three);
    bench.settle();
    assert_eq!(bench.fake.copies, vec![(8, 3, 1280, 720)]);
    rescan_with_three(
        &mut bench,
        100,
        &[(7, Some(FULL_HD)), (8, Some(HD)), (9, None)],
    );
    assert_eq!(
        bench.fake.copies,
        vec![],
        "the monitor that carries the spelling of the name is not one it stands for"
    );
}

fn eight_copying_seven_by_its_own_name() -> Bench {
    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    bench
}

#[test]
fn a_mirror_laid_over_by_bachctl_copies_the_monitor_itself_whatever_the_file_names() {
    let mut bench = eight_copying_seven_by_its_own_name();
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Mirror(Some(SEVENS_OWN.to_string())),
    );
    assert_eq!(bench.fake.copies, vec![(8, 1, 1920, 1080)]);
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    bench.driver.give_names(vec![bach_config::Name {
        name: SEVENS_OWN.to_string(),
        monitors: vec![EIGHT.to_string()],
    }]);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(
        bench.fake.copies,
        vec![(8, 1, 1920, 1080)],
        "after a reload"
    );

    let mut bench = Bench::new();
    bench.edids.insert(7, super::super::edid(77));
    bench.driver.give_names(vec![bach_config::Name {
        name: SEVENS_OWN.to_string(),
        monitors: vec![EIGHT.to_string()],
    }]);
    bench.driver.restore(
        &mut bench.fake,
        without(vec![(
            EIGHT.to_string(),
            Setting::Mirror(Some(SEVENS_OWN.to_string())),
        )]),
    );
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(
        bench.fake.copies,
        vec![(8, 1, 1920, 1080)],
        "after a restart"
    );
}

fn numbers(bench: &Bench) -> Vec<(Option<u64>, Option<u64>, String)> {
    bench
        .driver
        .monitors_told()
        .into_iter()
        .map(|told| (told.place, told.id, told.name))
        .collect()
}

fn looks_again(bench: &mut Bench, ports: &[(u32, Option<(u32, u32)>)]) {
    bench.later(100);
    bench.driver.hotplug(ONE, bench.now());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
}

#[test]
fn a_monitor_keeps_its_number_through_a_blip_only_when_it_is_surely_the_same() {
    let here = [(7, Some(FULL_HD)), (8, Some(HD))];
    let gone = [(7, None), (8, None)];
    let mut bench = Bench::new();
    bench.edids.insert(7, crate::adapter::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &here);
    bench.settle();
    let first = numbers(&bench);
    assert_eq!(
        first,
        [
            (Some(1), Some(1), SEVENS_OWN.to_string()),
            (Some(2), Some(2), EIGHT.to_string()),
        ]
    );
    looks_again(&mut bench, &here);
    assert_eq!(numbers(&bench), first, "nothing was unplugged");
    looks_again(&mut bench, &gone);
    assert_eq!(numbers(&bench), first, "both places are held");
    assert!(
        bench
            .driver
            .monitors_told()
            .iter()
            .all(|told| told.standing == UNPLUGGED && told.port.is_none())
    );
    looks_again(&mut bench, &here);
    assert_eq!(
        numbers(&bench),
        [
            (Some(1), Some(1), SEVENS_OWN.to_string()),
            (Some(2), Some(3), EIGHT.to_string()),
        ],
        "one without a serial number may be another one"
    );
    bench.edids.insert(8, crate::adapter::edid(88));
    looks_again(&mut bench, &here);
    assert_eq!(
        numbers(&bench).last(),
        Some(&(Some(2), Some(4), "DEL-4242-88".to_string())),
        "its name came late"
    );
    bench.edids.insert(7, crate::adapter::edid(99));
    looks_again(&mut bench, &here);
    let other = numbers(&bench);
    let new = other.iter().find(|(_, _, name)| name == "DEL-4242-99");
    assert_eq!(new, Some(&(Some(3), Some(5), "DEL-4242-99".to_string())));
    assert_eq!(bench.driver.number_of(3), Some(5));
    bench.later(GRACE);
    tick(&mut bench);
    assert_eq!(bench.driver.number_of(1), None, "its place ran out");
}

#[test]
fn a_monitor_that_moves_between_two_looks_keeps_its_number_only_with_a_serial_number() {
    for (serial, moved) in [(77, 1), (0, 2)] {
        let mut bench = Bench::new();
        bench.edids.insert(7, crate::adapter::edid(serial));
        bench.edids.insert(8, crate::adapter::edid(serial));
        bench.settle();
        let request = bench.last_look();
        bench.answer(&request, &[(7, Some(FULL_HD)), (8, None)]);
        bench.settle();
        assert_eq!(bench.driver.number_of(1), Some(1));
        looks_again(&mut bench, &[(7, None), (8, Some(FULL_HD))]);
        let told = numbers(&bench);
        assert_eq!((told.len(), told[0].0), (1, Some(1)), "one place: {told:?}");
        assert_eq!(told[0].1, Some(moved), "serial {serial}");
    }
}

#[test]
fn a_monitor_that_is_called_otherwise_gets_a_new_number() {
    let here = [(7, Some(FULL_HD)), (8, None)];
    let mut bench = Bench::new();
    let mut edid = crate::adapter::edid(77);
    bench.edids.insert(7, edid.clone());
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &here);
    bench.settle();
    assert_eq!(
        numbers(&bench),
        [(Some(1), Some(1), SEVENS_OWN.to_string())]
    );
    edid[54..72].copy_from_slice(b"\0\0\0\xFC\0U2720Q\n      ");
    bench.edids.insert(7, edid);
    looks_again(&mut bench, &here);
    let told = numbers(&bench);
    assert_ne!(told[0].2, SEVENS_OWN);
    assert_eq!((told[0].0, told[0].1), (Some(1), Some(2)), "{told:?}");
}

#[test]
fn a_scale_that_was_only_tried_is_not_told_as_a_guess() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    let scale = |bench: &Bench| {
        let told = bench.driver.monitors_told();
        let of = told.iter().find(|told| told.place == Some(2)).unwrap();
        of.settings.clone()
    };
    let guess = [(Setting::Scale(Scale::ONE), Origin::Guess)];
    assert_eq!(scale(&bench), guess);
    let two = Setting::Scale(Scale::new(240).unwrap());
    order(&mut bench, control::Who::Place(2), two);
    looks_again(&mut bench, &[(7, Some(FULL_HD)), (8, None)]);
    let now = bench.now();
    bench.driver.revert_trial(&mut bench.fake, now);
    assert_eq!(scale(&bench), []);
    assert_eq!(
        bench.driver.settings_shown()[1],
        format!("place 2 \"{EIGHT}\": {NOTHING_SET}")
    );
    looks_again(&mut bench, &BOTH);
    assert_eq!(scale(&bench), guess);
}

#[test]
fn two_monitors_that_look_alike_get_new_numbers_when_one_comes_back() {
    let here = [(7, Some(FULL_HD)), (8, Some(HD))];
    let mut bench = Bench::new();
    bench.edids.insert(7, crate::adapter::edid(77));
    bench.edids.insert(8, crate::adapter::edid(77));
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, &here);
    bench.settle();
    looks_again(&mut bench, &[(7, Some(FULL_HD)), (8, None)]);
    looks_again(&mut bench, &here);
    let numbers: Vec<_> = numbers(&bench).into_iter().map(|(_, id, _)| id).collect();
    assert_eq!(numbers, [Some(1), Some(3)]);
}

#[test]
fn the_state_tells_each_monitor_with_its_modes_and_settings_and_why_it_is_dark() {
    let off = Wish {
        off: Some(true),
        ..plain(EIGHT)
    };
    let kept = vec![("DEL-GONE-0001".to_string(), Setting::Off(true))];
    let mut bench = wishing_kept(vec![off], kept, &BOTH);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Left),
    );
    let told = bench.driver.monitors_told();
    let [seven, eight, gone] = told.as_slice() else {
        panic!("{told:?}");
    };
    assert_eq!((seven.standing, eight.standing), (LIT, SWITCHED_OFF));
    assert_eq!(seven.port.as_deref(), Some("HDMI-A-7"));
    assert_eq!(
        seven.settings,
        [
            (Setting::Scale(Scale::ONE), Origin::Guess),
            (Setting::Turn(Turn::Left), Origin::Trial),
        ]
    );
    assert_eq!(
        (seven.modes[0].width, seven.modes[0].height),
        FULL_HD,
        "{:?}",
        seven.modes
    );
    assert_eq!(eight.settings, [(Setting::Off(true), Origin::File)]);
    assert_eq!(
        (gone.id, gone.place, gone.standing),
        (None, None, UNPLUGGED)
    );
    assert_eq!(gone.settings, [(Setting::Off(true), Origin::Kept)]);
    let trial = bench.driver.trial(bench.now()).unwrap();
    assert_eq!((trial.number, trial.stands), (1, false));
    let now = bench.now();
    bench.driver.paused(&mut bench.fake, now);
    assert!(bench.driver.trial(bench.now()).unwrap().stands);
    assert_eq!(bench.driver.monitors_told()[0].standing, "away");
}

#[test]
fn the_settings_shown_mark_where_each_comes_from() {
    let file = Wish {
        turn: Some(Turn::Right),
        scale: Some(Scale::new(150).unwrap()),
        flipped: Some(true),
        ..plain(SEVEN)
    };
    let kept = vec![
        (SEVEN.to_string(), Setting::Mode(hd_wanted())),
        ("DEL-GONE-0001".to_string(), Setting::Off(true)),
    ];
    let mut bench = wishing_kept(vec![file], kept, &BOTH);
    bench.driver.give_names(vec![bach_config::Name {
        name: "big".to_string(),
        monitors: vec![SEVEN.to_string()],
    }]);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Left),
    );
    assert_eq!(
        bench.driver.settings_shown(),
        vec![
            format!(
                "place 1 \"big\" (\"{SEVEN}\"): mode 1280x720 ({KEPT_ORIGIN}), scale 1.25 ({FILE_ORIGIN}), turned left ({TRIAL_ORIGIN}), flipped yes ({FILE_ORIGIN})"
            ),
            format!("place 2 \"{EIGHT}\": scale 1 ({GUESS_ORIGIN})"),
            format!("\"DEL-GONE-0001\", not here: screen off ({KEPT_ORIGIN})"),
        ]
    );
    let now = bench.now();
    bench.driver.revert_trial(&mut bench.fake, now);
    assert!(bench.driver.settings_shown()[0].contains(&format!("turned right ({FILE_ORIGIN})")));
    let mirrored = wishing(vec![mirror(EIGHT, SEVEN, None)], &[], &BOTH);
    assert_eq!(
        mirrored.driver.settings_shown(),
        vec![
            format!("place 1 \"{SEVEN}\": scale 1 ({GUESS_ORIGIN})"),
            format!("place 2 \"{EIGHT}\": mirror {SEVEN} ({FILE_ORIGIN})"),
        ]
    );
    let odd = wishing(vec![mirror(EIGHT, "B\nplace 9\u{1b}", None)], &[], &BOTH);
    assert_eq!(
        odd.driver.settings_shown()[1],
        format!(
            "place 2 \"{EIGHT}\": scale 1 ({GUESS_ORIGIN}), mirror B\\nplace 9\\u{{1b}} ({FILE_ORIGIN})"
        ),
        "a control character in the file is shown escaped, on the line of its monitor"
    );
    let bare = wishing(vec![], &[], &[(7, Some(FULL_HD))]);
    assert_eq!(
        bare.driver.settings_shown(),
        vec![format!("place 1 \"{SEVEN}\": scale 1 ({GUESS_ORIGIN})")]
    );
    let empty = Bench::new();
    assert_eq!(empty.driver.settings_shown(), Vec::<String>::new());
}

fn hd_wanted() -> Wanted {
    Wanted {
        width: HD.0,
        height: HD.1,
        refresh_mhz: None,
    }
}
