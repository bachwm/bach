use super::*;

const TWO: CardId = CardId(2);
const CARDS: [CardId; 2] = [ONE, TWO];
const SOCKETS: [u32; 2] = [7, 8];

type Modes = Vec<(u32, u32)>;

struct Desk {
    driver: Driver<Fake>,
    fake: Fake,
    plugged: BTreeMap<(CardId, u32), (u32, Modes)>,
    silent: Vec<CardId>,
    answered: usize,
}

impl Desk {
    fn new() -> Desk {
        Desk::with(&CARDS)
    }

    fn with(cards: &[CardId]) -> Desk {
        let start = Instant::now();
        Desk {
            driver: Driver::new(Config::default(), cards, Grace::Usual, Vec::new(), start),
            fake: Fake {
                clock: Some(start),
                ..Fake::default()
            },
            plugged: BTreeMap::new(),
            silent: Vec::new(),
            answered: 0,
        }
    }

    fn both() -> Desk {
        let mut desk = Desk::new();
        desk.plug(ONE, 7, 70);
        desk.plug(TWO, 7, 71);
        desk.rest();
        desk
    }

    fn now(&self) -> Instant {
        self.fake.now()
    }

    fn later(&mut self, millis: u64) {
        self.fake.clock = Some(self.now() + Duration::from_millis(millis));
        let now = self.now();
        self.driver.tick(&mut self.fake, now);
    }

    fn plug(&mut self, card: CardId, socket: u32, monitor: u32) {
        let modes = vec![FULL_HD, HD];
        self.plugged.insert((card, socket), (monitor, modes));
        self.driver.hotplug(card, self.now());
    }

    fn unplug(&mut self, card: CardId, socket: u32) {
        self.plugged.remove(&(card, socket));
        self.driver.hotplug(card, self.now());
    }

    fn sees(&self, card: CardId) -> Picture<(u32, u32)> {
        Picture {
            card: format!("pci-0000:0{}:00.0", card.0),
            crtcs: vec![40, 41],
            ports: SOCKETS
                .map(|socket| {
                    let plugged = self.plugged.get(&(card, socket));
                    Port {
                        id: socket,
                        crtcs: vec![40, 41],
                        modes: plugged.map(|(_, modes)| modes.clone()),
                        facts: Facts {
                            kind: 11,
                            number: socket,
                            edid: plugged.map(|(monitor, _)| super::super::super::edid(*monitor)),
                            path: None,
                            millimetres: None,
                        },
                        broken_link: false,
                    }
                })
                .to_vec(),
        }
    }

    fn slow() -> Desk {
        let mut desk = Desk::with(&[ONE]);
        desk.fake.late = vec![TWO];
        let patient = Config {
            command_timeout: 12_000,
            scan_timeout: 12_000,
            ..Config::default()
        };
        let now = desk.now();
        desk.driver.opens(TWO, patient, now);
        desk.plug(ONE, 7, 70);
        desk.plug(TWO, 7, 71);
        desk.rest();
        desk
    }

    fn orders(&mut self) -> Vec<Order<(u32, u32)>> {
        let orders = std::mem::take(&mut self.fake.orders);
        assert!(orders.iter().all(|(card, _)| *card == TWO));
        orders.into_iter().map(|(_, order)| order).collect()
    }

    fn answers(&mut self, done: Result<(), Unlit>) {
        let now = self.now();
        self.fake.clock = Some(now);
        self.driver.answered(&mut self.fake, TWO, done);
        self.rest();
    }

    fn rest(&mut self) {
        for _ in 0..200 {
            let looks = self.fake.looks();
            let open = looks.get(self.answered..).unwrap_or_default().to_vec();
            self.answered = looks.len();
            for request in &open {
                if self.silent.contains(&request.card) {
                    continue;
                }
                let answer = Answer {
                    card: request.card,
                    scan: request.scan,
                    asked: request.asked,
                    probed_all: request.probe_all,
                    picture: Ok(self.sees(request.card)),
                };
                let now = self.now();
                self.driver.scanned(&mut self.fake, answer, now);
            }
            if self.driver.due(self.now()) {
                self.driver.turn(&mut self.fake);
            } else if open.is_empty() {
                assert_eq!(self.driver.fault(), None);
                return;
            }
        }
        panic!("two cards keep each other busy");
    }

