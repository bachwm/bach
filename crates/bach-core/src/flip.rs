use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::padlock::Mark;

pub const DEADLINE: Duration = Duration::from_secs(1);
pub const SWITCHING: Duration = Duration::from_secs(5);
pub const REFUSALS_IN_A_ROW: u8 = 3;
pub const FAILURE_TOLD: usize = 200;

pub fn kept_failing(screen: usize, connector: u32, last: &str) -> String {
    let mut told: String = last.chars().take(FAILURE_TOLD).collect();
    if told.len() < last.len() {
        told.push_str(" [cut]");
    }
    format!(
        "screen {screen} (connector {connector}) could not show {REFUSALS_IN_A_ROW} frames in a row; it is switched off and set up again; last: {told}"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Waiting(Instant),
    Stalled,
    GivenUp,
    Refused(Instant),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Began,
    Goes,
    TooLong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    Draw,
    Stall,
    Wait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacer {
    phase: Phase,
    outstanding: bool,
    refusals: u8,
    lost: bool,
    late: bool,
    patience: Duration,
    switches: bool,
    busy: Option<Instant>,
}

impl Default for Pacer {
    fn default() -> Self {
        Self {
            phase: Phase::Ready,
            outstanding: false,
            refusals: 0,
            lost: false,
            late: false,
            patience: DEADLINE,
            switches: false,
            busy: None,
        }
    }
}

impl Pacer {
    pub fn submitted(&mut self, now: Instant) {
        self.handed_over(now, DEADLINE);
    }

    pub fn switched(&mut self, now: Instant) {
        self.handed_over(now, SWITCHING);
    }

    fn handed_over(&mut self, now: Instant, patience: Duration) {
        self.waits(now, patience);
        self.accepted();
    }

    pub fn sent(&mut self, now: Instant) {
        self.waits(now, DEADLINE);
    }

    fn waits(&mut self, now: Instant, patience: Duration) {
        self.phase = Phase::Waiting(now);
        self.outstanding = true;
        self.late = false;
        self.patience = patience;
        self.switches = patience == SWITCHING;
    }

    fn accepted(&mut self) {
        self.refusals = 0;
        self.busy = None;
    }

    pub fn put_off(&mut self, now: Instant) {
        if let Phase::Waiting(since) = &mut self.phase
            && self.outstanding
            && !self.lost
        {
            *since = now;
        }
    }

    pub fn waits_for_a_frame(&self) -> bool {
        self.outstanding
    }

    pub fn switching(&self) -> bool {
        self.patience == SWITCHING
    }

    pub fn frame_switches(&self) -> bool {
        self.switches
    }

    pub fn switch_ends(&self, now: Instant) -> Option<Instant> {
        let Phase::Waiting(since) = self.phase else {
            return None;
        };
        let ends = since + self.patience;
        (self.switching() && now <= ends).then_some(ends)
    }

    pub fn completed(&mut self) -> bool {
        if !self.outstanding {
            return false;
        }
        self.outstanding = false;
        self.late = false;
        self.accepted();
        if self.phase != Phase::GivenUp && !self.lost {
            self.phase = Phase::Ready;
        }
        true
    }

    pub fn lose(&mut self, now: Instant) {
        self.lost = true;
        self.patience = DEADLINE;
        if self.phase != Phase::GivenUp {
            self.phase = Phase::Waiting(now);
        }
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    pub fn tick(&mut self, display_ready: bool, now: Instant) -> Tick {
        if !display_ready {
            return Tick::Wait;
        }
        match self.phase {
            Phase::Ready if !self.outstanding => Tick::Draw,
            Phase::Waiting(since) if now.saturating_duration_since(since) > self.patience => {
                self.phase = Phase::Stalled;
                self.late = self.outstanding;
                Tick::Stall
            }
            Phase::Refused(since)
                if !self.outstanding && now.saturating_duration_since(since) > DEADLINE =>
            {
                self.phase = Phase::Ready;
                Tick::Draw
            }
            Phase::Ready
            | Phase::Waiting(_)
            | Phase::Stalled
            | Phase::GivenUp
            | Phase::Refused(_) => Tick::Wait,
        }
    }

    pub fn not_taken(&mut self) {
        self.outstanding = false;
        self.phase = Phase::Ready;
    }

    pub fn refused(&mut self, now: Instant) -> bool {
        self.rests_after_a_refusal(now);
        self.refusals = self.refusals.saturating_add(1);
        self.refusals >= REFUSALS_IN_A_ROW
    }

    pub fn busy(&mut self, now: Instant, first: bool) -> Busy {
        if first {
            return Busy::TooLong;
        }
        let Some(since) = self.busy else {
            self.busy = Some(now);
            return Busy::Began;
        };
        if now.saturating_duration_since(since) > SWITCHING {
            return Busy::TooLong;
        }
        Busy::Goes
    }

    pub fn refused_by_the_seat(&mut self, now: Instant) {
        self.rests_after_a_refusal(now);
    }

    fn rests_after_a_refusal(&mut self, now: Instant) {
        if !self.outstanding {
            self.phase = Phase::Refused(now);
        }
    }

    pub fn was_refused(&self) -> bool {
        self.refusals > 0
    }

    pub fn can_draw(&self) -> bool {
        self.phase == Phase::Ready && !self.outstanding
    }

    pub fn stalled(&self) -> bool {
        matches!(self.phase, Phase::Stalled | Phase::GivenUp)
    }

    pub fn overdue(&self, now: Instant) -> bool {
        self.late
            || match self.phase {
                Phase::Waiting(since) => now.saturating_duration_since(since) > self.patience,
                Phase::Stalled | Phase::GivenUp => true,
                Phase::Ready | Phase::Refused(_) => false,
            }
    }

    pub fn give_up(&mut self) {
        self.phase = Phase::GivenUp;
    }

    pub fn given_up(&self) -> bool {
        self.phase == Phase::GivenUp
    }

    pub fn wait_again(&mut self, now: Instant) {
        if self.phase == Phase::Stalled {
            self.patience = DEADLINE;
            self.phase = Phase::Waiting(now);
        }
    }
}

pub const HOLD: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Holding {
    #[default]
    Not,
    ForATurn(Instant),
    ForASwitch(Instant),
}

impl Holding {
    pub fn holds_frames(self, turn_due: bool) -> bool {
        match self {
            Holding::Not => false,
            Holding::ForATurn(_) => true,
            Holding::ForASwitch(_) => turn_due,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Turn,
    WakeAt(Instant),
    Free { released: bool },
}

pub fn before_a_turn(
    switch_ends: Option<Instant>,
    due: bool,
    on_their_way: bool,
    holding: Holding,
    now: Instant,
) -> (Holding, Next) {
    if let Some(until) = switch_ends {
        return (Holding::ForASwitch(until), Next::WakeAt(until));
    }
    if !due {
        let released = matches!(holding, Holding::ForASwitch(_));
        return (Holding::Not, Next::Free { released });
    }
    if !on_their_way {
        return (Holding::Not, Next::Turn);
    }
    let start = match holding {
        Holding::ForATurn(start) => start,
        Holding::Not | Holding::ForASwitch(_) => now,
    };
    let until = start + HOLD;
    if now >= until {
        (Holding::Not, Next::Turn)
    } else {
        (Holding::ForATurn(start), Next::WakeAt(until))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dark {
    Now,
    Later,
}

#[derive(Debug, Default)]
pub struct Leaving {
    crtcs: Vec<(u32, Instant)>,
}

impl Leaving {
    pub fn switched_off(&mut self, frames: &mut Frames, crtc: u32, dark: Dark, now: Instant) {
        if dark == Dark::Later {
            frames.submitted(crtc);
            self.crtcs.retain(|(gone, _)| *gone != crtc);
            self.crtcs.push((crtc, now + SWITCHING));
        }
        frames.switched_off(crtc);
    }

    pub fn completed(&mut self, frames: &mut Frames, crtc: u32) -> Completion {
        let completion = frames.completed(crtc);
        if completion != Completion::Frame {
            self.crtcs.retain(|(gone, _)| *gone != crtc);
        }
        completion
    }

    pub fn ends(&self, now: Instant) -> impl Iterator<Item = Instant> + '_ {
        self.crtcs
            .iter()
            .map(|(_, until)| *until)
            .filter(move |until| now <= *until)
    }

    pub fn clear(&mut self) {
        self.crtcs.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.crtcs.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Resetting {
    crtcs: Vec<u32>,
}

impl Resetting {
    pub fn begins(&mut self, frames: &mut Frames, lit: Vec<u32>) -> Result<Dark, String> {
        for crtc in &lit {
            frames.light(*crtc)?;
            frames.submitted(*crtc);
            frames.switched_off(*crtc);
        }
        self.crtcs = lit;
        Ok(if self.crtcs.is_empty() {
            Dark::Now
        } else {
            Dark::Later
        })
    }

    pub fn ends_with(&mut self, crtc: u32) -> bool {
        let before = self.crtcs.len();
        self.crtcs.retain(|other| *other != crtc);
        self.crtcs.is_empty() && before > 0
    }

    pub fn waits_for(&self, crtc: u32) -> bool {
        self.crtcs.contains(&crtc)
    }

    pub fn clear(&mut self) {
        self.crtcs.clear();
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cover {
    pub lock: Option<u64>,
    pub bare: bool,
    pub mark: Mark,
}

impl Cover {
    pub fn of(lock: Option<u64>, pictures: usize, mark: Mark) -> Cover {
        Cover {
            lock,
            bare: lock.is_some() && pictures == 0,
            mark,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sight {
    drawn: Cover,
    sent: Cover,
    seen: Cover,
    bare: Option<Instant>,
}

impl Sight {
    pub fn drawn(&mut self, cover: Cover) {
        self.drawn = cover;
    }

    pub fn submitted(&mut self) {
        self.sent = self.drawn;
    }

    pub fn completed(&mut self, now: Instant) {
        let since = self.bare.filter(|_| self.seen.lock == self.sent.lock);
        self.bare = self.sent.bare.then(|| since.unwrap_or(now));
        self.seen = self.sent;
    }

    pub fn bare_for(&self, lock: u64, now: Instant) -> Option<Duration> {
        self.bare
            .filter(|_| self.seen.lock == Some(lock))
            .map(|since| now.saturating_duration_since(since))
    }

    pub fn drawn_before(&self, lock: Option<u64>) -> bool {
        lock.is_some() && self.drawn.lock != lock
    }

    pub fn mark(&self) -> Mark {
        self.seen.mark
    }
}

pub fn lock_seen(
    lock: u64,
    card: bool,
    sure: bool,
    leaving: &Leaving,
    screens: impl IntoIterator<Item = Sight>,
) -> bool {
    !card
        || (sure
            && leaving.is_empty()
            && screens
                .into_iter()
                .all(|sight| sight.seen.lock == Some(lock)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Frame,
    Stale,
    Unasked,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Crtc {
    screen: Option<u64>,
    owed: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Frames {
    crtcs: BTreeMap<u32, Crtc>,
    lives: u64,
}

impl Frames {
    pub fn light(&mut self, crtc: u32) -> Result<(), String> {
        let entry = self.crtcs.entry(crtc).or_default();
        if entry.owed.is_some() {
            return Err(format!(
                "a frame of an earlier screen on CRTC {crtc} has not said it is done, so CRTC {crtc} stays unused until it does"
            ));
        }
        if entry.screen.is_some() {
            return Err(format!("CRTC {crtc} already has a screen"));
        }
        self.lives = self.lives.wrapping_add(1);
        entry.screen = Some(self.lives);
        Ok(())
    }

    pub fn submitted(&mut self, crtc: u32) {
        if let Some(entry) = self.crtcs.get_mut(&crtc) {
            entry.owed = entry.screen;
        }
    }

    pub fn completed(&mut self, crtc: u32) -> Completion {
        let Some(entry) = self.crtcs.get_mut(&crtc) else {
            return Completion::Unasked;
        };
        let answer = match entry.owed.take() {
            Some(owner) if entry.screen == Some(owner) => Completion::Frame,
            Some(_) => Completion::Stale,
            None => Completion::Unasked,
        };
        self.forget(crtc);
        answer
    }

    pub fn switched_off(&mut self, crtc: u32) {
        if let Some(entry) = self.crtcs.get_mut(&crtc) {
            entry.screen = None;
        }
        self.forget(crtc);
    }

    pub fn all_switched_off(&mut self) {
        for entry in self.crtcs.values_mut() {
            entry.screen = None;
        }
        self.crtcs.retain(|_, entry| *entry != Crtc::default());
    }

    pub fn blocked(&self) -> Vec<u32> {
        self.crtcs
            .iter()
            .filter(|(_, entry)| entry.owed.is_some() && entry.owed != entry.screen)
            .map(|(crtc, _)| *crtc)
            .collect()
    }

    fn forget(&mut self, crtc: u32) {
        if self.crtcs.get(&crtc) == Some(&Crtc::default()) {
            self.crtcs.remove(&crtc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overdue(start: Instant) -> Instant {
        start + DEADLINE + Duration::from_millis(1)
    }

    #[test]
    fn a_reset_ends_when_all_that_was_lit_has_said_that_it_is_dark() {
        let (mut resetting, mut frames) = (Resetting::default(), Frames::default());
        assert_eq!(resetting.begins(&mut frames, vec![]), Ok(Dark::Now));
        assert!(!resetting.ends_with(41));
        let lit = vec![41, 42];
        assert_eq!(resetting.begins(&mut frames, lit), Ok(Dark::Later));
        assert!(frames.light(41).is_err() && resetting.waits_for(41));
        assert_eq!(frames.completed(41), Completion::Stale);
        assert!(!resetting.ends_with(41) && !resetting.ends_with(41));
        assert_eq!(frames.light(41), Ok(()));
        assert_eq!(frames.completed(42), Completion::Stale);
        assert!(resetting.ends_with(42) && !resetting.ends_with(42));
    }

    #[test]
    fn a_picture_that_fails_while_another_is_under_way_leaves_the_wait_for_that_one() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.sent(start);
        assert!(!pacer.refused(start));
        assert!(pacer.was_refused());
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
        assert!(pacer.completed());
        assert!(!pacer.was_refused() && pacer.can_draw());
    }

    #[test]
    fn the_first_completion_after_a_mode_set_is_accepted() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert_eq!(pacer.tick(true, start), Tick::Draw);
        pacer.submitted(start);
        assert!(!pacer.can_draw());
        assert!(pacer.completed());
        assert!(pacer.can_draw());
    }

    #[test]
    fn a_frame_that_is_only_sent_clears_no_refusal_before_it_is_shown() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        for refusal in 1..=REFUSALS_IN_A_ROW {
            pacer.sent(start);
            pacer.not_taken();
            assert_eq!(pacer.refused(start), refusal == REFUSALS_IN_A_ROW);
        }
        assert_eq!(pacer.busy(start, false), Busy::Began);
        pacer.sent(start);
        pacer.not_taken();
        let late = start + SWITCHING + Duration::from_millis(1);
        assert_eq!(pacer.busy(late, false), Busy::TooLong);
        pacer.sent(late);
        assert!(pacer.completed());
        assert!(!pacer.refused(late));
        assert_eq!(pacer.busy(late, false), Busy::Began);
    }

    #[test]
    fn a_completion_with_nothing_outstanding_is_ignored() {
        let mut pacer = Pacer::default();
        assert!(!pacer.completed());
        pacer.submitted(Instant::now());
        assert!(pacer.completed());
        assert!(!pacer.completed());
    }

    #[test]
    fn a_stalled_frame_keeps_its_completion_owed() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
        assert!(pacer.stalled());
        assert!(!pacer.can_draw());
        assert!(pacer.completed());
        assert!(pacer.can_draw());
    }

    #[test]
    fn a_screen_given_up_draws_nothing_even_when_its_late_completion_comes() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
        pacer.give_up();
        assert!(pacer.completed());
        assert!(!pacer.can_draw());
        assert!(pacer.given_up());
        assert!(pacer.stalled());
        assert_eq!(pacer.tick(true, overdue(overdue(start))), Tick::Wait);
        assert!(!pacer.completed());
    }

    #[test]
    fn a_screen_that_is_lost_is_called_stalled_a_deadline_later_whatever_completes() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        let lost = start + Duration::from_millis(5);
        pacer.lose(lost);
        assert!(pacer.lost());
        assert!(pacer.completed());
        assert!(!pacer.can_draw());
        assert_eq!(pacer.tick(true, lost + DEADLINE), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(lost)), Tick::Stall);
        assert!(pacer.stalled());
        let again = overdue(lost);
        pacer.wait_again(again);
        assert!(!pacer.can_draw());
        assert_eq!(pacer.tick(true, overdue(again)), Tick::Stall);
        pacer.give_up();
        assert!(pacer.given_up());
        assert_eq!(pacer.tick(true, overdue(overdue(again))), Tick::Wait);
    }

    #[test]
    fn a_frame_is_overdue_once_its_deadline_has_passed_even_before_the_next_tick() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(!pacer.overdue(overdue(start)));
        pacer.submitted(start);
        assert!(!pacer.overdue(start + DEADLINE));
        assert!(pacer.overdue(overdue(start)));
        assert!(!pacer.stalled());
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
        assert!(pacer.overdue(start));
        pacer.give_up();
        assert!(pacer.overdue(start));
    }

    #[test]
    fn a_late_frame_stays_overdue_while_bach_waits_for_it_again_until_it_completes() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        let noticed = overdue(start);
        assert_eq!(pacer.tick(true, noticed), Tick::Stall);
        pacer.wait_again(noticed);
        assert!(!pacer.stalled());
        let soon = noticed + Duration::from_millis(50);
        assert_eq!(pacer.tick(true, soon), Tick::Wait);
        assert!(pacer.overdue(soon));
        assert!(pacer.completed());
        assert!(!pacer.overdue(soon));
        assert!(pacer.can_draw());
        pacer.submitted(soon);
        assert!(!pacer.overdue(soon + DEADLINE));
    }

    #[test]
    fn a_frame_shown_after_a_late_one_is_not_overdue() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
        pacer.wait_again(overdue(start));
        pacer.submitted(overdue(start));
        assert!(!pacer.overdue(overdue(start)));
    }

    #[test]
    fn a_frame_that_was_refused_or_that_completed_is_not_overdue() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        assert!(pacer.completed());
        assert!(!pacer.overdue(overdue(start)));
        pacer.refused(start);
        assert!(!pacer.overdue(overdue(start)));
    }

    #[test]
    fn a_screen_that_is_lost_with_nothing_on_its_way_draws_nothing_either() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.lose(start);
        assert!(!pacer.can_draw());
        assert_eq!(pacer.tick(true, start), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
    }

    #[test]
    fn a_stall_nobody_took_is_called_again_a_deadline_later() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        let first = overdue(start);
        assert_eq!(pacer.tick(true, first), Tick::Stall);
        pacer.wait_again(first);
        assert!(!pacer.stalled());
        assert_eq!(pacer.tick(true, first + DEADLINE), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(first)), Tick::Stall);
        assert!(pacer.completed());
        assert!(pacer.can_draw());
    }

    #[test]
    fn nothing_is_drawn_or_called_stalled_while_the_display_is_away() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        assert_eq!(pacer.tick(false, start + DEADLINE * 5), Tick::Wait);
        assert!(!pacer.stalled());
        assert_eq!(Pacer::default().tick(false, start), Tick::Wait);
    }

    #[test]
    fn the_model_turns_at_once_when_no_frame_is_on_its_way() {
        let now = Instant::now();
        assert_eq!(
            before_a_turn(None, true, false, Holding::Not, now),
            (Holding::Not, Next::Turn)
        );
        assert_eq!(
            before_a_turn(None, true, false, Holding::ForATurn(now), now),
            (Holding::Not, Next::Turn)
        );
    }

    #[test]
    fn a_turn_waits_for_the_frames_on_their_way_but_never_longer_than_the_hold() {
        let start = Instant::now();
        assert_eq!(
            before_a_turn(None, true, true, Holding::Not, start),
            (Holding::ForATurn(start), Next::WakeAt(start + HOLD))
        );
        let later = start + Duration::from_millis(20);
        assert_eq!(
            before_a_turn(None, true, true, Holding::ForATurn(start), later),
            (Holding::ForATurn(start), Next::WakeAt(start + HOLD))
        );
        assert_eq!(
            before_a_turn(None, true, true, Holding::ForATurn(start), start + HOLD),
            (Holding::Not, Next::Turn)
        );
    }

    #[test]
    fn while_a_monitor_switches_the_card_holds_every_other_request_until_the_switch_ends() {
        let start = Instant::now();
        let ends = start + SWITCHING;
        for (due, on_their_way) in [(true, true), (true, false), (false, false)] {
            for holding in [
                Holding::Not,
                Holding::ForATurn(start),
                Holding::ForASwitch(ends),
            ] {
                assert_eq!(
                    before_a_turn(Some(ends), due, on_their_way, holding, start),
                    (Holding::ForASwitch(ends), Next::WakeAt(ends))
                );
            }
        }
    }

    #[test]
    fn after_a_switch_a_turn_drains_the_frames_on_their_way_with_a_hold_of_its_own() {
        let start = Instant::now();
        let ends = start + SWITCHING;
        let switched = start + Duration::from_secs(1);
        assert_eq!(
            before_a_turn(None, true, true, Holding::ForASwitch(ends), switched),
            (Holding::ForATurn(switched), Next::WakeAt(switched + HOLD))
        );
        assert_eq!(
            before_a_turn(None, true, false, Holding::ForASwitch(ends), switched),
            (Holding::Not, Next::Turn)
        );
    }

    #[test]
    fn the_end_of_a_switch_with_no_turn_due_lets_go_and_says_so_once() {
        let start = Instant::now();
        assert_eq!(
            before_a_turn(None, false, false, Holding::ForASwitch(start), start),
            (Holding::Not, Next::Free { released: true })
        );
        assert_eq!(
            before_a_turn(None, false, true, Holding::ForATurn(start), start),
            (Holding::Not, Next::Free { released: false })
        );
        assert_eq!(
            before_a_turn(None, false, false, Holding::Not, start),
            (Holding::Not, Next::Free { released: false })
        );
    }

    #[test]
    fn a_frame_the_busy_card_refuses_is_tried_again_at_once_and_counted_only_after_a_switch_time() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert_eq!(pacer.busy(start, false), Busy::Began);
        assert!(pacer.can_draw());
        assert_eq!(
            pacer.tick(true, start + Duration::from_millis(16)),
            Tick::Draw
        );
        assert_eq!(
            pacer.busy(start + Duration::from_millis(16), false),
            Busy::Goes
        );
        assert_eq!(pacer.busy(start + SWITCHING, false), Busy::Goes);
        let over = start + SWITCHING + Duration::from_millis(1);
        assert_eq!(pacer.busy(over, false), Busy::TooLong);
        assert!(!pacer.refused(over));
        let mut later = over;
        for counted in [false, true] {
            later += DEADLINE + Duration::from_millis(1);
            assert_eq!(pacer.tick(true, later), Tick::Draw);
            assert_eq!(pacer.busy(later, false), Busy::TooLong);
            assert_eq!(pacer.refused(later), counted);
        }
    }

    #[test]
    fn a_first_frame_the_busy_card_refuses_fails_at_once() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert_eq!(pacer.busy(start, true), Busy::TooLong);
        assert_eq!(pacer.busy(start, false), Busy::Began);
        assert_eq!(pacer.busy(start, true), Busy::TooLong);
    }

    #[test]
    fn a_shown_frame_ends_the_card_being_busy() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert_eq!(pacer.busy(start, false), Busy::Began);
        pacer.submitted(start + Duration::from_millis(16));
        assert!(pacer.completed());
        assert_eq!(pacer.busy(start + SWITCHING * 2, false), Busy::Began);
    }

    #[test]
    fn busy_refusals_never_count_toward_three_in_a_row() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(!pacer.refused(start));
        for step in 0..50 {
            pacer.busy(start + Duration::from_millis(step * 16), false);
        }
        assert!(!pacer.refused(start + DEADLINE * 2));
        assert!(pacer.refused(start + DEADLINE * 4));
    }

    #[test]
    fn a_screen_going_dark_holds_the_card_and_its_crtc_until_the_kernel_says_it_is_off() {
        let start = Instant::now();
        let mut frames = Frames::default();
        let mut leaving = Leaving::default();
        frames.light(7).unwrap();
        leaving.switched_off(&mut frames, 7, Dark::Later, start);
        let ends = leaving.ends(start).max();
        assert_eq!(ends, Some(start + SWITCHING));
        assert_eq!(
            before_a_turn(ends, true, false, Holding::Not, start),
            (
                Holding::ForASwitch(start + SWITCHING),
                Next::WakeAt(start + SWITCHING)
            )
        );
        assert!(Holding::ForASwitch(start + SWITCHING).holds_frames(true));
        assert_eq!(frames.blocked(), vec![7]);
        assert!(frames.light(7).is_err());

        let over = start + SWITCHING + Duration::from_millis(1);
        assert_eq!(leaving.ends(over).next(), None);
        assert_eq!(
            before_a_turn(
                None,
                true,
                false,
                Holding::ForASwitch(start + SWITCHING),
                over
            ),
            (Holding::Not, Next::Turn)
        );
        assert!(frames.light(7).is_err());

        assert_eq!(leaving.completed(&mut frames, 7), Completion::Stale);
        assert!(frames.blocked().is_empty());
        frames.light(7).unwrap();
        frames.submitted(7);
        assert_eq!(leaving.completed(&mut frames, 7), Completion::Frame);
    }

    #[test]
    fn the_completion_of_a_switch_off_frees_the_card_before_its_time_is_over() {
        let start = Instant::now();
        let mut frames = Frames::default();
        let mut leaving = Leaving::default();
        frames.light(3).unwrap();
        frames.light(4).unwrap();
        leaving.switched_off(&mut frames, 3, Dark::Later, start);
        leaving.switched_off(&mut frames, 4, Dark::Later, start + Duration::from_secs(1));
        assert_eq!(leaving.completed(&mut frames, 3), Completion::Stale);
        assert_eq!(
            leaving.ends(start).collect::<Vec<_>>(),
            vec![start + Duration::from_secs(1) + SWITCHING]
        );
        assert_eq!(leaving.completed(&mut frames, 4), Completion::Stale);
        assert_eq!(leaving.ends(start).next(), None);
    }

    #[test]
    fn a_screen_switched_off_at_once_holds_nothing_and_owes_nothing() {
        let start = Instant::now();
        let mut frames = Frames::default();
        let mut leaving = Leaving::default();
        frames.light(5).unwrap();
        leaving.switched_off(&mut frames, 5, Dark::Now, start);
        assert_eq!(leaving.ends(start).next(), None);
        assert!(frames.blocked().is_empty());
        frames.light(5).unwrap();
    }

    #[test]
    fn a_turn_due_when_a_switch_ends_holds_new_frames_until_it_is_looked_at() {
        let now = Instant::now();
        assert!(!Holding::Not.holds_frames(true));
        assert!(Holding::ForATurn(now).holds_frames(false));
        assert!(Holding::ForATurn(now).holds_frames(true));
        assert!(Holding::ForASwitch(now).holds_frames(true));
        assert!(!Holding::ForASwitch(now).holds_frames(false));
    }

    #[test]
    fn only_a_switch_on_its_way_and_within_its_time_holds_the_card() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert_eq!(pacer.switch_ends(start), None);
        pacer.submitted(start);
        assert_eq!(pacer.switch_ends(start), None);
        assert!(pacer.completed());
        pacer.switched(start);
        assert_eq!(pacer.switch_ends(start), Some(start + SWITCHING));
        assert_eq!(
            pacer.switch_ends(start + SWITCHING),
            Some(start + SWITCHING)
        );
        assert_eq!(
            pacer.switch_ends(start + SWITCHING + Duration::from_millis(1)),
            None
        );
        assert!(pacer.completed());
        assert_eq!(pacer.switch_ends(start), None);
        pacer.switched(start);
        pacer.lose(start);
        assert_eq!(pacer.switch_ends(start), None);
        let mut stalled = Pacer::default();
        stalled.switched(start);
        let late = start + SWITCHING + Duration::from_millis(1);
        assert_eq!(stalled.tick(true, late), Tick::Stall);
        stalled.wait_again(late);
        assert_eq!(stalled.switch_ends(late), None);
    }

    #[test]
    fn a_monitor_switching_to_its_mode_is_given_longer_than_a_frame_and_completes() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.switched(start);
        let slow = start + Duration::from_millis(1300);
        assert!(!pacer.overdue(slow));
        assert_eq!(pacer.tick(true, slow), Tick::Wait);
        assert!(pacer.completed());
        assert_eq!(pacer.tick(true, slow), Tick::Draw);
    }

    #[test]
    fn a_switch_whose_completion_never_comes_stalls_after_the_longer_deadline() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.switched(start);
        assert_eq!(pacer.tick(true, start + SWITCHING), Tick::Wait);
        assert!(pacer.overdue(start + SWITCHING + Duration::from_millis(1)));
        assert_eq!(
            pacer.tick(true, start + SWITCHING + Duration::from_millis(1)),
            Tick::Stall
        );
        assert!(pacer.switching());
    }

    #[test]
    fn a_switch_that_stalled_and_is_waited_for_again_gets_one_more_second() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.switched(start);
        let stalled = start + SWITCHING + Duration::from_millis(1);
        assert_eq!(pacer.tick(true, stalled), Tick::Stall);
        pacer.wait_again(stalled);
        assert_eq!(pacer.tick(true, overdue(stalled)), Tick::Stall);
    }

    #[test]
    fn a_screen_lost_while_its_monitor_switched_is_called_stalled_a_second_later() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.switched(start);
        pacer.lose(start);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
    }

    #[test]
    fn a_frame_after_a_switch_has_the_frame_deadline_again() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.switched(start);
        assert!(pacer.completed());
        pacer.submitted(start);
        assert!(!pacer.switching());
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
    }

    #[test]
    fn a_missing_completion_counts_as_stalled_only_after_the_deadline() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        assert_eq!(pacer.tick(true, start + DEADLINE), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Stall);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Wait);
    }

    #[test]
    fn a_frame_that_is_put_off_is_stalled_a_deadline_after_the_last_time() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.submitted(start);
        for second in 1..=8 {
            let now = start + DEADLINE * second;
            pacer.put_off(now);
            assert_eq!(pacer.tick(true, now), Tick::Wait);
        }
        let last = start + DEADLINE * 8;
        assert_eq!(pacer.tick(true, last + DEADLINE), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(last)), Tick::Stall);
        pacer.put_off(overdue(last));
        assert!(pacer.stalled());
    }

    #[test]
    fn only_a_frame_on_its_way_is_put_off() {
        let start = Instant::now();
        let mut done = Pacer::default();
        done.submitted(start);
        done.completed();
        done.put_off(overdue(start));
        assert_eq!(done.tick(true, overdue(start)), Tick::Draw);
        let mut lost = Pacer::default();
        lost.submitted(start);
        lost.lose(start);
        lost.put_off(overdue(start));
        assert_eq!(lost.tick(true, overdue(start)), Tick::Stall);
    }

    #[test]
    fn a_refused_frame_is_tried_again_only_after_the_deadline() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert_eq!(pacer.tick(true, start), Tick::Draw);
        pacer.refused(start);
        assert!(!pacer.can_draw());
        assert!(!pacer.stalled());
        assert_eq!(pacer.tick(true, start + DEADLINE), Tick::Wait);
        assert_eq!(pacer.tick(false, overdue(start)), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Draw);
        assert!(pacer.can_draw());
    }

    #[test]
    fn the_third_refused_frame_in_a_row_says_that_the_screen_keeps_failing() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(!pacer.refused(start));
        assert!(!pacer.refused(overdue(start)));
        assert!(pacer.refused(overdue(overdue(start))));
        assert!(pacer.refused(start + DEADLINE * 10));
        assert_eq!(pacer.tick(true, start + DEADLINE * 12), Tick::Draw);
    }

    #[test]
    fn a_frame_the_seat_refused_waits_like_any_refusal_but_is_not_counted() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(!pacer.refused(start));
        assert!(!pacer.refused(start));
        pacer.refused_by_the_seat(start);
        assert!(!pacer.can_draw());
        assert_eq!(pacer.tick(true, start + DEADLINE), Tick::Wait);
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Draw);
        pacer.refused_by_the_seat(overdue(start));
        assert!(pacer.refused(overdue(start)));
    }

    #[test]
    fn two_refusals_and_one_by_the_seat_are_not_three_in_a_row() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(!pacer.refused(start));
        pacer.refused_by_the_seat(start);
        assert!(!pacer.refused(start));
        assert!(pacer.refused(start));
    }

    #[test]
    fn a_frame_that_is_shown_starts_the_count_of_refused_frames_again() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(!pacer.refused(start));
        assert!(!pacer.refused(start));
        assert_eq!(pacer.tick(true, overdue(start)), Tick::Draw);
        pacer.submitted(overdue(start));
        assert!(pacer.completed());
        assert!(!pacer.refused(start));
        assert!(!pacer.refused(start));
        assert!(pacer.refused(start));
    }

    #[test]
    fn a_screen_given_up_after_refused_frames_draws_nothing_more() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        for _ in 0..REFUSALS_IN_A_ROW {
            pacer.refused(start);
        }
        pacer.give_up();
        assert_eq!(pacer.tick(true, start + DEADLINE * 5), Tick::Wait);
        assert!(!pacer.can_draw());
        assert!(!pacer.completed());
    }

    fn owed(frames: &Frames, crtc: u32) -> bool {
        frames
            .crtcs
            .get(&crtc)
            .is_some_and(|entry| entry.owed.is_some())
    }

    #[test]
    fn a_completion_counts_for_the_screen_that_showed_the_frame() {
        let mut frames = Frames::default();
        frames.light(40).unwrap();
        frames.submitted(40);
        assert_eq!(frames.completed(40), Completion::Frame);
        assert_eq!(frames.completed(40), Completion::Unasked);
    }

    #[test]
    fn a_monitor_replaced_while_its_frame_is_on_the_way_does_not_hand_the_completion_on() {
        let mut frames = Frames::default();
        frames.light(40).unwrap();
        frames.submitted(40);
        frames.switched_off(40);
        assert!(frames.light(40).is_err());
        assert_eq!(frames.completed(40), Completion::Stale);
        frames.light(40).unwrap();
        assert_eq!(frames.completed(40), Completion::Unasked);
        frames.submitted(40);
        assert_eq!(frames.completed(40), Completion::Frame);
    }

    #[test]
    fn a_crtc_whose_old_frame_is_not_done_is_blocked_and_the_others_are_not() {
        let mut frames = Frames::default();
        frames.light(40).unwrap();
        frames.light(41).unwrap();
        frames.submitted(40);
        frames.submitted(41);
        assert!(frames.blocked().is_empty());
        frames.switched_off(40);
        frames.switched_off(41);
        assert_eq!(frames.completed(41), Completion::Stale);
        assert_eq!(frames.blocked(), vec![40]);
        assert!(frames.light(40).is_err());
        assert!(frames.light(41).is_ok());
    }

    #[test]
    fn a_reset_does_not_pay_for_a_frame_that_is_not_done() {
        let mut frames = Frames::default();
        frames.light(40).unwrap();
        frames.submitted(40);
        frames.all_switched_off();
        assert_eq!(frames.blocked(), vec![40]);
        assert!(frames.light(40).is_err());
        assert_eq!(frames.completed(40), Completion::Stale);
        assert!(frames.blocked().is_empty());
        frames.light(40).unwrap();
        frames.submitted(40);
        assert_eq!(frames.completed(40), Completion::Frame);
    }

    #[test]
    fn a_pause_keeps_what_is_owed() {
        let mut frames = Frames::default();
        frames.light(40).unwrap();
        frames.light(41).unwrap();
        frames.submitted(40);
        frames.all_switched_off();
        assert!(owed(&frames, 40));
        assert!(!owed(&frames, 41));
        assert_eq!(frames.completed(40), Completion::Stale);
        assert_eq!(frames.crtcs.len(), 0);
    }

    #[test]
    fn a_crtc_in_use_is_not_lit_twice() {
        let mut frames = Frames::default();
        frames.light(40).unwrap();
        assert!(frames.light(40).is_err());
    }

    fn seen(sight: Sight) -> bool {
        lock_seen(1, true, true, &Leaving::default(), [sight])
    }

    #[test]
    fn a_locked_frame_counts_only_once_its_completion_says_it_is_shown() {
        let mut sight = Sight::default();
        sight.drawn(Cover::of(Some(1), 1, Mark::None));
        assert!(!seen(sight));
        sight.submitted();
        assert!(!seen(sight));
        sight.completed(Instant::now());
        assert!(seen(sight));
        sight.drawn(Cover::of(None, 1, Mark::None));
        sight.submitted();
        sight.completed(Instant::now());
        assert!(!seen(sight));
    }

    #[test]
    fn a_padlock_counts_as_shown_from_the_completion_of_its_frame_to_that_of_the_next() {
        let mut sight = Sight::default();
        sight.drawn(Cover::of(Some(1), 0, Mark::Padlock));
        sight.completed(Instant::now());
        assert!(sight.mark() == Mark::None);
        sight.submitted();
        assert!(sight.mark() == Mark::None);
        sight.completed(Instant::now());
        assert!(sight.mark() == Mark::Padlock && seen(sight));
        sight.drawn(Cover::of(Some(1), 1, Mark::None));
        assert!(sight.mark() == Mark::Padlock);
        sight.submitted();
        assert!(sight.mark() == Mark::Padlock);
        sight.completed(Instant::now());
        assert!(sight.mark() == Mark::None && seen(sight));
    }

    fn shown_at(sight: &mut Sight, cover: Cover, now: Instant) {
        sight.drawn(cover);
        sight.submitted();
        sight.completed(now);
    }

    #[test]
    fn a_screen_is_bare_since_the_display_showed_its_first_bare_frame() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let bare = Cover::of(Some(1), 0, Mark::None);
        let mut sight = Sight::default();
        sight.drawn(bare);
        assert_eq!(sight.bare_for(1, at(900)), None);
        sight.submitted();
        assert_eq!(sight.bare_for(1, at(900)), None);
        sight.completed(at(1_000));
        assert_eq!(
            sight.bare_for(1, at(1_300)),
            Some(Duration::from_millis(300))
        );
        shown_at(&mut sight, bare, at(1_400));
        shown_at(&mut sight, Cover::of(Some(1), 0, Mark::Padlock), at(1_500));
        assert_eq!(
            sight.bare_for(1, at(1_600)),
            Some(Duration::from_millis(600))
        );
        shown_at(&mut sight, Cover::of(Some(1), 1, Mark::None), at(1_700));
        assert_eq!(sight.bare_for(1, at(1_800)), None);
        shown_at(&mut sight, bare, at(1_900));
        assert_eq!(
            sight.bare_for(1, at(2_000)),
            Some(Duration::from_millis(100))
        );
    }

    #[test]
    fn a_picture_that_never_came_onto_the_screen_leaves_the_screen_as_long_bare_as_it_was() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let bare = Cover::of(Some(1), 0, Mark::None);
        let mut sight = Sight::default();
        shown_at(&mut sight, bare, at(0));
        sight.drawn(Cover::of(Some(1), 1, Mark::None));
        assert_eq!(sight.bare_for(1, at(300)), Some(Duration::from_millis(300)));
        shown_at(&mut sight, bare, at(400));
        assert_eq!(sight.bare_for(1, at(500)), Some(Duration::from_millis(500)));
        shown_at(&mut sight, Cover::of(Some(1), 1, Mark::None), at(600));
        sight.drawn(bare);
        assert_eq!(sight.bare_for(1, at(700)), None);
        shown_at(&mut sight, bare, at(800));
        assert_eq!(sight.bare_for(1, at(900)), Some(Duration::from_millis(100)));
    }

    #[test]
    fn each_lock_counts_its_own_bare_time_and_an_unlocked_screen_has_none() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut sight = Sight::default();
        shown_at(&mut sight, Cover::of(None, 0, Mark::None), at(0));
        assert_eq!(sight.bare_for(1, at(500)), None);
        shown_at(&mut sight, Cover::of(Some(1), 0, Mark::None), at(500));
        assert_eq!(sight.bare_for(2, at(900)), None);
        shown_at(&mut sight, Cover::of(Some(2), 0, Mark::None), at(900));
        assert_eq!(sight.bare_for(1, at(950)), None);
        assert_eq!(sight.bare_for(2, at(950)), Some(Duration::from_millis(50)));
    }

    #[test]
    fn the_black_frame_of_a_mode_change_counts_as_locked_by_its_own_completion() {
        let start = Instant::now();
        let mut sight = Sight::default();
        shown_at(&mut sight, Cover::of(None, 3, Mark::None), start);
        assert!(!seen(sight));
        sight.drawn(Cover::of(Some(1), 0, Mark::None));
        sight.submitted();
        assert!(!seen(sight));
        sight.completed(start);
        assert!(seen(sight) && sight.mark() == Mark::None);
    }

    #[test]
    fn a_frame_drawn_before_the_lock_is_told_apart_from_one_drawn_under_it() {
        let mut sight = Sight::default();
        assert!(!sight.drawn_before(None));
        assert!(sight.drawn_before(Some(1)));
        sight.drawn(Cover::of(Some(1), 1, Mark::None));
        assert!(!sight.drawn_before(Some(1)));
        assert!(sight.drawn_before(Some(2)));
        assert!(!sight.drawn_before(None));
    }

    #[test]
    fn a_locked_frame_whose_handover_failed_is_not_seen_by_an_earlier_completion() {
        let mut sight = Sight::default();
        sight.submitted();
        sight.drawn(Cover::of(Some(1), 1, Mark::None));
        sight.completed(Instant::now());
        assert!(!seen(sight));
    }

    #[test]
    fn a_desktop_frame_still_on_its_way_when_the_session_is_locked_again_is_not_the_new_lock() {
        let mut sight = Sight::default();
        sight.drawn(Cover::of(Some(1), 1, Mark::None));
        sight.submitted();
        sight.completed(Instant::now());
        assert!(seen(sight));
        sight.drawn(Cover::of(None, 1, Mark::None));
        sight.submitted();
        assert!(!lock_seen(2, true, true, &Leaving::default(), [sight]));
        sight.completed(Instant::now());
        assert!(!lock_seen(2, true, true, &Leaving::default(), [sight]));
        sight.drawn(Cover::of(Some(2), 1, Mark::None));
        assert!(!lock_seen(2, true, true, &Leaving::default(), [sight]));
        sight.submitted();
        sight.completed(Instant::now());
        assert!(lock_seen(2, true, true, &Leaving::default(), [sight]));
        assert!(!lock_seen(3, true, true, &Leaving::default(), [sight]));
    }

    #[test]
    fn the_lock_is_seen_only_when_every_screen_shows_it_and_nothing_is_uncertain() {
        let start = Instant::now();
        let mut seen = Sight::default();
        seen.drawn(Cover::of(Some(1), 1, Mark::None));
        seen.submitted();
        seen.completed(Instant::now());
        let unseen = Sight::default();
        let empty = Leaving::default();
        assert!(lock_seen(1, true, true, &empty, [seen, seen]));
        assert!(!lock_seen(1, true, true, &empty, [seen, unseen]));
        assert!(lock_seen(1, true, true, &empty, []));
        assert!(!lock_seen(1, true, false, &empty, []));
        assert!(!lock_seen(1, true, false, &empty, [seen]));
        assert!(lock_seen(1, false, false, &empty, [unseen]));
        let mut frames = Frames::default();
        assert!(frames.light(4).is_ok());
        let mut leaving = Leaving::default();
        leaving.switched_off(&mut frames, 4, Dark::Later, start);
        assert!(!lock_seen(1, true, true, &leaving, [seen]));
        assert!(!lock_seen(1, true, true, &leaving, []));
        assert_eq!(leaving.completed(&mut frames, 4), Completion::Stale);
        assert!(lock_seen(1, true, true, &leaving, []));
        leaving.switched_off(&mut frames, 4, Dark::Now, start);
        assert!(leaving.is_empty());
    }

    #[test]
    fn the_note_about_a_screen_that_keeps_failing_names_it_and_its_last_failure() {
        assert_eq!(
            kept_failing(2, 41, "cannot get a buffer: out of memory"),
            "screen 2 (connector 41) could not show 3 frames in a row; it is switched off and set up again; last: cannot get a buffer: out of memory"
        );
        let long = kept_failing(1, 7, &"x".repeat(FAILURE_TOLD + 1));
        assert!(long.ends_with(&format!("last: {} [cut]", "x".repeat(FAILURE_TOLD))));
    }
}
