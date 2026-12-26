use std::collections::VecDeque;

pub const QUEUED: usize = 256;

pub trait Merge {
    fn merge(&mut self, next: &Self) -> bool;

    fn lets_by(&self, _next: &Self) -> bool {
        false
    }

    fn stands_last(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Free,
    ForRound,
    OnRound(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry<E> {
    Now(E),
    Queued,
    Over(E),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting<E> {
    wait: Wait,
    queue: VecDeque<E>,
}

impl<E> Default for Waiting<E> {
    fn default() -> Waiting<E> {
        Waiting {
            wait: Wait::Free,
            queue: VecDeque::new(),
        }
    }
}

impl<E: Merge> Waiting<E> {
    pub fn new() -> Waiting<E> {
        Waiting::default()
    }

    pub fn wait(&self) -> Wait {
        self.wait
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn last(&self, wanted: impl Fn(&E) -> bool) -> Option<&E> {
        self.queue.iter().rev().find(|event| wanted(event))
    }

    pub fn told(&mut self) {
        self.wait = Wait::ForRound;
    }

    pub fn began(&mut self, number: u64) {
        if self.wait == Wait::ForRound {
            self.wait = Wait::OnRound(number);
        }
    }

    pub fn landed(&mut self, number: u64) {
        if self.wait == Wait::OnRound(number) {
            self.wait = Wait::Free;
        }
    }

    pub fn ended(&mut self) {
        self.wait = Wait::Free;
    }

    pub fn hold(&mut self, event: E) -> Entry<E> {
        if self.wait == Wait::Free && self.queue.is_empty() {
            return Entry::Now(event);
        }
        for (at, earlier) in self.queue.iter_mut().enumerate().rev() {
            if earlier.merge(&event) {
                if earlier.stands_last()
                    && let Some(joined) = self.queue.remove(at)
                {
                    self.queue.push_back(joined);
                }
                return Entry::Queued;
            }
            if !earlier.lets_by(&event) {
                break;
            }
        }
        if self.queue.len() >= QUEUED {
            return Entry::Over(event);
        }
        self.queue.push_back(event);
        Entry::Queued
    }

    pub fn freed(&mut self) -> Option<E> {
        if self.wait != Wait::Free {
            return None;
        }
        self.queue.pop_front()
    }

    pub fn take(&mut self) -> Vec<E> {
        self.queue.drain(..).collect()
    }

    pub fn forget(&mut self, gone: impl Fn(&E) -> bool) {
        self.queue.retain(|event| !gone(event));
    }

    pub fn broken(&self) -> bool {
        self.queue.len() > QUEUED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Ev {
        Key(u32),
        Motion(i32),
        Swipe(i32),
        Pinch(i32),
    }

    impl Merge for Ev {
        fn merge(&mut self, next: &Ev) -> bool {
            match (self, next) {
                (Ev::Motion(total), Ev::Motion(more)) => {
                    *total = total.saturating_add(*more);
                    true
                }
                (Ev::Swipe(total), Ev::Swipe(more)) => {
                    *total = total.saturating_add(*more);
                    true
                }
                (Ev::Pinch(scale), Ev::Pinch(next)) => {
                    *scale = *next;
                    true
                }
                _ => false,
            }
        }

        fn stands_last(&self) -> bool {
            matches!(self, Ev::Pinch(_))
        }

        fn lets_by(&self, next: &Ev) -> bool {
            !matches!(self, Ev::Key(_)) && !matches!(next, Ev::Key(_))
        }
    }

    fn drained(waiting: &mut Waiting<Ev>) -> Vec<Ev> {
        std::iter::from_fn(|| waiting.freed()).collect()
    }

    #[test]
    fn taking_the_queue_empties_it_in_order_whatever_the_wait() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.hold(Ev::Key(1));
        waiting.hold(Ev::Key(2));
        assert_eq!(waiting.take(), vec![Ev::Key(1), Ev::Key(2)]);
        assert!(waiting.is_empty());
        assert_eq!(waiting.wait(), Wait::ForRound);
    }

    #[test]
    fn what_alternates_is_joined_past_each_other_but_never_past_a_key() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        for _ in 0..QUEUED {
            assert_eq!(waiting.hold(Ev::Motion(1)), Entry::Queued);
            assert_eq!(waiting.hold(Ev::Swipe(2)), Entry::Queued);
        }
        waiting.hold(Ev::Key(1));
        waiting.hold(Ev::Swipe(3));
        waiting.hold(Ev::Motion(4));
        assert_eq!(
            waiting.last(|event| matches!(event, Ev::Swipe(_))),
            Some(&Ev::Swipe(3))
        );
        waiting.ended();
        let all = [
            Ev::Motion(256),
            Ev::Swipe(512),
            Ev::Key(1),
            Ev::Swipe(3),
            Ev::Motion(4),
        ];
        assert_eq!(drained(&mut waiting), all);
    }

    #[test]
    fn what_stands_last_moves_behind_what_it_is_joined_past_and_never_past_a_key() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.hold(Ev::Pinch(1));
        waiting.hold(Ev::Key(1));
        for scale in 0..=512 {
            waiting.hold(Ev::Pinch(scale));
            waiting.hold(Ev::Motion(1));
        }
        waiting.hold(Ev::Pinch(600));
        assert_eq!(waiting.len(), 4);
        waiting.ended();
        let all = [Ev::Pinch(1), Ev::Key(1), Ev::Motion(513), Ev::Pinch(600)];
        assert_eq!(drained(&mut waiting), all);
    }

    #[test]
    fn free_input_is_handled_at_once() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        assert_eq!(waiting.hold(Ev::Key(1)), Entry::Now(Ev::Key(1)));
        assert!(waiting.is_empty());
    }

    #[test]
    fn input_waits_for_the_manage_round_that_begins_after_the_telling() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        assert_eq!(waiting.hold(Ev::Key(1)), Entry::Queued);
        waiting.landed(4);
        assert_eq!(waiting.freed(), None);
        waiting.began(5);
        waiting.landed(4);
        assert_eq!(waiting.freed(), None);
        waiting.landed(5);
        assert_eq!(drained(&mut waiting), vec![Ev::Key(1)]);
    }

    #[test]
    fn a_telling_during_a_round_waits_for_the_next_one() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.began(5);
        waiting.told();
        waiting.began(6);
        waiting.landed(5);
        assert_eq!(waiting.wait(), Wait::OnRound(6));
        waiting.landed(6);
        assert_eq!(waiting.wait(), Wait::Free);
    }