    fn lit(&self) -> Vec<(CardId, u32)> {
        let mut lit: Vec<(CardId, u32)> = self
            .driver
            .statuses()
            .filter(|(_, status)| matches!(status.showing, control::Showing::Lit(_)))
            .map(|(socket, _)| (socket.card, socket.connector.0))
            .collect();
        lit.sort_unstable();
        lit
    }

    fn calm(&self, card: CardId) -> bool {
        let plugged = self.plugged.keys().filter(|(of, _)| *of == card);
        let answers = !self.silent.contains(&card) && !self.fake.lent.contains(&card);
        answers
            && self.driver.draws(card)
            && self.on(card).1 == plugged.copied().collect::<Vec<_>>()
    }

    fn on(&self, card: CardId) -> (usize, Vec<(CardId, u32)>) {
        let lit = self.lit().into_iter().filter(|(of, _)| *of == card);
        (self.changes_of(card).len(), lit.collect())
    }

    fn mode(&self, card: CardId, connector: u32) -> Option<(u32, u32)> {
        let socket = card.socket(ConnectorId(connector));
        self.driver
            .statuses()
            .find(|(known, _)| *known == socket)
            .and_then(|(_, status)| match status.showing {
                control::Showing::Lit(mode) => Some((mode.width, mode.height)),
                _ => None,
            })
    }

    fn place(&self, card: CardId, connector: u32) -> Option<u64> {
        let socket = card.socket(ConnectorId(connector));
        let mut sockets = self.fake.sockets.iter();
        sockets
            .find(|(known, _)| *known == socket)
            .map(|(_, place)| *place)
    }

    fn name(&self, card: CardId, connector: u32) -> String {
        let socket = card.socket(ConnectorId(connector));
        let mut called = self.driver.called().iter();
        let (_, called) = called.find(|(known, _)| *known == socket).unwrap();
        called.name.clone()
    }

    fn forget_calls(&mut self) {
        self.rest();
        self.fake.calls.clear();
        self.fake.of.clear();
        self.answered = 0;
    }

    fn changes_of(&self, card: CardId) -> Vec<Call> {
        let all = self.fake.of.iter().filter(|(of, _)| *of == card);
        all.map(|(_, call)| call.clone())
            .filter(|call| !matches!(call, Call::Look(_)))
            .collect()
    }

    fn looks_of(&self, card: CardId) -> Vec<Request> {
        let looks = self.fake.looks().into_iter();
        looks.filter(|request| request.card == card).collect()
    }

    fn away_and_back_without(&mut self, card: CardId) {
        let now = self.now();
        self.driver.paused(&mut self.fake, now);
        self.rest();
        self.fake.lent = vec![card];
        self.driver.resumed(&mut self.fake, now);
        self.rest();
    }

    fn settings_ask(&mut self, wishes: Vec<Wish>) {
        let now = self.now();
        self.driver
            .settings_changed(&mut self.fake, wishes, Grace::Usual, now);
    }
}

#[test]
fn two_cards_with_the_same_socket_numbers_make_one_desktop() {
    let desk = Desk::both();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
    assert_eq!(desk.place(ONE, 7), Some(1));
    assert_eq!(desk.place(TWO, 7), Some(2));
    assert_eq!(
        desk.fake.desktops.last(),
        Some(&vec![(1, 0, 0, 1920), (2, 1920, 0, 1920)])
    );
    for card in CARDS {
        assert_eq!(
            desk.changes_of(card),
            vec![Call::Reset, Call::Light(7, 40, FULL_HD)]
        );
        assert!(desk.driver.draws(card));
    }
    assert_ne!(desk.name(ONE, 7), desk.name(TWO, 7));
}

