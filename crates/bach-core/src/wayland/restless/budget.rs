use std::ops::RangeInclusive;

pub(super) struct Budget {
    first: usize,
    left: usize,
    started: usize,
    unseen: usize,
    free: RangeInclusive<usize>,
    promised_at: usize,
}

impl Budget {
    pub(super) fn new(left: usize, started: usize) -> Budget {
        Budget {
            first: left,
            left,
            started,
            unseen: 0,
            free: 0..=0,
            promised_at: started,
        }
    }

    pub(super) fn one_went_unseen(&mut self) {
        self.unseen += 1;
    }

    pub(super) fn starts_for_nothing(&mut self, times: RangeInclusive<usize>, started: usize) {
        if *times.start() > 0 {
            self.promised_at = started;
        }
        let (least, most) = (self.free.start(), self.free.end());
        self.free = least + times.start()..=most + times.end();
    }

    pub(super) fn promised_at(&self) -> usize {
        self.promised_at
    }

    pub(super) fn a_guard_failed(&mut self, started: usize) {
        if started == self.promised_at {
            self.free = 0..=*self.free.end();
        }
    }

    pub(super) fn sees(&mut self, left: usize, started: usize, is_held: bool) {
        assert!(left <= self.left, "{} restarts are {left}", self.left);
        self.left = left;
        let used = self.first - left;
        let seen = started - self.started;
        let is_coming = usize::from(!is_held);
        assert!(
            used + self.free.start() <= seen + self.unseen + is_coming,
            "{used} restarts for {seen} starts"
        );
        assert!(
            seen <= used + self.free.end(),
            "{seen} starts for {used} restarts"
        );
        if is_held && (self.unseen, &self.free) != (0, &(0..=0)) {
            *self = Budget::new(left, started);
        }
    }
}

#[test]
fn a_restart_is_charged_once_when_its_program_starts_or_before() {
    let mut budget = Budget::new(5, 1);
    for (left, started, is_held) in [
        (5, 1, true),
        (4, 1, false),
        (4, 2, false),
        (4, 2, true),
        (3, 3, true),
    ] {
        budget.sees(left, started, is_held);
    }
    budget.starts_for_nothing(1..=2, 3);
    budget.sees(3, 3, false);
    budget.sees(3, 4, false);
    budget.sees(3, 4, true);
    budget.sees(2, 5, true);
}

#[test]
#[should_panic(expected = "4 restarts are 5")]
fn a_restart_that_is_given_back_is_noticed_also_after_a_sleep() {
    let mut budget = Budget::new(5, 1);
    budget.sees(4, 2, true);
    budget.starts_for_nothing(0..=2, 2);
    budget.sees(5, 2, true);
}

#[test]
#[should_panic(expected = "1 restarts for 1 starts")]
fn a_start_after_a_sleep_that_is_charged_is_noticed() {
    let mut budget = Budget::new(5, 1);
    budget.starts_for_nothing(1..=2, 1);
    budget.sees(4, 2, true);
}

#[test]
#[should_panic(expected = "1 restarts for 0 starts")]
fn a_restart_that_is_charged_while_the_program_stays_is_noticed() {
    Budget::new(5, 1).sees(4, 1, true);
}

#[test]
#[should_panic(expected = "2 restarts for 1 starts")]
fn a_restart_that_is_charged_twice_is_noticed() {
    Budget::new(5, 1).sees(3, 2, true);
}

#[test]
#[should_panic(expected = "2 restarts for 1 starts")]
fn a_restart_that_is_charged_again_while_its_program_comes_is_noticed() {
    let mut budget = Budget::new(5, 1);
    budget.sees(4, 2, false);
    budget.sees(3, 2, true);
}

#[test]
fn a_start_that_was_called_off_before_it_came_may_cost_one_too() {
    let mut budget = Budget::new(5, 1);
    budget.sees(4, 1, false);
    budget.one_went_unseen();
    budget.sees(3, 1, false);
    budget.sees(3, 2, true);
}

#[test]
#[should_panic(expected = "1 starts for 0 restarts")]
fn a_restart_that_costs_nothing_is_noticed() {
    let mut budget = Budget::new(5, 1);
    budget.starts_for_nothing(0..=2, 1);
    budget.sees(5, 1, true);
    budget.sees(5, 2, true);
}

#[test]
fn a_start_after_a_sleep_may_cost_one_when_its_guard_failed_before_it_came() {
    let mut budget = Budget::new(5, 1);
    budget.starts_for_nothing(1..=2, 1);
    budget.a_guard_failed(1);
    budget.sees(4, 2, true);
}

#[test]
#[should_panic(expected = "1 restarts for 1 starts")]
fn a_start_after_a_sleep_that_is_charged_is_noticed_although_a_later_guard_fails() {
    let mut budget = Budget::new(5, 1);
    budget.starts_for_nothing(1..=2, 1);
    budget.a_guard_failed(2);
    budget.sees(4, 2, true);
}

#[test]
#[should_panic(expected = "2 restarts for 2 starts")]
fn a_start_that_came_with_the_wake_up_is_free_although_its_guard_fails_before_it_holds_the_lock() {
    let mut budget = Budget::new(5, 1);
    budget.starts_for_nothing(1..=2, 1);
    budget.sees(4, 2, false);
    budget.a_guard_failed(2);
    budget.sees(3, 3, true);
}

#[test]
#[should_panic(expected = "2 restarts for 2 starts")]
fn a_second_sleep_that_promises_nothing_leaves_the_start_after_the_first_free() {
    let mut budget = Budget::new(5, 1);
    budget.starts_for_nothing(1..=2, 1);
    budget.sees(4, 2, false);
    budget.starts_for_nothing(0..=2, 2);
    budget.sees(4, 2, false);
    budget.a_guard_failed(2);
    budget.sees(3, 3, true);
}
