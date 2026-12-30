use super::*;

impl Restless {
    pub(super) fn holds_true(&mut self) {
        assert!(self.bench.server.locked(), "the session is open");
        self.has_no_flaw();
        assert!(!self.bench.server.buttons_held(), "a window holds a button");
        let _ = self.state();
        self.one_of_each_runs();
        self.no_restart_is_lost();
        self.the_screens_show_only_the_lock();
        if self.the_lock_must_hear() {
            self.the_hands_are_the_locks();
            if self.chance(2) {
                self.the_lock_hears_a_key();
            }
            if self.chance(2) {
                self.the_lock_hears_the_mouse();
            }
            self.the_guard_hears_the_program();
        }
        self.nobody_else_hears();
    }

    pub(super) fn hired_that_run(&mut self) -> usize {
        let now = self.bench.later(self.ms);
        if let Some(since) = self.bench.life.lock_lets_a_runner_go_since() {
            self.hired.last_mut().unwrap().since = Some(since);
        }
        let still_runs = |worker: &&Worker| {
            let is_waited_for = |since| now < since + ENDED_WITHIN;
            !worker.hired.has_ended() && worker.since.is_none_or(is_waited_for)
        };
        self.hired.iter().filter(still_runs).count()
    }

    pub(super) fn one_of_each_runs(&mut self) {
        let hired = self.hired_that_run();
        let running = self.bench.still_run();
        let seen = self.bench.fake.0.borrow();
        let is_guard = |index: &&usize| seen.started[**index].program == GUARD;
        let guards = running.iter().filter(is_guard).count();
        assert!(guards <= 1, "{guards} guards run");
        let programs = running.len() - guards + hired;
        assert!(programs <= 1, "{programs} lock programs run");
    }

    pub(super) fn a_start_may_be_called_off(&mut self) {
        let started = self.programs_started();
        let waits = self.bench.life.lock_start_that_waits();
        let before = self.waits.replace((waits, started));
        let is_called_off =
            before.is_some_and(|(run, seen)| run.is_some() && run != waits && seen == started);
        if is_called_off && let Some(budget) = &mut self.budget {
            budget.one_went_unseen();
        }
    }

    pub(super) fn a_guard_failed(&mut self) {
        let started = self.programs_started();
        if let Some(budget) = &mut self.budget {
            budget.a_guard_failed(started);
        }
    }

    pub(super) fn programs_started(&self) -> usize {
        let seen = self.bench.fake.0.borrow();
        let all = seen.started.iter();
        all.filter(|started| started.program != GUARD).count()
    }

    pub(super) fn no_restart_is_lost(&mut self) {
        let state = self.state();
        if state.is_none_or(|state| state == LockState::Ready) {
            self.budget = None;
            return;
        }
        let left = self.bench.stands(self.ms).left;
        let started = self.programs_started();
        let is_held = self.holder().is_some();
        match &mut self.budget {
            Some(budget) => budget.sees(left, started, is_held),
            None => self.budget = is_held.then(|| Budget::new(left, started)),
        }
    }

    pub(super) fn the_screens_show_only_the_lock(&mut self) {
        let is_held = self.holder().is_some();
        let asked = match &self.program {
            Some(program) => program.shield.asked_to_open,
            None => self.excused,
        };
        let before = self.client.take().filter(|_| asked);
        let holder = self.bench.server.lock_holder().or(before);
        self.client.clone_from(&holder);
        for screen in &self.screens {
            let pictures = self.bench.server.shown_on(spot(screen));
            let surfaces: Vec<&WlSurface> = pictures
                .iter()
                .filter_map(Picture::counted_surface)
                .collect();
            assert_eq!(surfaces.len(), pictures.len(), "more than the lock");
            for surface in &surfaces {
                let whose = surface.client().map(|client| client.id());
                assert!(whose.is_some() && whose == holder, "not the lock's");
            }
            if is_held {
                let program = self.program.as_ref().unwrap();
                let drawn = program.shield.drawn_on(&screen.port);
                let shown = surfaces.iter().map(|surface| surface.id().protocol_id());
                assert_eq!(Vec::from_iter(shown), Vec::from_iter(drawn));
            }
        }
    }