#[test]
fn a_look_at_one_card_keeps_the_monitors_of_the_other() {
    let mut desk = Desk::both();
    desk.forget_calls();
    desk.unplug(ONE, 7);
    desk.rest();
    assert_eq!(desk.lit(), vec![(TWO, 7)]);
    assert_eq!(desk.place(TWO, 7), Some(2));
    assert_eq!(desk.changes_of(TWO), vec![]);
    assert_eq!(desk.looks_of(TWO), vec![]);
    desk.plug(ONE, 8, 72);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 8), (TWO, 7)]);
    assert_eq!(desk.changes_of(TWO), vec![]);
}

#[test]
fn a_card_that_never_answers_holds_up_nothing_on_the_other() {
    let mut desk = Desk::new();
    desk.silent = vec![TWO];
    desk.plug(ONE, 7, 70);
    desk.plug(TWO, 7, 71);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7)]);
    desk.plug(ONE, 8, 72);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (ONE, 8)]);

    let asked = [desk.looks_of(ONE).len(), desk.looks_of(TWO).len()];
    desk.later(1_000);
    desk.rest();
    let again = [desk.looks_of(ONE).len(), desk.looks_of(TWO).len()];
    assert_eq!(again, [asked[0], asked[1] + 1]);

    desk.silent.clear();
    desk.later(40_000);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (ONE, 8), (TWO, 7)]);

    desk.silent = vec![TWO];
    desk.driver.hotplug(TWO, desk.now());
    desk.rest();
    desk.unplug(ONE, 8);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
}

#[test]
fn a_screen_that_stalls_is_set_up_again_on_its_own_card_alone() {
    let mut desk = Desk::both();
    desk.forget_calls();
    assert!(desk.driver.stalled(TWO, CrtcId(40), desk.now()));
    desk.rest();
    desk.later(1_000);
    desk.rest();
    assert_eq!(
        desk.changes_of(TWO),
        vec![Call::Off(40), Call::Light(7, 40, FULL_HD)]
    );
    assert_eq!(desk.changes_of(ONE), vec![]);
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
}

#[test]
fn a_card_that_is_taken_anew_leaves_the_other_alone() {
    let mut desk = Desk::both();
    desk.forget_calls();
    desk.unplug(TWO, 7);
    let now = desk.now();
    desk.driver.card_replaced(&mut desk.fake, TWO, now);
    assert!(desk.driver.draws(ONE));
    assert!(!desk.driver.draws(TWO));
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7)]);
    desk.plug(TWO, 7, 71);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
    assert_eq!(desk.place(TWO, 7), Some(2));
    assert_eq!(desk.changes_of(ONE), vec![]);
}

#[test]
fn two_monitors_that_say_the_same_of_themselves_keep_their_places_by_their_cards() {
    for order in [CARDS, [TWO, ONE]] {
        let mut desk = Desk::with(&order);
        desk.plug(ONE, 7, 70);
        desk.plug(TWO, 7, 70);
        desk.rest();
        let [one, two] = CARDS.map(|card| desk.place(card, 7).unwrap());
        assert_ne!(one, two);
        desk.unplug(ONE, 7);
        desk.rest();
        assert_eq!(desk.place(TWO, 7), Some(two));
        desk.plug(ONE, 7, 70);
        desk.rest();
        assert_eq!(desk.place(ONE, 7), Some(one));
        assert_eq!(desk.place(TWO, 7), Some(two));
    }
}

#[test]
fn a_monitor_mirrors_one_of_the_other_card() {
    let mut desk = Desk::both();
    let mirror = Wish {
        mirror: Some(desk.name(ONE, 7)),
        ..wish(&desk.name(TWO, 7), None, None)
    };
    desk.settings_ask(vec![mirror]);
    desk.rest();
    assert_eq!(
        desk.fake.sockets_that_copy,
        vec![(TWO.socket(ConnectorId(7)), 1)]
    );
    assert_eq!(desk.fake.desktops.last(), Some(&vec![(1, 0, 0, 1920)]));
}

