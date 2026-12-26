use super::greetd::Said;
use super::slept::Time;
use crate::answer::{TEXTS, shown};

pub const ANSWER_WITHIN_MS: Time = 120_000;
pub const GREETD_WITHIN_MS: Time = 60_000;
pub const START_WITHIN_MS: Time = 5_000;
const ERRORS: u32 = 3;
const NOTICES: usize = 100;
const NOT_RIGHT: &str = "The name or the password is not right.";
const RAN_OUT: &str = "The password has run out. Change it on another console.";
const ENDED: &str = "This account has run out.";
const TOO_MUCH: &str = "The system said too much without asking anything.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Name,
    Secret,
    Open,
    Session,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    Ask {
        number: u32,
        kind: Kind,
        text: String,
    },
    Checking,
    Wrong(String),
    Says(String),
    Starting,
    Unable(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Cancel,
    Name,
    Answer,
    Nothing,
    Start(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Note,
    Say(Word),
    Pass(Pass),
    Started,
    GiveUp(String),
    Fail(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Clean,
    Asked(Kind),
    Goes,
    Dropped,
    Over,
}

#[derive(Debug)]
pub struct Rules {
    choices: usize,
    listens: bool,
    stage: Stage,
    number: u32,
    until: Time,
    waits: Option<Pass>,
    errors: u32,
    notices: usize,
    text: String,
}

impl Rules {
    pub fn new(choices: usize) -> Rules {
        Rules {
            choices,
            listens: false,
            stage: Stage::Clean,
            number: 0,
            until: Time::MAX,
            waits: None,
            errors: 0,
            notices: 0,
            text: String::new(),
        }
    }

    pub fn somebody_came(&mut self, now: Time) -> Vec<Act> {
        self.listens = true;
        self.drops(now)
    }

    pub fn nobody_listens(&mut self, now: Time) -> Vec<Act> {
        self.listens = false;
        self.drops(now)
    }

    pub fn is_the_question(&self, number: u32) -> bool {
        self.asked().is_some() && self.number == number
    }

    pub fn asked(&self) -> Option<Kind> {
        match self.stage {
            Stage::Asked(kind) => Some(kind),
            _ => None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_waiting(&self) -> bool {
        self.waits.is_some()
    }

    pub fn nothing_was_sent(&mut self) {
        self.waits = None;
    }

    pub fn answered(&mut self, empty: bool, now: Time) -> Vec<Act> {
        if self.is_late(now) {
            return self.tick(now);
        }
        match self.asked() {
            Some(Kind::Name) if !empty => self.goes(Pass::Name, now),
            Some(Kind::Open) => self.goes(Pass::Answer, now),
            Some(Kind::Secret) if !empty => self.goes(Pass::Answer, now),
            Some(kind @ (Kind::Name | Kind::Secret)) => self.asks(kind, now),
            Some(Kind::Session) | None => Vec::new(),
        }
    }

    pub fn chosen(&mut self, choice: usize, now: Time) -> Vec<Act> {
        if self.asked() != Some(Kind::Session) || !(1..=self.choices).contains(&choice) {
            return Vec::new();
        }
        if self.is_late(now) {
            return self.tick(now);
        }
        self.goes(Pass::Start(choice), now)
    }

    pub fn given_up(&mut self, now: Time) -> Vec<Act> {
        self.drops(now)
    }

    pub fn greetd_said(&mut self, said: Said, now: Time) -> Vec<Act> {
        if self.is_late(now) && self.waits.is_some() {
            return self.tick(now);
        }
        let Some(waited) = self.waits.take() else {
            return self.fails("greetd spoke without being asked");
        };
        let was_dropped = self.stage == Stage::Dropped;
        match (waited, said) {
            (Pass::Start(_), Said::Success) => {
                self.stage = Stage::Over;
                vec![Act::Say(Word::Starting), Act::Started]
            }
            (Pass::Cancel, Said::Success) => {
                self.notices = 0;
                if self.listens {
                    let mut acts = vec![Act::Note];
                    acts.extend(self.asks(Kind::Name, now));
                    acts
                } else {
                    self.stage = Stage::Clean;
                    Vec::new()
                }
            }
            (Pass::Cancel, said) => {
                let why = match said {
                    Said::No(why) | Said::Error(why) => why,
                    _ => return self.fails("greetd asked something after a login was cancelled"),
                };
                self.errors += 1;
                if self.errors >= ERRORS {
                    return self.gives_up(&why);
                }
                self.drops(now)
            }
            _ if was_dropped => self.drops(now),
            (_, Said::Success) => {
                self.errors = 0;
                self.text.clear();
                self.asks(Kind::Session, now)
            }
            (_, Said::Question { secret, text }) => {
                self.errors = 0;
                self.notices = 0;
                self.text = shown(&text);
                self.asks(if secret { Kind::Secret } else { Kind::Open }, now)
            }
            (_, Said::Notice(text)) => {
                self.notices += 1;
                if self.notices >= NOTICES {
                    return self.is_wrong(TOO_MUCH, now);
                }
                let mut acts = Vec::new();
                let text = shown(&text);
                if self.notices <= TEXTS && !text.is_empty() {
                    acts.push(Act::Say(Word::Says(text)));
                }
                acts.push(self.passes(Pass::Nothing, now));
                acts
            }
            (_, Said::No(why)) => {
                self.errors = 0;
                self.is_wrong(in_words(&why), now)
            }
            (_, Said::Error(why)) => {
                self.errors += 1;
                if self.errors >= ERRORS {
                    self.gives_up(&why)
                } else {
                    self.is_wrong(&why, now)
                }
            }
        }
    }

    pub fn tick(&mut self, now: Time) -> Vec<Act> {
        if !self.is_late(now) {
            return Vec::new();
        }
        match self.waits {
            Some(Pass::Start(_)) => self.fails("greetd did not say whether it starts the session"),
            Some(_) => self.fails("greetd does not answer"),
            None => self.drops(now),
        }
    }

    fn is_late(&self, now: Time) -> bool {
        self.due().is_some_and(|due| now >= due)
    }

    pub fn due(&self) -> Option<Time> {
        let counts = self.waits.is_some() || self.asked().is_some();
        counts.then_some(self.until)
    }

    fn asks(&mut self, kind: Kind, now: Time) -> Vec<Act> {
        self.number = self.number.wrapping_add(1);
        self.stage = Stage::Asked(kind);
        self.until = now.saturating_add(ANSWER_WITHIN_MS);
        let text = match kind {
            Kind::Secret | Kind::Open => self.text.clone(),
            Kind::Name | Kind::Session => String::new(),
        };
        vec![Act::Say(Word::Ask {
            number: self.number,
            kind,
            text,
        })]
    }

    fn goes(&mut self, pass: Pass, now: Time) -> Vec<Act> {
        self.stage = Stage::Goes;
        vec![Act::Say(Word::Checking), self.passes(pass, now)]
    }

    fn passes(&mut self, pass: Pass, now: Time) -> Act {
        let within = match pass {
            Pass::Start(_) => START_WITHIN_MS,
            _ => GREETD_WITHIN_MS,
        };
        self.waits = Some(pass);
        self.until = now.saturating_add(within);
        Act::Pass(pass)
    }

    fn drops(&mut self, now: Time) -> Vec<Act> {
        if self.stage == Stage::Over {
            return Vec::new();
        }
        self.stage = Stage::Dropped;
        self.text.clear();
        if self.waits.is_some() {
            return Vec::new();
        }
        vec![self.passes(Pass::Cancel, now)]
    }

    fn is_wrong(&mut self, why: &str, now: Time) -> Vec<Act> {
        let mut acts = vec![Act::Say(Word::Wrong(shown(why)))];
        acts.extend(self.drops(now));
        acts
    }

    fn gives_up(&mut self, why: &str) -> Vec<Act> {
        self.stage = Stage::Over;
        let why = shown(why);
        vec![Act::Say(Word::Unable(why.clone())), Act::GiveUp(why)]
    }

    fn fails(&mut self, why: &str) -> Vec<Act> {
        self.stage = Stage::Over;
        self.waits = None;
        vec![Act::Fail(why.to_string())]
    }
}

fn in_words(why: &str) -> &str {
    let usual = [
        ("AUTH_ERR", NOT_RIGHT),
        ("USER_UNKNOWN", NOT_RIGHT),
        ("MAXTRIES", NOT_RIGHT),
        ("PERM_DENIED", NOT_RIGHT),
        ("NEW_AUTHTOK_REQD", RAN_OUT),
        ("ACCT_EXPIRED", ENDED),
    ];
    let known = usual.iter().find(|(code, _)| why.contains(code));
    known.map_or(why, |(_, words)| words)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Time = 1_000;

    fn question(secret: bool, text: &str) -> Said {
        Said::Question {
            secret,
            text: text.to_string(),
        }
    }

    fn ask(number: u32, kind: Kind, text: &str) -> Act {
        Act::Say(Word::Ask {
            number,
            kind,
            text: text.to_string(),
        })
    }

    fn asked_for_a_name() -> Rules {
        let mut rules = Rules::new(2);
        assert_eq!(rules.somebody_came(NOW), [Act::Pass(Pass::Cancel)]);
        assert_eq!(rules.asked(), None);
        assert_eq!(
            rules.greetd_said(Said::Success, NOW),
            [Act::Note, ask(1, Kind::Name, "")]
        );
        rules
    }

    fn asked_for_a_password() -> Rules {
        let mut rules = asked_for_a_name();
        assert_eq!(
            rules.answered(false, NOW),
            [Act::Say(Word::Checking), Act::Pass(Pass::Name)]
        );
        assert_eq!(
            rules.greetd_said(question(true, "Password: "), NOW),
            [ask(2, Kind::Secret, "Password:")]
        );
        rules
    }

    fn asked_for_a_session() -> Rules {
        let mut rules = asked_for_a_password();
        rules.answered(false, NOW);
        assert_eq!(
            rules.greetd_said(Said::Success, NOW),
            [ask(3, Kind::Session, "")]
        );
        rules
    }

    #[test]
    fn a_name_a_password_and_a_session() {
        let mut rules = asked_for_a_session();
        for choice in [0, 3] {
            assert_eq!(rules.chosen(choice, NOW), []);
        }
        assert_eq!(
            rules.chosen(2, NOW),
            [Act::Say(Word::Checking), Act::Pass(Pass::Start(2))]
        );
        assert_eq!(rules.due(), Some(NOW + START_WITHIN_MS));
        assert_eq!(
            rules.greetd_said(Said::Success, NOW),
            [Act::Say(Word::Starting), Act::Started]
        );
        assert_eq!(rules.due(), None);
        assert_eq!(rules.somebody_came(NOW), []);
    }

    #[test]
    fn a_wrong_password_is_cancelled_before_the_name_is_asked_again() {
        let mut rules = asked_for_a_password();
        rules.answered(false, NOW);
        assert_eq!(
            rules.greetd_said(Said::No("pam_authenticate: AUTH_ERR".to_string()), NOW),
            [
                Act::Say(Word::Wrong(NOT_RIGHT.to_string())),
                Act::Pass(Pass::Cancel)
            ]
        );
        assert_eq!(
            rules.greetd_said(Said::Success, NOW),
            [Act::Note, ask(3, Kind::Name, "")]
        );
        assert_eq!(in_words("pam_acct_mgmt: ACCT_EXPIRED"), ENDED);
        assert_eq!(
            in_words("pam_setcred: SERVICE_ERR"),
            "pam_setcred: SERVICE_ERR"
        );
    }

    #[test]
    fn a_second_question_is_asked_and_a_notice_is_answered_with_nothing() {
        let mut rules = asked_for_a_password();
        rules.answered(false, NOW);
        for text in ["Runs out in 3 days", ""] {
            let acts = rules.greetd_said(Said::Notice(text.to_string()), NOW);
            let shown = (!text.is_empty()).then(|| Act::Say(Word::Says(text.to_string())));
            let nothing = Act::Pass(Pass::Nothing);
            assert_eq!(acts, shown.into_iter().chain([nothing]).collect::<Vec<_>>());
        }
        assert_eq!(
            rules.greetd_said(question(false, "Code"), NOW),
            [ask(3, Kind::Open, "Code")]
        );
        assert_eq!(
            rules.answered(true, NOW),
            [Act::Say(Word::Checking), Act::Pass(Pass::Answer)]
        );
    }

    #[test]
    fn notices_without_end_end_the_login() {
        let mut rules = asked_for_a_password();
        rules.answered(false, NOW);
        let mut said = 0;
        for _ in 1..NOTICES {
            let acts = rules.greetd_said(Said::Notice("again".to_string()), NOW);
            said += acts.len() - 1;
            assert_eq!(acts.last(), Some(&Act::Pass(Pass::Nothing)));
        }
        assert_eq!(said, TEXTS);
        let acts = rules.greetd_said(Said::Notice("again".to_string()), NOW);
        assert_eq!(
            acts,
            [
                Act::Say(Word::Wrong(TOO_MUCH.to_string())),
                Act::Pass(Pass::Cancel)
            ]
        );
    }

    #[test]
    fn an_empty_answer_to_a_secret_question_never_reaches_greetd() {
        let mut rules = asked_for_a_password();
        assert_eq!(
            rules.answered(true, NOW),
            [ask(3, Kind::Secret, "Password:")]
        );
        assert_eq!(
            asked_for_a_name().answered(true, NOW),
            [ask(2, Kind::Name, "")]
        );
    }

    #[test]
    fn a_login_that_nobody_draws_is_cancelled_and_asks_nothing() {
        let mut rules = asked_for_a_password();
        assert!(rules.is_the_question(2));
        assert!(!rules.is_the_question(1));
        assert_eq!(rules.nobody_listens(NOW), [Act::Pass(Pass::Cancel)]);
        assert!(!rules.is_the_question(2));
        assert_eq!(rules.greetd_said(Said::Success, NOW), []);
        assert_eq!(rules.due(), None);
        assert_eq!(rules.somebody_came(NOW), [Act::Pass(Pass::Cancel)]);
        assert_eq!(
            rules.greetd_said(Said::Success, NOW),
            [Act::Note, ask(3, Kind::Name, "")]
        );
    }

    #[test]
    fn a_question_is_given_up_after_two_minutes() {
        for mut rules in [asked_for_a_password(), asked_for_a_session()] {
            assert_eq!(rules.tick(NOW + ANSWER_WITHIN_MS - 1), []);
            assert_eq!(
                rules.tick(NOW + ANSWER_WITHIN_MS),
                [Act::Pass(Pass::Cancel)]
            );
            assert_eq!(rules.chosen(1, NOW), []);
            assert_eq!(rules.answered(false, NOW), []);
        }
    }

    #[test]
    fn what_comes_too_late_counts_for_nothing_though_nobody_looked_at_the_clock() {
        let late = NOW + ANSWER_WITHIN_MS;
        let cancelled = [Act::Pass(Pass::Cancel)];
        assert_eq!(asked_for_a_password().answered(false, late), cancelled);
        assert_eq!(asked_for_a_session().chosen(1, late), cancelled);
        let mut started = asked_for_a_session();
        started.chosen(1, NOW);
        let acts = started.greetd_said(Said::Success, NOW + START_WITHIN_MS);
        assert!(matches!(acts[..], [Act::Fail(_)]), "{acts:?}");
        let mut asked = asked_for_a_password();
        asked.answered(false, NOW);
        let acts = asked.greetd_said(Said::Success, NOW + GREETD_WITHIN_MS);
        assert!(matches!(acts[..], [Act::Fail(_)]), "{acts:?}");
    }

    #[test]
    fn a_word_that_was_not_sent_is_not_waited_for() {
        let mut rules = asked_for_a_password();
        rules.answered(false, NOW);
        rules.nothing_was_sent();
        assert_eq!(rules.somebody_came(NOW), [Act::Pass(Pass::Cancel)]);
    }

    #[test]
    fn a_greetd_that_is_silent_ends_it() {
        let mut started = asked_for_a_session();
        started.chosen(1, NOW);
        assert_eq!(started.tick(NOW + START_WITHIN_MS - 1), []);
        let acts = started.tick(NOW + START_WITHIN_MS);
        assert!(matches!(acts[..], [Act::Fail(_)]), "{acts:?}");
        let mut asked = asked_for_a_password();
        asked.answered(false, NOW);
        asked.given_up(NOW + 1);
        assert_eq!(asked.tick(NOW + GREETD_WITHIN_MS - 1), []);
        let acts = asked.tick(NOW + GREETD_WITHIN_MS);
        assert!(matches!(acts[..], [Act::Fail(_)]), "{acts:?}");
    }

    #[test]
    fn what_greetd_says_to_a_login_that_was_given_up_counts_for_nothing() {
        for said in [
            Said::Success,
            question(true, "Password"),
            Said::Notice("Hello".to_string()),
            Said::No("no".to_string()),
            Said::Error("oh".to_string()),
        ] {
            let mut rules = asked_for_a_password();
            rules.answered(false, NOW);
            assert_eq!(rules.somebody_came(NOW), []);
            assert_eq!(rules.greetd_said(said, NOW), [Act::Pass(Pass::Cancel)]);
            assert_eq!(
                rules.greetd_said(Said::Success, NOW),
                [Act::Note, ask(3, Kind::Name, "")]
            );
        }
    }

    #[test]
    fn a_session_that_is_planned_cannot_be_called_back() {
        let mut rules = asked_for_a_session();
        rules.chosen(1, NOW);
        assert_eq!(rules.somebody_came(NOW), []);
        assert_eq!(
            rules.greetd_said(Said::Success, NOW).last(),
            Some(&Act::Started)
        );
        let mut rules = asked_for_a_session();
        rules.chosen(1, NOW);
        assert_eq!(
            rules.greetd_said(Said::Error("busy".to_string()), NOW),
            [
                Act::Say(Word::Wrong("busy".to_string())),
                Act::Pass(Pass::Cancel)
            ]
        );
    }

    #[test]
    fn a_greetd_that_answers_only_errors_is_given_up_on() {
        let error = || Said::Error("broken".to_string());
        let given_up = [
            Act::Say(Word::Unable("broken".to_string())),
            Act::GiveUp("broken".to_string()),
        ];
        let mut rules = Rules::new(1);
        rules.somebody_came(NOW);
        for _ in 1..ERRORS {
            assert_eq!(rules.greetd_said(error(), NOW), [Act::Pass(Pass::Cancel)]);
        }
        assert_eq!(rules.greetd_said(error(), NOW), given_up);

        let mut rules = asked_for_a_name();
        for _ in 1..ERRORS {
            rules.answered(false, NOW);
            rules.greetd_said(error(), NOW);
            rules.greetd_said(Said::Success, NOW);
        }
        rules.answered(false, NOW);
        assert_eq!(rules.greetd_said(error(), NOW), given_up);
        assert_eq!(rules.due(), None);
    }

    #[test]
    fn a_word_that_nobody_asked_for_fails() {
        let mut rules = asked_for_a_name();
        let acts = rules.greetd_said(Said::Success, NOW);
        assert!(matches!(acts[..], [Act::Fail(_)]), "{acts:?}");
    }

    #[derive(Default)]
    struct Watched {
        waits: Option<Pass>,
        clean: bool,
        let_in: bool,
        over: bool,
    }

    impl Watched {
        fn sees(&mut self, acts: &[Act]) {
            for act in acts {
                assert!(!self.over, "nothing follows the end: {act:?}");
                match act {
                    Act::Pass(pass) => {
                        assert_eq!(self.waits, None, "one request at a time");
                        match pass {
                            Pass::Name => assert!(self.clean, "cancelled before a new login"),
                            Pass::Start(_) => assert!(self.let_in, "only who was let in"),
                            _ => {}
                        }
                        self.clean = false;
                        self.waits = Some(*pass);
                    }
                    Act::Started | Act::GiveUp(_) | Act::Fail(_) => self.over = true,
                    Act::Note | Act::Say(_) => {}
                }
            }
        }

        fn hears(&mut self, said: &Said) {
            let waited = self.waits.take();
            let good = *said == Said::Success;
            self.clean = good && waited == Some(Pass::Cancel);
            self.let_in = good && !self.clean;
        }
    }

    #[test]
    fn nobody_gets_in_without_a_yes_whatever_happens() {
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut any = |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let mut started = 0;
        for _ in 0..3_000 {
            let mut rules = Rules::new(2);
            let mut watched = Watched::default();
            let mut now = NOW;
            for _ in 0..200 {
                now += any(20) * any(300);
                let acts = match any(40) {
                    0 => rules.somebody_came(now),
                    1 if any(3) == 0 => rules.nobody_listens(now),
                    1 => rules.given_up(now),
                    2..6 => rules.tick(now),
                    6..12 => rules.chosen(usize::try_from(any(4)).expect("small"), now),
                    12..20 => rules.answered(any(5) == 0, now),
                    _ if watched.waits.is_some() => {
                        let said = match any(8) {
                            0 => question(true, "Password"),
                            1 => Said::Notice("Hello".to_string()),
                            2 => Said::No("no".to_string()),
                            3 => Said::Error("oh".to_string()),
                            _ => Said::Success,
                        };
                        watched.hears(&said);
                        rules.greetd_said(said, now)
                    }
                    _ => Vec::new(),
                };
                started += usize::from(acts.contains(&Act::Started));
                watched.sees(&acts);
                if watched.over {
                    break;
                }
            }
        }
        assert!(started > 100, "{started}");
    }
}
