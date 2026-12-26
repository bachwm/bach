use crate::contract::Time;
use crate::identity::{By, Connected, Key, Match, Port, Remembered, recognise};

pub const GRACE: u64 = 6_000;
pub const UNNAMED: u64 = 6_000;
const HELD: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grace {
    Usual,
    Set(u64),
}

impl Grace {
    pub fn millis(self) -> u64 {
        match self {
            Grace::Set(grace) => grace,
            Grace::Usual => GRACE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Attached,
    Held { until: Option<Time> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub id: PlaceId,
    pub key: Option<Key>,
    pub port: Port,
    pub standing: Standing,
    pub temporary_until: Option<Time>,
    frozen_here: bool,
    seen: u64,
}

impl Place {
    pub fn temporary(&self, now: Time) -> bool {
        self.key.is_none()
            && self.temporary_until.is_some_and(|until| {
                self.frozen_here || (self.standing == Standing::Attached && now < until)
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Opened { place: PlaceId },
    Returned { place: PlaceId, by: By },
    Held { place: PlaceId },
    Closed { place: PlaceId },
    Named { place: PlaceId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    pub place: PlaceId,
    pub by: Option<By>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub places: Vec<Given>,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    grace: Grace,
    places: Vec<Place>,
    issued: u64,
    scans: u64,
}

impl Places {
    pub fn new(grace: Grace) -> Places {
        Places {
            grace,
            places: Vec::new(),
            issued: 0,
            scans: 0,
        }
    }

    pub fn places(&self) -> &[Place] {
        &self.places
    }

    pub fn seen(&mut self, connected: &[Connected], now: Time) -> Seen {
        let mut changes = self.expire(now);
        self.scans = self.scans.saturating_add(1);
        let remembered: Vec<Remembered> = self
            .places
            .iter()
            .map(|place| Remembered {
                key: place.key.clone(),
                port: place.port.clone(),
                seen: place.seen,
            })
            .collect();
        let known = self.places.len();
        let mut here = vec![false; known];
        let mut retired = vec![false; known];
        let mut all = Vec::with_capacity(connected.len());
        for (monitor, found) in connected.iter().zip(recognise(&remembered, connected)) {
            let unnamed = monitor
                .key
                .as_ref()
                .and_then(|_| self.unnamed_at(&monitor.port, now));
            if let (Some(index), Match::Known { .. }) = (unnamed, &found)
                && let Some(retire) = retired.get_mut(index)
            {
                *retire = true;
            }
            if let (Some(index), Match::New) = (unnamed, &found)
                && let Some((place, here)) = self.places.get_mut(index).zip(here.get_mut(index))
            {
                *here = true;
                if place.standing != Standing::Attached {
                    changes.push(Change::Returned {
                        place: place.id,
                        by: By::Port,
                    });
                }
                place.standing = Standing::Attached;
                place.key.clone_from(&monitor.key);
                place.temporary_until = None;
                place.frozen_here = false;
                place.seen = self.scans;
                changes.push(Change::Named { place: place.id });
                all.push(Given {
                    place: place.id,
                    by: Some(By::Port),
                });
                continue;
            }
            let back = match found {
                Match::Known { remembered, by } => self
                    .places
                    .get_mut(remembered)
                    .zip(here.get_mut(remembered))
                    .map(|(place, here)| (place, here, by)),
                Match::New => None,
            };
            let given = match back {
                Some((place, here, by)) => {
                    *here = true;
                    if place.standing != Standing::Attached {
                        changes.push(Change::Returned {
                            place: place.id,
                            by,
                        });
                    }
                    place.standing = Standing::Attached;
                    if place.frozen_here && place.key.is_none() && place.temporary_until.is_some() {
                        place.temporary_until = Some(now.after(UNNAMED));
                    }
                    place.frozen_here = false;
                    place.key.clone_from(&monitor.key);
                    place.port.clone_from(&monitor.port);
                    place.seen = self.scans;
                    Given {
                        place: place.id,
                        by: Some(by),
                    }
                }
                None => {
                    self.issued = self.issued.saturating_add(1);
                    let id = PlaceId(self.issued);
                    self.places.push(Place {
                        id,
                        key: monitor.key.clone(),
                        port: monitor.port.clone(),
                        standing: Standing::Attached,
                        temporary_until: monitor.key.is_none().then(|| now.after(UNNAMED)),
                        frozen_here: false,
                        seen: self.scans,
                    });
                    changes.push(Change::Opened { place: id });
                    Given {
                        place: id,
                        by: None,
                    }
                }
            };
            all.push(given);
        }
        let grace = self.grace;
        let mut gone = Vec::new();
        for ((place, here), retired) in self.places.iter_mut().zip(here).zip(retired) {
            if here {
                continue;
            }
            place.frozen_here = false;
            if retired {
                gone.push(place.id);
                changes.push(Change::Closed { place: place.id });
                continue;
            }
            let until = Some(now.after(grace.millis()));
            match place.standing {
                Standing::Attached => {
                    place.standing = Standing::Held { until };
                    changes.push(Change::Held { place: place.id });
                }
                Standing::Held { until: None } => place.standing = Standing::Held { until },
                Standing::Held { until: Some(_) } => {}
            }
        }
        self.places.retain(|place| !gone.contains(&place.id));
        changes.extend(self.cap());
        Seen {
            places: all,
            changes,
        }
    }

    pub fn freeze(&mut self, now: Time) -> Vec<Change> {
        let mut changes = self.expire(now);
        for place in &mut self.places {
            if !place.frozen_here && place.temporary_until.is_some_and(|until| until <= now) {
                place.temporary_until = None;
            }
            if place.standing == Standing::Attached {
                changes.push(Change::Held { place: place.id });
                place.frozen_here = place.temporary_until.is_some();
            }
            place.standing = Standing::Held { until: None };
        }
        changes
    }

    pub fn keep_for(&mut self, grace: Grace) {
        self.grace = grace;
    }

    pub fn expire(&mut self, now: Time) -> Vec<Change> {
        let over = |place: &Place| matches!(place.standing, Standing::Held { until: Some(until) } if until <= now);
        let closed = self
            .places
            .iter()
            .filter(|place| over(place))
            .map(|place| Change::Closed { place: place.id })
            .collect();
        self.places.retain(|place| !over(place));
        closed
    }

    pub fn wake_at(&self) -> Option<Time> {
        self.places
            .iter()
            .filter_map(|place| match place.standing {
                Standing::Held { until } => until,
                Standing::Attached => None,
            })
            .min()
    }

    fn unnamed_at(&self, port: &Port, now: Time) -> Option<usize> {
        self.places
            .iter()
            .position(|place| place.port == *port && place.temporary(now))
    }

    fn cap(&mut self) -> Vec<Change> {
        let mut held: Vec<(Time, PlaceId)> = self
            .places
            .iter()
            .filter_map(|place| match place.standing {
                Standing::Held { until: Some(until) } => Some((until, place.id)),
                _ => None,
            })
            .collect();
        held.sort();
        let extra = held.len().saturating_sub(HELD);
        let dropped: Vec<PlaceId> = held.into_iter().take(extra).map(|(_, id)| id).collect();
        self.places.retain(|place| !dropped.contains(&place.id));
        dropped
            .into_iter()
            .map(|place| Change::Closed { place })
            .collect()
    }
}

impl Default for Places {
    fn default() -> Places {
        Places::new(Grace::Usual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Serial;

    fn port(number: u32) -> Port {
        Port {
            card: "pci-0000:00:02.0".to_string(),
            kind: 10,
            number,
            chain: Vec::new(),
        }
    }

    fn monitor(serial: &str, at: u32) -> Connected {
        Connected {
            key: Some(Key {
                maker: *b"DEL",
                product: 0x4242,
                serial: Some(Serial::Text(serial.to_string())),
                week: 12,
                year: 2024,
            }),
            port: port(at),
        }
    }

    fn twin(at: u32) -> Connected {
        Connected {
            key: Some(Key {
                maker: *b"DEL",
                product: 0x4242,
                serial: None,
                week: 12,
                year: 2024,
            }),
            port: port(at),
        }
    }

    fn silent(at: u32) -> Connected {
        Connected {
            key: None,
            port: port(at),
        }
    }

    fn ids(seen: &Seen) -> Vec<PlaceId> {
        seen.places.iter().map(|given| given.place).collect()
    }

    fn standing(places: &Places, id: PlaceId) -> Option<Standing> {
        places
            .places()
            .iter()
            .find(|place| place.id == id)
            .map(|place| place.standing)
    }

    fn three_seconds() -> Places {
        Places::new(Grace::Set(3_000))
    }

    #[test]
    fn every_monitor_gets_a_place_and_keeps_it_while_it_stays() {
        let mut places = three_seconds();
        let first = places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        assert_eq!(ids(&first), vec![PlaceId(1), PlaceId(2)]);
        assert_eq!(
            first.changes,
            vec![
                Change::Opened { place: PlaceId(1) },
                Change::Opened { place: PlaceId(2) }
            ]
        );
        let again = places.seen(&[monitor("B", 2), monitor("A", 1)], Time(500));
        assert_eq!(ids(&again), vec![PlaceId(2), PlaceId(1)]);
        assert!(again.changes.is_empty());
        assert_eq!(places.wake_at(), None);
    }

    #[test]
    fn a_monitor_that_comes_back_within_the_grace_period_keeps_its_place() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        let gone = places.seen(&[monitor("B", 2)], Time(1_000));
        assert_eq!(ids(&gone), vec![PlaceId(2)]);
        assert_eq!(gone.changes, vec![Change::Held { place: PlaceId(1) }]);
        assert_eq!(places.wake_at(), Some(Time(4_000)));
        assert!(places.expire(Time(3_999)).is_empty());

        let back = places.seen(&[monitor("B", 2), monitor("A", 1)], Time(3_999));
        assert_eq!(ids(&back), vec![PlaceId(2), PlaceId(1)]);
        assert_eq!(
            back.changes,
            vec![Change::Returned {
                place: PlaceId(1),
                by: By::Key
            }]
        );
        assert_eq!(places.wake_at(), None);
        assert!(places.expire(Time(60_000)).is_empty());
    }

    #[test]
    fn a_new_grace_period_counts_for_the_places_held_from_then_on() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        places.seen(&[monitor("B", 2)], Time(1_000));
        places.keep_for(Grace::Set(10_000));
        assert_eq!(
            places.wake_at(),
            Some(Time(4_000)),
            "a hold that runs keeps its end"
        );
        places.seen(&[], Time(2_000));
        assert_eq!(
            places.expire(Time(4_000)),
            vec![Change::Closed { place: PlaceId(1) }]
        );
        assert_eq!(places.wake_at(), Some(Time(12_000)));
        assert!(places.expire(Time(11_999)).is_empty());
        assert_eq!(
            places.expire(Time(12_000)),
            vec![Change::Closed { place: PlaceId(2) }]
        );

        places.keep_for(Grace::Set(0));
        places.seen(&[monitor("A", 1)], Time(13_000));
        places.seen(&[], Time(13_500));
        assert_eq!(
            places.expire(Time(13_500)).len(),
            1,
            "no grace period at all"
        );
    }

    #[test]
    fn a_monitor_keeps_its_place_for_six_seconds_unless_the_settings_say_otherwise() {
        let mut places = Places::default();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(1_000));
        assert_eq!(places.wake_at(), Some(Time(7_000)));
        let back = places.seen(&[monitor("A", 1)], Time(6_999));
        assert_eq!(ids(&back), vec![PlaceId(1)]);
        places.seen(&[], Time(10_000));
        let late = places.seen(&[monitor("A", 1)], Time(16_000));
        assert_eq!(ids(&late), vec![PlaceId(2)]);
    }

    #[test]
    fn a_grace_period_from_the_settings_counts_for_every_monitor() {
        let mut places = Places::new(Grace::Set(2_000));
        places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        places.seen(&[], Time(1_000));
        assert_eq!(
            places.expire(Time(3_000)),
            vec![
                Change::Closed { place: PlaceId(1) },
                Change::Closed { place: PlaceId(2) }
            ]
        );
        assert_eq!(Grace::Set(9_000).millis(), 9_000);
        assert_eq!(Grace::Usual.millis(), GRACE);
    }

    #[test]
    fn a_monitor_that_comes_back_on_another_port_keeps_its_place_too() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(100));
        let back = places.seen(&[monitor("A", 3)], Time(900));
        assert_eq!(ids(&back), vec![PlaceId(1)]);
        assert_eq!(places.places()[0].port, port(3));
    }

    #[test]
    fn after_the_grace_period_the_place_is_closed_and_a_return_gets_a_new_one() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(1_000));
        assert_eq!(
            places.expire(Time(4_000)),
            vec![Change::Closed { place: PlaceId(1) }]
        );
        assert!(places.places().is_empty());
        let back = places.seen(&[monitor("A", 1)], Time(4_001));
        assert_eq!(ids(&back), vec![PlaceId(2)]);
        assert_eq!(back.changes, vec![Change::Opened { place: PlaceId(2) }]);
    }

    #[test]
    fn a_scan_at_the_end_of_the_grace_period_closes_the_place_before_it_matches() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(1_000));
        let late = places.seen(&[monitor("A", 1)], Time(4_000));
        assert_eq!(ids(&late), vec![PlaceId(2)]);
        assert_eq!(
            late.changes,
            vec![
                Change::Closed { place: PlaceId(1) },
                Change::Opened { place: PlaceId(2) }
            ]
        );
    }