#[test]
fn a_profile_that_begins_on_one_card_reaches_the_other_and_then_both_rest() {
    let mut desk = Desk::both();
    desk.plug(ONE, 8, 72);
    desk.rest();
    let names = [(ONE, 7), (ONE, 8), (TWO, 7)].map(|(card, at)| desk.name(card, at));
    desk.unplug(ONE, 8);
    desk.rest();
    desk.later(60_000);
    desk.rest();
    let low = Wish {
        mode: Some(Wanted {
            width: HD.0,
            height: HD.1,
            refresh_mhz: None,
        }),
        ..wish(&names[2], None, None)
    };
    desk.driver.give_profiles(vec![Profile {
        name: "desk".to_string(),
        called: names.to_vec(),
        monitors: names.iter().map(|name| vec![name.clone()]).collect(),
        wishes: vec![low],
        main: Vec::new(),
        saved: false,
    }]);
    desk.forget_calls();
    assert_eq!(desk.mode(TWO, 7), Some(FULL_HD));
    desk.plug(ONE, 8, 72);
    desk.rest();
    assert_eq!(desk.mode(TWO, 7), Some(HD));
    let looks = desk.looks_of(TWO);
    assert_eq!(looks.len(), 1);
    assert!(!looks[0].probe_all && looks[0].probe.is_empty());
}

#[test]
fn the_last_monitor_stays_lit_whichever_card_it_hangs_on() {
    let mut desk = Desk::both();
    let off = CARDS.map(|card| Wish {
        off: Some(true),
        ..wish(&desk.name(card, 7), None, None)
    });
    desk.settings_ask(off.to_vec());
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7)]);
    desk.unplug(ONE, 7);
    desk.rest();
    desk.later(60_000);
    desk.rest();
    assert_eq!(desk.lit(), vec![(TWO, 7)]);
    desk.plug(ONE, 7, 70);
    desk.rest();
    assert_eq!(desk.lit().len(), 1);
}

#[test]
fn a_card_that_the_kernel_holds_back_does_not_hold_up_the_other() {
    let mut desk = Desk::both();
    let now = desk.now();
    desk.driver.paused(&mut desk.fake, now);
    desk.rest();
    assert_eq!(desk.driver.session(), "switched away");
    desk.fake.lent = vec![TWO];
    assert!(desk.driver.resumed(&mut desk.fake, now));
    desk.rest();
    assert_eq!(desk.driver.session(), "active");
    assert_eq!(desk.lit(), vec![(ONE, 7)]);
    assert!(!desk.driver.certain());
    assert_eq!(desk.place(TWO, 7), Some(2));

    desk.fake.lent.clear();
    desk.later(200);
    let now = desk.now();
    assert!(desk.driver.confirmed(&mut desk.fake, now));
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
    assert!(desk.driver.certain());
}

#[test]
fn bach_sleeps_dark_only_when_every_card_is_dark() {
    let mut desk = Desk::both();
    desk.forget_calls();
    desk.fake.stubborn = vec![TWO];
    let now = desk.now();
    desk.driver.falls_asleep(&mut desk.fake, now);
    assert!(!desk.driver.sleeps_dark());
    assert!(!desk.driver.dark_while_asleep());
    desk.fake.stubborn.clear();
    desk.driver.darkens_again(&mut desk.fake);
    assert!(desk.driver.sleeps_dark());
    assert!(desk.driver.dark_while_asleep());
    assert_eq!(desk.changes_of(ONE), vec![Call::Reset]);
    assert_eq!(desk.changes_of(TWO), vec![Call::Reset, Call::Reset]);
}