    #[test]
    fn a_round_that_began_before_the_telling_does_not_free_the_input() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.began(3);
        assert_eq!(waiting.wait(), Wait::Free);
        waiting.told();
        waiting.landed(3);
        assert_eq!(waiting.wait(), Wait::ForRound);
    }

    #[test]
    fn motion_is_merged_into_the_last_waiting_motion() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.hold(Ev::Motion(2));
        waiting.hold(Ev::Motion(3));
        waiting.hold(Ev::Key(1));
        waiting.hold(Ev::Motion(4));
        waiting.ended();
        assert_eq!(
            drained(&mut waiting),
            vec![Ev::Motion(5), Ev::Key(1), Ev::Motion(4)]
        );
    }

    #[test]
    fn a_full_queue_hands_the_event_back() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        for code in 0..QUEUED {
            assert_eq!(waiting.hold(Ev::Key(code as u32)), Entry::Queued);
        }
        assert_eq!(waiting.hold(Ev::Key(999)), Entry::Over(Ev::Key(999)));
        assert_eq!(waiting.len(), QUEUED);
        assert!(!waiting.broken());
    }

    #[test]
    fn motion_still_merges_into_a_full_queue() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        for code in 0..QUEUED - 1 {
            waiting.hold(Ev::Key(code as u32));
        }
        waiting.hold(Ev::Motion(1));
        assert_eq!(waiting.hold(Ev::Motion(1)), Entry::Queued);
        assert_eq!(waiting.len(), QUEUED);
    }

    #[test]
    fn a_telling_while_draining_stops_the_drain() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.hold(Ev::Key(1));
        waiting.hold(Ev::Key(2));
        waiting.began(1);
        waiting.landed(1);
        assert_eq!(waiting.freed(), Some(Ev::Key(1)));
        waiting.told();
        assert_eq!(waiting.freed(), None);
        assert_eq!(waiting.hold(Ev::Key(3)), Entry::Queued);
        waiting.ended();
        assert_eq!(drained(&mut waiting), vec![Ev::Key(2), Ev::Key(3)]);
    }

    #[test]
    fn forgotten_events_leave_the_queue_and_the_rest_keep_their_order() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.hold(Ev::Key(1));
        waiting.hold(Ev::Motion(1));
        waiting.hold(Ev::Key(2));
        waiting.hold(Ev::Key(3));
        waiting.forget(|event| *event == Ev::Key(2));
        waiting.ended();
        assert_eq!(
            drained(&mut waiting),
            vec![Ev::Key(1), Ev::Motion(1), Ev::Key(3)]
        );
    }

    #[test]
    fn new_input_while_draining_goes_behind_the_queue() {
        let mut waiting: Waiting<Ev> = Waiting::new();
        waiting.told();
        waiting.hold(Ev::Key(1));
        waiting.ended();
        assert_eq!(waiting.hold(Ev::Key(2)), Entry::Queued);
        assert_eq!(drained(&mut waiting), vec![Ev::Key(1), Ev::Key(2)]);
    }
}