    pub(super) fn the_hands_are_the_locks(&mut self) {
        let server = &self.bench.server;
        let shield = &self.program.as_ref().unwrap().shield;
        let on = server.pointer_on();
        let mut screens = self.screens.iter();
        let screen = screens.find(|screen| Some(PlaceId(screen.place)) == on);
        let picture = screen.and_then(|screen| shield.picture_on(&screen.port));
        let under = picture.map(|(surface, _)| surface);
        let size = screen.map(|screen| (screen.size.width, screen.size.height));
        let is_beside = shield.pointed.is_none() && picture.map(|(_, size)| size) != size;
        let focus = shield.focus.unwrap();
        assert!(self.drawn().contains(&focus), "the keys are on no screen");
        assert_eq!(under.unwrap_or(focus), focus, "the keys are elsewhere");
        if !server.hands.pointer.is_grabbed() && !is_beside {
            assert_eq!(shield.pointed, under, "the pointer is elsewhere");
        }
    }

    pub(super) fn the_lock_hears_a_key(&mut self) {
        let device = KEYBOARDS[self.dice.below(3) as usize];
        let program = self.program.as_mut().unwrap();
        program.shield.struck.clear();
        let server = &mut self.bench.server;
        server.key_from(device, A, true);
        server.key_from(device, A, false);
        program.shield.hears(server);
        assert_eq!(program.shield.struck, [(A, DOWN), (A, UP)]);
        let kind = match program.by {
            By::Bach(_) => "HEARS plain",
            By::Hand(_) => "HEARS by hand",
            By::Guarded { .. } => "HEARS guarded",
            By::Itself => "HEARS itself",
        };
        self.counts(kind);
    }

    pub(super) fn the_lock_hears_the_mouse(&mut self) {
        let program = self.program.as_mut().unwrap();
        let server = &mut self.bench.server;
        for button in std::mem::take(&mut self.buttons) {
            server.button(MOUSE, button, false);
        }
        server.button(TABLET, LEFT, false);
        program.shield.hears(server);
        if program.shield.pointed.is_none() || server.hands.pointer.is_grabbed() {
            return;
        }
        program.shield.clicked.clear();
        program.shield.scrolled = 0;
        for down in [true, false] {
            server.button(MOUSE, LEFT, down);
        }
        server.scroll(AxisFrame::new(InputTime::now()).value(Axis::Vertical, 15.0));
        program.shield.hears(server);
        assert_eq!(program.shield.clicked, [(LEFT, DOWN), (LEFT, UP)]);
        assert_eq!(program.shield.scrolled, 1);
        self.counts("HEARS the mouse");
    }

    pub(super) fn the_guard_hears_the_program(&mut self) {
        self.the_guard_listens();
        let by = self.program.as_ref().map(|program| &program.by);
        let guard = self.guard.as_ref();
        let guard = guard.filter(|guard| guard.numbers.is_some());
        let (
            Some(By::Guarded {
                number, to_guard, ..
            }),
            Some(guard),
        ) = (by, guard)
        else {
            return;
        };
        let (told, line) = guard.program.as_ref().unwrap();
        assert_eq!(told, number, "the guard listens to another program");
        to_guard.says("ask");
        assert_eq!(line.told(), ["ask"]);
    }

    pub(super) fn nobody_else_hears(&mut self) {
        let Bench { app, server, .. } = &mut self.bench;
        let heard = app.heard(server);
        assert!(!hears_of_the_hands(app, &heard), "an app hears the hands");
        self.pens.learns(&heard);
        assert_eq!(self.pens.said(&heard), [], "an app hears the pen");
        for win in &self.windows {
            let is_closing =
                |(from, opcode, _): &(u32, u32, Vec<u8>)| (*from, *opcode) == (win.top, CLOSE);
            assert!(!heard.iter().any(is_closing), "a window is to close");
            let states = heard_by(&heard, *win).states;
            let is_active = states.iter().flatten().any(|state| *state == ACTIVATED);
            assert!(!is_active, "a window is told that it is active");
        }
        if let Some(manager) = &mut self.manager {
            manager.hears(server);
            assert_eq!(manager.keys, 0, "the window manager hears the keys");
            assert_eq!(manager.pointer, [], "the window manager and the pointer");
        }
        if let Some(shelf) = &mut self.shelf {
            let heard = shelf.hand.heard(server);
            let hears = hears_of_the_hands(&shelf.hand, &heard);
            assert!(!hears, "a launcher hears the hands");
        }
        for shield in self.left.iter_mut().chain(&mut self.strangers) {
            shield.hears(server);
            assert!(shield.hears_nothing(), "who has no lock hears the hands");
            assert!(!shield.holds(), "who has no lock is told that it holds");
        }
    }
}