#[test]
fn a_sleep_waits_for_a_card_that_the_kernel_still_holds_back_from_an_open_session() {
    let mut desk = Desk::both();
    desk.away_and_back_without(TWO);
    let now = desk.now();
    desk.driver.falls_asleep(&mut desk.fake, now);
    assert!(!desk.driver.sleeps_dark());
    assert!(!desk.driver.dark_while_asleep());

    desk.driver.woke(&mut desk.fake, now);
    desk.driver.paused(&mut desk.fake, now);
    desk.driver.falls_asleep(&mut desk.fake, now);
    assert!(desk.driver.sleeps_dark());
}

#[test]
fn a_monitor_on_a_card_that_stays_held_back_keeps_no_other_dark() {
    let mut desk = Desk::both();
    let panel = desk.name(ONE, 7);
    desk.settings_ask(vec![off(&panel)]);
    desk.rest();
    assert_eq!(desk.lit(), vec![(TWO, 7)]);
    desk.away_and_back_without(TWO);
    for _ in 0..30 {
        desk.later(100);
        let now = desk.now();
        desk.driver.confirmed(&mut desk.fake, now);
        desk.rest();
    }
    assert_eq!(desk.lit(), vec![(ONE, 7)]);

    desk.fake.lent.clear();
    let now = desk.now();
    desk.driver.resumed(&mut desk.fake, now);
    desk.rest();
    assert_eq!(desk.lit(), vec![(TWO, 7)]);
}

#[test]
fn a_card_that_comes_back_late_gives_no_new_number_to_the_monitors_of_the_other() {
    let mut desk = Desk::new();
    desk.plug(ONE, 7, 0);
    desk.plug(TWO, 7, 71);
    desk.rest();
    desk.away_and_back_without(TWO);
    let numbers = desk.driver.numbers();
    desk.fake.lent.clear();
    desk.later(200);
    let now = desk.now();
    assert!(desk.driver.confirmed(&mut desk.fake, now));
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
    assert_eq!(desk.driver.numbers(), numbers);
}

#[test]
fn the_screens_of_all_cards_go_dark_and_light_up_together() {
    let mut desk = Desk::both();
    let now = desk.now();
    assert!(desk.driver.standby(&mut desk.fake, now, "a test"));
    desk.rest();
    assert_eq!(desk.lit(), vec![]);
    assert_eq!(desk.driver.power(), control::Power::Off);
    assert!(desk.driver.rouse(&mut desk.fake, now, "a test"));
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
}

#[test]
fn the_black_box_says_which_of_two_cards_it_was() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let mut desk = Desk::new();
    desk.driver.keep(journal);
    desk.driver.hotplug(ONE, desk.now());
    desk.driver.hotplug(TWO, desk.now());
    let records = memory.settle(2).records;
    let texts: Vec<&str> = records.iter().map(|record| record.text.as_str()).collect();
    assert_eq!(texts, vec!["card 1: Hotplug", "card 2: Hotplug"]);
}

#[test]
fn whatever_happens_to_two_cards_every_monitor_lights_in_the_end() {
    for seed in 1..=100u64 {
        let mut state = seed;
        let mut pick = |choices: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % choices
        };
        let mut desk = Desk::new();
        for _ in 0..40 {
            let card = CARDS[usize::try_from(pick(2)).unwrap()];
            let socket = SOCKETS[usize::try_from(pick(2)).unwrap()];
            let now = desk.now();
            let other = CARDS.into_iter().find(|other| *other != card).unwrap();
            let before = desk.on(other);
            let calm = desk.calm(other);
            let event = pick(11);
            match event {
                0..=2 => {
                    let monitor = 70 + u32::try_from(pick(3)).unwrap();
                    desk.plug(card, socket, monitor);
                }
                3 | 4 => desk.unplug(card, socket),
                5 => {
                    desk.driver.stalled(card, CrtcId(40), now);
                }
                6 => desk.driver.card_replaced(&mut desk.fake, card, now),
                7 => desk.silent = vec![card],
                8 => {
                    desk.driver.paused(&mut desk.fake, now);
                    desk.rest();
                    desk.fake.lent = vec![card];
                    desk.driver.resumed(&mut desk.fake, now);
                }
                9 => {
                    desk.driver.falls_asleep(&mut desk.fake, now);
                    desk.rest();
                    desk.driver.woke(&mut desk.fake, now);
                }
                _ => desk.silent.clear(),
            }
            desk.rest();
            if event <= 6 && calm {
                assert_eq!(desk.on(other), before, "seed {seed}, event {event}");
            }
            desk.later(pick(3_000));
            desk.rest();
        }
        desk.silent.clear();
        desk.fake.lent.clear();
        let now = desk.now();
        desk.driver.resumed(&mut desk.fake, now);
        for card in CARDS {
            desk.driver.hotplug(card, now);
        }
        for _ in 0..12 {
            desk.later(5_000);
            desk.rest();
        }
        let plugged: Vec<(CardId, u32)> = desk.plugged.keys().copied().collect();
        assert_eq!(desk.lit(), plugged, "seed {seed}");
    }
}