    #[test]
    fn another_monitor_in_the_same_port_gets_a_place_of_its_own() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        let swapped = places.seen(&[monitor("C", 1), monitor("B", 2)], Time(1_000));
        assert_eq!(ids(&swapped), vec![PlaceId(3), PlaceId(2)]);
        assert_eq!(
            swapped.changes,
            vec![
                Change::Opened { place: PlaceId(3) },
                Change::Held { place: PlaceId(1) }
            ]
        );
        assert_eq!(
            standing(&places, PlaceId(1)),
            Some(Standing::Held {
                until: Some(Time(4_000))
            })
        );
    }

    #[test]
    fn a_hold_is_not_made_longer_by_later_scans() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(1_000));
        let later = places.seen(&[], Time(2_500));
        assert!(later.changes.is_empty());
        assert_eq!(places.wake_at(), Some(Time(4_000)));
    }

    #[test]
    fn twins_keep_their_places_by_port_and_the_answer_says_so() {
        let mut places = three_seconds();
        places.seen(&[twin(1), twin(2)], Time(0));
        places.seen(&[twin(2)], Time(100));
        let back = places.seen(&[twin(1), twin(2)], Time(200));
        assert_eq!(ids(&back), vec![PlaceId(1), PlaceId(2)]);
        assert_eq!(
            back.changes,
            vec![Change::Returned {
                place: PlaceId(1),
                by: By::Port
            }]
        );
    }

    #[test]
    fn a_monitor_that_says_nothing_about_itself_is_held_by_its_port() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.seen(&[], Time(100));
        let elsewhere = places.seen(&[silent(2)], Time(200));
        assert_eq!(ids(&elsewhere), vec![PlaceId(2)]);
        let back = places.seen(&[silent(1), silent(2)], Time(300));
        assert_eq!(ids(&back), vec![PlaceId(1), PlaceId(2)]);
    }

    #[test]
    fn a_monitor_that_names_itself_late_keeps_its_place() {
        let mut places = three_seconds();
        let first = places.seen(&[silent(1), monitor("B", 2)], Time(0));
        assert_eq!(ids(&first), vec![PlaceId(1), PlaceId(2)]);
        assert_eq!(places.places()[0].temporary_until, Some(Time(UNNAMED)));
        assert_eq!(places.places()[1].temporary_until, None);

        let named = places.seen(&[monitor("A", 1), monitor("B", 2)], Time(1_000));
        assert_eq!(ids(&named), vec![PlaceId(1), PlaceId(2)]);
        assert_eq!(named.changes, vec![Change::Named { place: PlaceId(1) }]);
        assert_eq!(places.places().len(), 2);
        assert_eq!(places.places()[0].key, monitor("A", 1).key);
        assert_eq!(places.places()[0].temporary_until, None);

        places.seen(&[monitor("B", 2)], Time(2_000));
        let back = places.seen(&[monitor("A", 3), monitor("B", 2)], Time(2_500));
        assert_eq!(ids(&back), vec![PlaceId(1), PlaceId(2)]);
    }

    #[test]
    fn a_held_monitor_that_names_itself_late_takes_its_own_place_back() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(100));
        let silent_return = places.seen(&[silent(1)], Time(500));
        assert_eq!(ids(&silent_return), vec![PlaceId(2)]);

        let named = places.seen(&[monitor("A", 1)], Time(1_000));
        assert_eq!(ids(&named), vec![PlaceId(1)]);
        assert_eq!(
            named.changes,
            vec![
                Change::Returned {
                    place: PlaceId(1),
                    by: By::Key
                },
                Change::Closed { place: PlaceId(2) }
            ]
        );
        assert_eq!(places.places().len(), 1);
        assert_eq!(places.wake_at(), None);
    }

    #[test]
    fn a_place_is_temporary_only_while_its_name_may_still_come() {
        let mut places = three_seconds();
        places.seen(&[silent(1), monitor("A", 2)], Time(100));
        let silent_one = |places: &Places| places.places()[0].clone();
        assert!(silent_one(&places).temporary(Time(100)));
        assert!(silent_one(&places).temporary(Time(100 + UNNAMED - 1)));
        assert!(!silent_one(&places).temporary(Time(100 + UNNAMED)));
        assert!(!places.places()[1].temporary(Time(100)));

        places.freeze(Time(200));
        assert!(silent_one(&places).temporary(Time(100 + 10 * UNNAMED)));
        places.seen(&[silent(1), monitor("A", 2)], Time(60_000));
        assert!(silent_one(&places).temporary(Time(60_000 + UNNAMED - 1)));
        assert!(!silent_one(&places).temporary(Time(60_000 + UNNAMED)));

        places.seen(&[monitor("B", 1), monitor("A", 2)], Time(61_000));
        assert!(!silent_one(&places).temporary(Time(61_000)));
    }

    #[test]
    fn a_place_whose_monitor_is_away_is_not_temporary() {
        let mut places = Places::new(Grace::Set(3_000));
        places.seen(&[silent(1)], Time(0));
        assert!(places.places()[0].temporary(Time(50)));
        places.seen(&[], Time(100));
        assert_eq!(places.places().len(), 1);
        assert!(!places.places()[0].temporary(Time(200)));
        let back = places.seen(&[monitor("A", 1)], Time(300));
        assert_eq!(ids(&back), vec![PlaceId(2)]);
    }

    #[test]
    fn a_monitor_still_unnamed_after_a_while_is_known_by_its_port_alone() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        let still = places.seen(&[silent(1)], Time(UNNAMED));
        assert_eq!(ids(&still), vec![PlaceId(1)]);
        let named = places.seen(&[monitor("A", 1)], Time(UNNAMED + 1));
        assert_eq!(ids(&named), vec![PlaceId(2)]);
        assert_eq!(
            named.changes,
            vec![
                Change::Opened { place: PlaceId(2) },
                Change::Held { place: PlaceId(1) }
            ]
        );
    }

    #[test]
    fn a_monitor_that_names_itself_right_after_a_freeze_keeps_its_place() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.freeze(Time(100));
        let named = places.seen(&[monitor("A", 1)], Time(500));
        assert_eq!(ids(&named), vec![PlaceId(1)]);
        assert_eq!(
            named.changes,
            vec![
                Change::Returned {
                    place: PlaceId(1),
                    by: By::Port
                },
                Change::Named { place: PlaceId(1) }
            ]
        );
        assert_eq!(places.places().len(), 1);
        assert_eq!(places.places()[0].standing, Standing::Attached);
        assert_eq!(places.places()[0].key, monitor("A", 1).key);
    }

    #[test]
    fn a_freeze_starts_the_wait_for_a_name_again() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.freeze(Time(100));
        let later = places.seen(&[silent(1)], Time(60_000));
        assert_eq!(ids(&later), vec![PlaceId(1)]);
        assert_eq!(
            places.places()[0].temporary_until,
            Some(Time(60_000 + UNNAMED))
        );
        let named = places.seen(&[monitor("A", 1)], Time(61_000));
        assert_eq!(ids(&named), vec![PlaceId(1)]);
        assert_eq!(named.changes, vec![Change::Named { place: PlaceId(1) }]);
    }

    #[test]
    fn a_nameless_monitor_seen_missing_before_a_freeze_does_not_lend_its_place() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.seen(&[], Time(100));
        places.freeze(Time(200));
        let named = places.seen(&[monitor("A", 1)], Time(500));
        assert_eq!(ids(&named), vec![PlaceId(2)]);
        assert_eq!(named.changes, vec![Change::Opened { place: PlaceId(2) }]);
        assert_eq!(
            standing(&places, PlaceId(1)),
            Some(Standing::Held {
                until: Some(Time(3_500))
            })
        );
    }

    #[test]
    fn a_nameless_monitor_missing_after_a_freeze_does_not_lend_its_place() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.freeze(Time(100));
        places.seen(&[], Time(200));
        let named = places.seen(&[monitor("A", 1)], Time(500));
        assert_eq!(ids(&named), vec![PlaceId(2)]);
        assert_eq!(named.changes, vec![Change::Opened { place: PlaceId(2) }]);
    }

    #[test]
    fn a_freeze_after_the_wait_for_a_name_does_not_start_it_again() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.freeze(Time(UNNAMED));
        let named = places.seen(&[monitor("A", 1)], Time(UNNAMED + 500));
        assert_eq!(ids(&named), vec![PlaceId(2)]);

        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.freeze(Time(10_000));
        let still = places.seen(&[silent(1)], Time(10_500));
        assert_eq!(ids(&still), vec![PlaceId(1)]);
        assert_eq!(places.places()[0].temporary_until, None);
        let named = places.seen(&[monitor("A", 1)], Time(11_000));
        assert_eq!(ids(&named), vec![PlaceId(2)]);
    }

    #[test]
    fn a_second_freeze_keeps_the_wait_for_a_name_stopped() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        places.freeze(Time(100));
        places.freeze(Time(10_000));
        let named = places.seen(&[monitor("A", 1)], Time(10_500));
        assert_eq!(ids(&named), vec![PlaceId(1)]);
        assert!(named.changes.contains(&Change::Named { place: PlaceId(1) }));
    }

    #[test]
    fn a_known_name_after_a_freeze_wins_over_the_temporary_place() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(100));
        places.seen(&[silent(1)], Time(200));
        places.freeze(Time(300));
        let named = places.seen(&[monitor("A", 1)], Time(500));
        assert_eq!(ids(&named), vec![PlaceId(1)]);
        assert_eq!(
            named.changes,
            vec![
                Change::Returned {
                    place: PlaceId(1),
                    by: By::Key
                },
                Change::Closed { place: PlaceId(2) }
            ]
        );
        assert_eq!(places.places().len(), 1);
    }

    #[test]
    fn a_name_that_appears_in_another_port_does_not_take_a_temporary_place() {
        let mut places = three_seconds();
        places.seen(&[silent(1)], Time(0));
        let elsewhere = places.seen(&[silent(1), monitor("A", 2)], Time(500));
        assert_eq!(ids(&elsewhere), vec![PlaceId(1), PlaceId(2)]);
        assert_eq!(
            elsewhere.changes,
            vec![Change::Opened { place: PlaceId(2) }]
        );
    }

    #[test]
    fn a_freeze_holds_every_place_until_the_first_scan_after_it() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        places.seen(&[monitor("A", 1)], Time(1_000));
        let frozen = places.freeze(Time(1_500));
        assert_eq!(frozen, vec![Change::Held { place: PlaceId(1) }]);
        assert_eq!(places.wake_at(), None);
        assert!(places.expire(Time(3_600_000)).is_empty());
        assert_eq!(places.places().len(), 2);

        let thawed = places.seen(&[monitor("B", 2)], Time(3_600_000));
        assert_eq!(ids(&thawed), vec![PlaceId(2)]);
        assert_eq!(
            thawed.changes,
            vec![Change::Returned {
                place: PlaceId(2),
                by: By::Key
            }]
        );
        assert_eq!(places.wake_at(), Some(Time(3_603_000)));
        assert_eq!(
            places.expire(Time(3_603_000)),
            vec![Change::Closed { place: PlaceId(1) }]
        );
    }

    #[test]
    fn no_more_than_sixteen_places_are_held_at_once() {
        let mut places = three_seconds();
        for round in 0..40u32 {
            let name = format!("M{round}");
            places.seen(&[monitor(&name, 1)], Time(u64::from(round) * 10));
            assert!(places.places().len() <= HELD + 1);
        }
        let last = places.seen(&[], Time(400));
        assert_eq!(
            last.changes,
            vec![
                Change::Held { place: PlaceId(40) },
                Change::Closed { place: PlaceId(24) }
            ]
        );
        assert_eq!(places.places().len(), HELD);
        assert_eq!(places.wake_at(), Some(Time(3_250)));
    }

    #[test]
    fn a_place_number_is_never_given_twice() {
        let mut places = Places::new(Grace::Set(0));
        let mut seen = Vec::new();
        for round in 0..20u64 {
            let here = places.seen(&[monitor("A", 1)], Time(round * 2));
            seen.extend(ids(&here));
            places.seen(&[], Time(round * 2 + 1));
        }
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique, seen);
    }

    #[test]
    fn a_text_serial_that_survives_a_firmware_change_keeps_the_place_and_updates_what_is_known() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(100));
        let mut changed = monitor("A", 1);
        if let Some(key) = changed.key.as_mut() {
            key.product = 0x4243;
        }
        let back = places.seen(std::slice::from_ref(&changed), Time(200));
        assert_eq!(
            back.changes,
            vec![Change::Returned {
                place: PlaceId(1),
                by: By::Serial
            }]
        );
        assert_eq!(places.places()[0].key, changed.key);
    }

    #[test]
    fn the_answer_says_for_every_monitor_how_it_was_known() {
        let mut places = three_seconds();
        let first = places.seen(&[twin(1), twin(2), monitor("A", 3)], Time(0));
        assert_eq!(
            first.places,
            vec![
                Given {
                    place: PlaceId(1),
                    by: None
                },
                Given {
                    place: PlaceId(2),
                    by: None
                },
                Given {
                    place: PlaceId(3),
                    by: None
                }
            ]
        );
        let again = places.seen(&[twin(1), twin(2), monitor("A", 3)], Time(100));
        assert!(again.changes.is_empty());
        assert_eq!(
            again.places,
            vec![
                Given {
                    place: PlaceId(1),
                    by: Some(By::Port)
                },
                Given {
                    place: PlaceId(2),
                    by: Some(By::Port)
                },
                Given {
                    place: PlaceId(3),
                    by: Some(By::Key)
                }
            ]
        );
    }

    #[test]
    fn a_freeze_does_not_bring_back_a_place_whose_grace_period_is_over() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1), monitor("B", 2)], Time(0));
        places.seen(&[monitor("B", 2)], Time(1_000));
        let frozen = places.freeze(Time(4_000));
        assert_eq!(
            frozen,
            vec![
                Change::Closed { place: PlaceId(1) },
                Change::Held { place: PlaceId(2) }
            ]
        );
        let thawed = places.seen(&[monitor("A", 1), monitor("B", 2)], Time(4_100));
        assert_eq!(ids(&thawed), vec![PlaceId(3), PlaceId(2)]);
    }

    #[test]
    fn a_freeze_just_before_the_end_of_a_grace_period_keeps_the_place() {
        let mut places = three_seconds();
        places.seen(&[monitor("A", 1)], Time(0));
        places.seen(&[], Time(1_000));
        assert!(places.freeze(Time(3_999)).is_empty());
        let thawed = places.seen(&[monitor("A", 1)], Time(90_000));
        assert_eq!(ids(&thawed), vec![PlaceId(1)]);
    }

    fn crowd(places: &mut Places) -> Vec<Connected> {
        for round in 0..16u32 {
            let name = format!("M{round}");
            places.seen(&[monitor(&name, 1)], Time(u64::from(round)));
        }
        let staying = vec![monitor("X", 1), monitor("Y", 2), monitor("Z", 3)];
        places.seen(&staying, Time(16));
        staying
    }

    #[test]
    fn a_freeze_keeps_more_than_sixteen_places_when_some_were_attached() {
        let mut places = three_seconds();
        let staying = crowd(&mut places);
        assert_eq!(places.places().len(), HELD + 3);
        let frozen = places.freeze(Time(20));
        assert_eq!(
            frozen,
            vec![
                Change::Held { place: PlaceId(17) },
                Change::Held { place: PlaceId(18) },
                Change::Held { place: PlaceId(19) }
            ]
        );
        assert!(places.expire(Time(3_600_000)).is_empty());
        assert_eq!(places.places().len(), HELD + 3);
        assert_eq!(places.wake_at(), None);

        let thawed = places.seen(&staying, Time(3_600_000));
        assert_eq!(ids(&thawed), vec![PlaceId(17), PlaceId(18), PlaceId(19)]);
        assert_eq!(thawed.changes.len(), 3);
        assert_eq!(places.places().len(), HELD + 3);
        assert_eq!(places.wake_at(), Some(Time(3_603_000)));
    }

    #[test]
    fn the_limit_counts_again_at_the_first_scan_after_a_freeze() {
        let mut places = three_seconds();
        crowd(&mut places);
        places.freeze(Time(20));
        let thawed = places.seen(&[], Time(3_600_000));
        assert_eq!(
            thawed.changes,
            vec![
                Change::Closed { place: PlaceId(1) },
                Change::Closed { place: PlaceId(2) },
                Change::Closed { place: PlaceId(3) }
            ]
        );
        assert_eq!(places.places().len(), HELD);
    }
}
