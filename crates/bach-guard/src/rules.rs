use std::fmt::{self, Display, Formatter};

use crate::answer::Answer;

pub type Time = u64;

pub const CHECK_WITHIN_MS: Time = 30_000;
pub const OPENS_WITHIN_MS: Time = 3_000;
const TRY_AGAIN: &str = "That did not work. Try again.";

pub fn wait_after(wrong: u32) -> Time {
    match wrong {
        0 => 0,
        1..=4 => 2_000,
        5..=19 => 30_000,
        _ => 300_000,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub wrong: u32,
    pub until: Time,
    pub checking: bool,
}

impl Display for Note {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        let checking = if self.checking { "checking" } else { "waiting" };
        write!(to, "{} {} {checking}", self.wrong, self.until)
    }
}

impl Note {
    pub fn read(text: &str) -> Option<Note> {
        let mut words = text.split(' ');
        let note = Note {
            wrong: words.next()?.parse().ok()?,
            until: words.next()?.parse().ok()?,
            checking: match words.next()? {
                "checking" => true,
                "waiting" => false,
                _ => return None,
            },
        };
        words.next().is_none().then_some(note)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    Ask,
    Checking,
    Wrong(u32),
    Wait(u64),
    Says(String),
    Unable(String),
}

impl Display for Word {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Word::Ask => write!(to, "ask"),
            Word::Checking => write!(to, "checking"),
            Word::Wrong(count) => write!(to, "wrong {count}"),
            Word::Wait(seconds) => write!(to, "wait {seconds}"),
            Word::Says(text) => write!(to, "says {text}"),
            Word::Unable(why) => write!(to, "unable {why}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Keep(Note),
    Say(Word),
    Check,
    EndCheck,
    Open { lock: u64, sleep: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    Waiting,
    Asked,
    Checking { until: Time, cut: bool },
    Right { until: Time },
}

#[derive(Debug)]
pub struct Rules {
    lock: u64,
    sleep: u64,
    wrong: u32,
    until: Time,
    standing: Standing,
}

impl Rules {
    pub fn new(lock: u64, sleep: u64, note: Note, now: Time) -> Rules {
        let whole = now + wait_after(note.wrong);
        Rules {
            lock,
            sleep,
            wrong: note.wrong,
            until: if note.checking {
                whole
            } else {
                note.until.min(whole)
            },
            standing: Standing::Waiting,
        }
    }

    pub fn follows(&self, note: Note) -> Vec<Act> {
        if note.checking {
            vec![Act::Keep(self.note())]
        } else {
            Vec::new()
        }
    }

    pub fn program_came(&self, now: Time) -> Vec<Act> {
        let checking = matches!(self.standing, Standing::Checking { .. });
        let wrong = self.wrong - u32::from(checking && self.wrong > 0);
        let mut words = Vec::new();
        if wrong > 0 {
            words.push(Word::Wrong(wrong));
        }
        words.push(match self.standing {
            Standing::Waiting => self.wait(now),
            Standing::Asked => Word::Ask,
            Standing::Checking { .. } | Standing::Right { .. } => Word::Checking,
        });
        words.into_iter().map(Act::Say).collect()
    }

    pub fn password(&mut self, now: Time) -> Vec<Act> {
        if self.standing != Standing::Asked {
            return Vec::new();
        }
        self.wrong = self.wrong.saturating_add(1);
        self.until = now + wait_after(self.wrong);
        self.standing = Standing::Checking {
            until: now + CHECK_WITHIN_MS,
            cut: false,
        };
        vec![Act::Keep(self.note()), Act::Say(Word::Checking), Act::Check]
    }

    pub fn check_ended(&mut self, answer: Answer, now: Time) -> Vec<Act> {
        let Standing::Checking { until, cut } = self.standing else {
            return Vec::new();
        };
        let cut = cut || now >= until;
        if answer == Answer::Yes && !cut {
            self.wrong = self.wrong.saturating_sub(1);
            self.until = now;
            self.standing = Standing::Right {
                until: now + OPENS_WITHIN_MS,
            };
            return vec![
                Act::Keep(self.note()),
                Act::Open {
                    lock: self.lock,
                    sleep: self.sleep,
                },
            ];
        }
        self.until = now + wait_after(self.wrong);
        self.standing = Standing::Waiting;
        let told = match answer {
            Answer::Unable(why) if !cut => vec![Word::Unable(why)],
            Answer::No if !cut => vec![Word::Wrong(self.wrong)],
            _ => vec![Word::Says(TRY_AGAIN.to_string()), Word::Wrong(self.wrong)],
        };
        let mut acts = vec![Act::Keep(self.note())];
        acts.extend(told.into_iter().map(Act::Say));
        acts.push(Act::Say(self.wait(now)));
        acts
    }

    pub fn sleeps(&mut self, sleep: u64) -> Vec<Act> {
        self.sleep = sleep;
        match self.standing {
            Standing::Checking { cut: false, .. } => self.cut(),
            Standing::Right { .. } => {
                self.standing = Standing::Waiting;
                Vec::new()
            }
            Standing::Asked => self.ask(),
            Standing::Checking { .. } | Standing::Waiting => Vec::new(),
        }
    }

    pub fn tick(&mut self, now: Time) -> Vec<Act> {
        match self.standing {
            Standing::Checking { until, cut: false } if now >= until => self.cut(),
            Standing::Right { until } if now >= until => self.ask(),
            Standing::Waiting if now >= self.until => self.ask(),
            _ => Vec::new(),
        }
    }

    pub fn due(&self) -> Option<Time> {
        match self.standing {
            Standing::Waiting => Some(self.until),
            Standing::Right { until } | Standing::Checking { until, cut: false } => Some(until),
            Standing::Asked | Standing::Checking { cut: true, .. } => None,
        }
    }

    fn ask(&mut self) -> Vec<Act> {
        self.standing = Standing::Asked;
        vec![Act::Say(Word::Ask)]
    }

    fn cut(&mut self) -> Vec<Act> {
        if let Standing::Checking { cut, .. } = &mut self.standing {
            *cut = true;
        }
        vec![Act::EndCheck]
    }

    fn wait(&self, now: Time) -> Word {
        Word::Wait(self.until.saturating_sub(now).div_ceil(1_000))
    }

    fn note(&self) -> Note {
        Note {
            wrong: self.wrong,
            until: self.until,
            checking: matches!(self.standing, Standing::Checking { .. }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(word: Word) -> Act {
        Act::Say(word)
    }

    fn asked(wrong: u32, now: Time) -> Rules {
        let note = Note {
            wrong,
            until: now,
            checking: false,
        };
        let mut rules = Rules::new(7, 1, note, now);
        assert_eq!(rules.tick(now), [says(Word::Ask)]);
        rules
    }

    fn kept(acts: &[Act]) -> Note {
        let notes: Vec<Note> = acts
            .iter()
            .filter_map(|act| match act {
                Act::Keep(note) => Some(*note),
                _ => None,
            })
            .collect();
        assert_eq!(notes.len(), 1, "{acts:?}");
        notes[0]
    }

    #[test]
    fn the_first_program_is_asked_at_once() {
        let mut rules = Rules::new(7, 1, Note::default(), 90_000);
        assert_eq!(rules.due(), Some(0));
        assert_eq!(rules.program_came(90_000), [says(Word::Wait(0))]);
        assert_eq!(rules.tick(90_000), [says(Word::Ask)]);
        assert_eq!(rules.tick(99_000), []);
        assert_eq!(rules.due(), None);
        assert_eq!(rules.program_came(99_000), [says(Word::Ask)]);
    }

    #[test]
    fn bach_hears_of_a_check_before_it_starts() {
        let mut rules = asked(0, 1_000);
        let checking = Note {
            wrong: 1,
            until: 3_000,
            checking: true,
        };
        assert_eq!(
            rules.password(1_000),
            [Act::Keep(checking), says(Word::Checking), Act::Check]
        );
        assert_eq!(rules.password(1_001), []);
        assert_eq!(rules.program_came(1_002), [says(Word::Checking)]);
    }

    #[test]
    fn a_yes_names_its_lock_and_its_sleep_and_takes_the_try_back() {
        let mut rules = asked(3, 1_000);
        rules.password(1_000);
        let acts = rules.check_ended(Answer::Yes, 1_100);
        assert_eq!(acts[1], Act::Open { lock: 7, sleep: 1 });
        assert_eq!(kept(&acts).wrong, 3);
        assert!(!kept(&acts).checking);

        assert_eq!(rules.password(1_200), []);
        assert_eq!(rules.tick(1_200), []);
        assert_eq!(rules.due(), Some(1_100 + OPENS_WITHIN_MS));
        assert_eq!(rules.tick(1_100 + OPENS_WITHIN_MS), [says(Word::Ask)]);
    }

    #[test]
    fn the_waits_grow_and_a_password_during_one_is_not_looked_at() {
        let mut rules = asked(0, 0);
        let mut now = 0;
        for wrong in 1..=21 {
            let wait = match wrong {
                1..=4 => 2,
                5..=19 => 30,
                _ => 300,
            };
            rules.password(now);
            now += 1_800;
            let acts = rules.check_ended(Answer::No, now);
            assert_eq!(
                acts,
                [
                    Act::Keep(Note {
                        wrong,
                        until: now + wait * 1_000,
                        checking: false
                    }),
                    says(Word::Wrong(wrong)),
                    says(Word::Wait(wait)),
                ]
            );
            for early in [0, 1, wait * 500, wait * 1_000 - 1] {
                assert_eq!(rules.password(now + early), []);
                assert_eq!(rules.tick(now + early), []);
            }
            assert_eq!(rules.due(), Some(now + wait * 1_000));
            now += wait * 1_000;
            assert_eq!(rules.tick(now), [says(Word::Ask)]);
        }
    }

    #[test]
    fn a_new_program_hears_the_count_and_what_is_left_of_the_wait() {
        let mut rules = asked(4, 0);
        rules.password(0);
        rules.check_ended(Answer::No, 2_000);
        assert_eq!(
            rules.program_came(12_001),
            [says(Word::Wrong(5)), says(Word::Wait(20))]
        );
        rules.tick(32_000);
        rules.password(32_000);
        assert_eq!(
            rules.program_came(32_100),
            [says(Word::Wrong(5)), says(Word::Checking)]
        );
    }

    #[test]
    fn a_new_guard_goes_on_where_the_one_before_stood() {
        let mut rules = asked(4, 0);
        let during = kept(&rules.password(0));
        let after = kept(&rules.check_ended(Answer::No, 2_000));

        let mut cut_off = Rules::new(7, 1, during, 20_000);
        let waiting = kept(&cut_off.follows(during));
        assert_eq!(
            waiting,
            Note {
                wrong: 5,
                until: 50_000,
                checking: false
            }
        );
        let mut third = Rules::new(7, 1, waiting, 49_000);
        assert_eq!(third.follows(waiting), []);
        assert_eq!(third.tick(49_999), []);
        assert_eq!(third.tick(50_000), [says(Word::Ask)]);
        assert_eq!(
            cut_off.program_came(20_000),
            [says(Word::Wrong(5)), says(Word::Wait(30))]
        );
        assert_eq!(cut_off.tick(49_999), []);
        assert_eq!(cut_off.tick(50_000), [says(Word::Ask)]);

        let mut later = Rules::new(7, 1, after, 20_000);
        assert_eq!(later.tick(31_999), []);
        assert_eq!(later.tick(32_000), [says(Word::Ask)]);
        assert_eq!(kept(&later.password(32_000)).wrong, 6);

        assert_eq!(
            Rules::new(7, 1, after, 900_000).tick(900_000),
            [says(Word::Ask)]
        );
    }

    #[test]
    fn a_sleep_ends_the_check_and_its_yes_is_worth_nothing() {
        let mut rules = asked(0, 0);
        rules.password(0);
        assert_eq!(rules.sleeps(2), [Act::EndCheck]);
        assert_eq!(rules.sleeps(3), []);
        assert_eq!(rules.due(), None);
        let acts = rules.check_ended(Answer::Yes, 500);
        assert_eq!(kept(&acts).wrong, 1);
        assert!(!acts.iter().any(|act| matches!(act, Act::Open { .. })));
        assert!(acts.contains(&says(Word::Wrong(1))));

        assert_eq!(rules.tick(300_000), [says(Word::Ask)]);
        rules.password(300_000);
        let acts = rules.check_ended(Answer::Yes, 300_100);
        assert_eq!(acts[1], Act::Open { lock: 7, sleep: 3 });
        assert_eq!(rules.sleeps(4), []);
        assert_eq!(rules.tick(300_200), [says(Word::Ask)]);
        assert_eq!(rules.sleeps(5), [says(Word::Ask)]);
    }

    #[test]
    fn a_check_without_an_end_is_cut_after_thirty_seconds() {
        let mut rules = asked(0, 0);
        rules.password(0);
        assert_eq!(rules.due(), Some(CHECK_WITHIN_MS));
        assert_eq!(rules.tick(CHECK_WITHIN_MS - 1), []);
        assert_eq!(rules.tick(CHECK_WITHIN_MS), [Act::EndCheck]);
        assert_eq!(rules.tick(CHECK_WITHIN_MS + 1), []);
        let acts = rules.check_ended(Answer::Yes, CHECK_WITHIN_MS + 5);
        assert_eq!(acts[1], says(Word::Says(TRY_AGAIN.to_string())));
        assert_eq!(kept(&acts).until, CHECK_WITHIN_MS + 5 + 2_000);
    }

    #[test]
    fn a_yes_that_is_seen_after_the_deadline_is_late_also_when_no_tick_came_before() {
        for (ended, opens) in [
            (CHECK_WITHIN_MS - 1, true),
            (CHECK_WITHIN_MS, false),
            (CHECK_WITHIN_MS + 1, false),
        ] {
            let mut rules = asked(0, 0);
            rules.password(0);
            let acts = rules.check_ended(Answer::Yes, ended);
            assert_eq!(acts.contains(&Act::Open { lock: 7, sleep: 1 }), opens);
            assert_eq!(kept(&acts).wrong, u32::from(!opens), "{ended}");
        }
    }

    #[test]
    fn a_check_that_could_not_be_made_or_broke_counts_too() {
        let mut rules = asked(0, 0);
        rules.password(0);
        let acts = rules.check_ended(Answer::Unable("no file".to_string()), 100);
        assert_eq!(acts[1], says(Word::Unable("no file".to_string())));
        assert_eq!(kept(&acts).wrong, 1);
        rules.tick(5_000);
        rules.password(5_000);
        let acts = rules.check_ended(Answer::Broken, 5_100);
        assert_eq!(acts[1], says(Word::Says(TRY_AGAIN.to_string())));
        assert_eq!(acts[2], says(Word::Wrong(2)));
        assert_eq!(rules.check_ended(Answer::Yes, 5_200), []);
    }

    #[test]
    fn a_note_comes_back_as_it_was_written() {
        for note in [
            Note::default(),
            Note {
                wrong: u32::MAX,
                until: Time::MAX,
                checking: true,
            },
        ] {
            assert_eq!(Note::read(&note.to_string()), Some(note));
        }
        for text in ["", "1", "1 2", "1 2 maybe", "1 2 waiting 3", "x 2 waiting"] {
            assert_eq!(Note::read(text), None, "{text}");
        }
    }

    struct Dice(u64);

    impl Dice {
        fn throw(&mut self, sides: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % sides
        }
    }

    #[test]
    fn no_order_of_events_makes_guessing_cheaper() {
        for seed in 1..=300 {
            let mut dice = Dice(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
            let mut now = 0;
            let mut sleep = 1;
            let mut rules = Rules::new(7, sleep, Note::default(), now);
            let mut note = Note::default();
            let mut counted = 0;
            let mut runs = false;
            let mut cut = false;
            let mut may_start = 0;
            let mut late_from = 0;
            let mut checks = 0;
            for _ in 0..400 {
                now += [0, 1, 999, 2_000, 30_000, 299_999][dice.throw(6) as usize];
                let acts = match dice.throw(8) {
                    0..=2 => rules.password(now),
                    3 if runs => {
                        runs = false;
                        let yes = dice.throw(4) == 0;
                        let answer = match dice.throw(3) {
                            _ if yes => Answer::Yes,
                            0 => Answer::No,
                            1 => Answer::Broken,
                            _ => Answer::Unable(String::new()),
                        };
                        let acts = rules.check_ended(answer, now);
                        let opens = acts.contains(&Act::Open { lock: 7, sleep });
                        assert_eq!(opens, yes && !cut && now < late_from);
                        counted -= u32::from(opens);
                        may_start = if opens {
                            now
                        } else {
                            now + wait_after(counted)
                        };
                        acts
                    }
                    4 => {
                        sleep += 1;
                        cut = true;
                        rules.sleeps(sleep)
                    }
                    5 => rules.program_came(now),
                    6 if dice.throw(4) == 0 => {
                        if std::mem::take(&mut runs) {
                            may_start = now + wait_after(counted);
                        }
                        rules = Rules::new(7, sleep, note, now);
                        rules.follows(note)
                    }
                    _ => {
                        let acts = rules.tick(now);
                        cut |= acts.contains(&Act::EndCheck);
                        acts
                    }
                };
                for act in &acts {
                    match act {
                        Act::Keep(one) => note = *one,
                        Act::Check => {
                            assert!(!runs, "two checks at once, seed {seed}");
                            assert!(note.checking);
                            assert!(now >= may_start, "seed {seed}");
                            [runs, cut] = [true, false];
                            late_from = now + CHECK_WITHIN_MS;
                            counted += 1;
                            checks += 1;
                        }
                        _ => {}
                    }
                }
                assert_eq!(note.wrong, counted, "seed {seed}");
                assert_eq!(rules.wrong, counted, "seed {seed}");
            }
            assert!(checks > 0, "seed {seed} checked nothing");
        }
    }
}