fn lights_seven() -> Order<(u32, u32)> {
    Order::Light {
        connector: ConnectorId(7),
        crtc: CrtcId(40),
        mode: FULL_HD,
    }
}

#[test]
fn a_card_that_answers_later_holds_up_nothing_and_gets_one_order_at_a_time() {
    let mut desk = Desk::slow();
    assert_eq!(desk.orders(), vec![Order::Reset]);
    assert_eq!(desk.lit(), vec![(ONE, 7)]);
    for _ in 0..8 {
        desk.later(1_000);
        desk.rest();
    }
    assert_eq!(desk.orders(), vec![]);
    desk.plug(ONE, 8, 72);
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (ONE, 8)]);

    desk.answers(Ok(()));
    assert_eq!(desk.orders(), vec![lights_seven()]);
    desk.later(3_000);
    desk.rest();
    assert_eq!(desk.orders(), vec![]);
    desk.answers(Ok(()));
    assert_eq!(desk.orders(), vec![]);
    assert_eq!(desk.lit(), vec![(ONE, 7), (ONE, 8), (TWO, 7)]);
    assert_eq!(desk.changes_of(TWO), vec![]);
}

#[test]
fn a_late_refusal_leads_to_a_lower_mode() {
    let mut desk = Desk::slow();
    desk.answers(Ok(()));
    desk.orders();
    desk.answers(Err(Unlit::Refused("it does not fit".to_string())));
    let lower = Order::Light {
        connector: ConnectorId(7),
        crtc: CrtcId(40),
        mode: HD,
    };
    assert_eq!(desk.orders(), vec![lower]);
    desk.answers(Ok(()));
    assert_eq!(desk.mode(TWO, 7), Some(HD));
}

#[test]
fn an_answer_from_before_a_change_of_consoles_counts_for_nothing_after_it() {
    let mut desk = Desk::slow();
    desk.answers(Ok(()));
    assert_eq!(desk.orders(), vec![Order::Reset, lights_seven()]);
    let now = desk.now();
    desk.driver.paused(&mut desk.fake, now);
    desk.rest();
    desk.driver.resumed(&mut desk.fake, now);
    desk.rest();
    assert_eq!(desk.orders(), vec![]);
    assert!(!desk.driver.draws(TWO));

    desk.answers(Ok(()));
    assert!(!desk.driver.draws(TWO));
    assert_eq!(desk.orders(), vec![Order::Reset]);
    assert_eq!(desk.lit(), vec![(ONE, 7)]);
    desk.answers(Ok(()));
    assert!(desk.driver.draws(TWO));
    desk.answers(Ok(()));
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
}

#[test]
fn a_sleep_waits_for_the_word_of_a_card_that_answers_later() {
    let mut desk = Desk::slow();
    desk.answers(Ok(()));
    desk.orders();
    let now = desk.now();
    desk.driver.falls_asleep(&mut desk.fake, now);
    assert_eq!(desk.orders(), vec![]);
    desk.driver.answered(&mut desk.fake, TWO, Ok(()));
    assert_eq!(desk.orders(), vec![Order::Reset]);
    assert!(!desk.driver.sleeps_dark());

    desk.driver
        .answered(&mut desk.fake, TWO, Err("busy".into()));
    assert!(!desk.driver.sleeps_dark());
    assert_eq!(desk.orders(), vec![]);
    desk.driver.darkens_again(&mut desk.fake);
    assert_eq!(desk.orders(), vec![Order::Reset]);
    desk.driver.answered(&mut desk.fake, TWO, Ok(()));
    assert!(desk.driver.sleeps_dark());
}

#[test]
fn a_card_that_does_not_answer_is_never_taken_for_dark() {
    let mut desk = Desk::slow();
    desk.answers(Ok(()));
    desk.answers(Ok(()));
    desk.orders();
    desk.fake.mute = vec![TWO];
    let now = desk.now();
    desk.driver.falls_asleep(&mut desk.fake, now);
    desk.driver.darkens_again(&mut desk.fake);
    assert_eq!(desk.orders(), vec![]);
    assert!(!desk.driver.sleeps_dark());
    desk.fake.mute.clear();
    desk.driver.darkens_again(&mut desk.fake);
    assert_eq!(desk.orders(), vec![Order::Reset]);
    desk.driver.answered(&mut desk.fake, TWO, Ok(()));
    assert!(desk.driver.sleeps_dark());
}

#[test]
fn a_card_that_joins_while_the_screens_are_off_or_away_lights_nothing() {
    type Act = fn(&mut Desk, Instant);
    let acts: [(Act, Act); 3] = [
        (
            |desk, now| assert!(desk.driver.standby(&mut desk.fake, now, "a test")),
            |desk, now| assert!(desk.driver.rouse(&mut desk.fake, now, "a test")),
        ),
        (
            |desk, now| desk.driver.falls_asleep(&mut desk.fake, now),
            |desk, now| desk.driver.woke(&mut desk.fake, now),
        ),
        (
            |desk, now| desk.driver.paused(&mut desk.fake, now),
            |desk, now| assert!(desk.driver.resumed(&mut desk.fake, now)),
        ),
    ];
    for (goes, comes) in acts {
        let mut desk = Desk::with(&[ONE]);
        desk.plug(ONE, 7, 70);
        desk.plug(TWO, 7, 71);
        desk.rest();
        let now = desk.now();
        goes(&mut desk, now);
        desk.driver.opens(TWO, Config::default(), now);
        desk.rest();
        assert_eq!(desk.lit(), vec![]);
        comes(&mut desk, now);
        desk.rest();
        assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
    }
}

#[test]
fn a_card_that_joins_while_the_kernel_holds_the_screens_back_comes_back_with_them() {
    let mut desk = Desk::with(&[ONE]);
    desk.plug(ONE, 7, 70);
    desk.plug(TWO, 7, 71);
    desk.rest();
    let now = desk.now();
    desk.driver.paused(&mut desk.fake, now);
    desk.fake.lent = vec![ONE, TWO];
    assert!(!desk.driver.resumed(&mut desk.fake, now));
    desk.driver.opens(TWO, Config::default(), now);
    desk.rest();
    assert_eq!(desk.lit(), vec![]);
    desk.fake.lent.clear();
    desk.later(200);
    let now = desk.now();
    assert!(desk.driver.confirmed(&mut desk.fake, now));
    desk.rest();
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
}

#[test]
fn a_card_that_is_taken_anew_forgets_what_it_was_asked() {
    let mut desk = Desk::slow();
    desk.orders();
    let now = desk.now();
    desk.driver.card_replaced(&mut desk.fake, TWO, now);
    desk.rest();
    assert_eq!(desk.orders(), vec![Order::Reset]);
    desk.answers(Ok(()));
    desk.answers(Ok(()));
    assert_eq!(desk.lit(), vec![(ONE, 7), (TWO, 7)]);
    let now = desk.now();
    desk.driver
        .answered(&mut desk.fake, TWO, Err("late".into()));
    assert!(!desk.driver.due(now));
}
