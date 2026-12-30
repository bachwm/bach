use super::manager::DRAGS;
use super::*;

impl Restless {
    pub(super) fn types(&mut self) {
        let device = KEYBOARDS[self.dice.below(3) as usize];
        let code = self.dice.pick(&KEYS);
        self.strikes(device, code);
    }

    pub(super) fn strikes(&mut self, device: DeviceId, code: u32) {
        let down = !self.held.contains(&(device, code));
        let must_hear = self.the_lock_must_hear();
        self.forgets_what_was_struck();
        let has_heard_it = |program: &Program| program.shield.down.contains(&code);
        let has_heard_it = self.program.as_ref().is_some_and(has_heard_it);
        self.presses(device, code, down);
        self.the_lock_hears();
        if !must_hear || down && self.may_be_another_s(code) {
            return;
        }
        let took = |held: DeviceId| self.bench.server.hands.grip.took(held, code);
        let mut others = self.held.iter().filter(|(held, _)| *held != device);
        let is_held = others.any(|(other, held)| *held == code && !took(*other));
        let is_told = !is_held && (down || has_heard_it);
        let told = is_told.then_some((code, if down { DOWN } else { UP }));
        let struck = &self.program.as_ref().unwrap().shield.struck;
        assert_eq!(*struck, Vec::from_iter(told), "the lock and key {code}");
        self.counts("HEARS any key");
    }

    fn may_be_another_s(&self, code: u32) -> bool {
        let holds = |codes: &[u32]| self.held.iter().any(|(_, code)| codes.contains(code));
        let is_a_chord = holds(&ALT) && holds(&SHIFT) && holds(&[CTRL[0], CTRL[1], CAPS]);
        is_a_chord && [RETURN, LOCKS].contains(&code) || self.manager.is_some() && code == MUTE
    }

    pub(super) fn presses(&mut self, device: DeviceId, code: u32, down: bool) {
        let way = if down { "down" } else { "up" };
        self.does(format!("key {code} {way} on {device:?}"));
        if down {
            self.held.insert((device, code));
        } else {
            self.held.remove(&(device, code));
        }
        let holds = |codes: &[u32]| self.held.iter().any(|(_, code)| codes.contains(code));
        let is_emergency = code == RETURN
            && down
            && holds(&ALT)
            && holds(&SHIFT)
            && holds(&[CTRL[0], CTRL[1], CAPS]);
        self.excused |= is_emergency;
        self.bench.server.key_from(device, code, down);
    }

    pub(super) fn lets_go(&mut self) {
        for (device, code) in std::mem::take(&mut self.held) {
            self.presses(device, code, false);
        }
    }

    pub(super) fn chord(&mut self, last: u32) {
        self.lets_go();
        let first = KEYBOARDS[self.dice.below(3) as usize];
        let second = KEYBOARDS[self.dice.below(3) as usize];
        let alt = self.dice.pick(&ALT);
        let alt = if self.is_german { ALT[0] } else { alt };
        let with = [
            (first, self.dice.pick(&CTRL)),
            (second, alt),
            (first, self.dice.pick(&SHIFT)),
            (second, last),
        ];
        for (device, code) in with {
            self.presses(device, code, true);
        }
    }

    pub(super) fn grips(&mut self) {
        self.goes_on();
        let last = self.dice.pick(&LAST_OF_A_CHORD);
        let holder = self.holder().filter(|_| !self.away);
        let stands = self.state().map(|_| self.bench.stands(self.ms));
        let comes = stands.is_some_and(|stands| stands.left > 0 && stands.program.is_some());
        self.lets_go();
        self.forgets_what_was_struck();
        let must_hear = self.the_lock_must_hear();
        self.chord(last);
        self.the_lock_hears();
        if let Some(holder) = holder {
            let program = self.program.as_ref().unwrap();
            let struck = &program.shield.struck;
            let is_heard = struck.iter().any(|(code, _)| *code == last);
            let ours = last == RETURN || last == LOCKS && self.kept.is_some();
            let ours = ours && !self.is_by_itself();
            assert_eq!(is_heard, must_hear && !ours, "the lock and the key {last}");
            self.goes_on();
            let is_new = last == RETURN && comes;
            assert_eq!(self.is_replaced(holder), is_new, "the key {last}");
        }
        if self.dice.below(3) > 0 {
            self.lets_go();
        }
    }

    pub(super) fn mutes(&mut self) {
        self.goes_on();
        self.lets_go();
        self.forgets_what_was_struck();
        let must_hear = self.the_lock_must_hear();
        if let Some(manager) = &mut self.manager {
            manager.hears(&mut self.bench.server);
            manager.mutes = 0;
        }
        let device = KEYBOARDS[self.dice.below(3) as usize];
        for down in [true, false] {
            self.presses(device, MUTE, down);
        }
        self.the_lock_hears();
        let program = self.program.as_ref();
        let is_heard = program.is_some_and(|program| !program.shield.struck.is_empty());
        if let Some(manager) = &mut self.manager {
            manager.hears(&mut self.bench.server);
            assert_eq!(manager.mutes, 1, "the window manager and the volume key");
            assert!(!is_heard, "the lock hears a key of the window manager");
        } else {
            assert!(is_heard || !must_hear, "nobody hears the volume key");
        }
    }

    pub(super) fn a_keyboard_goes(&mut self) {
        let device = KEYBOARDS[self.dice.below(3) as usize];
        self.this_keyboard_goes(device);
    }

    pub(super) fn this_keyboard_goes(&mut self, device: DeviceId) {
        self.does(format!("{device:?} goes"));
        self.held.retain(|(held, _)| *held != device);
        self.bench.server.device_gone(device);
    }

    pub(super) fn points(&mut self) {
        let to = (self.dice.below(4_000), self.dice.below(1_200));
        let what = self.dice.below(4);
        self.does(format!("the pointer goes to {to:?}, {what}"));
        let server = &mut self.bench.server;
        server.pointer_to(f64::from(to.0), f64::from(to.1));
        let button = self.dice.pick(&[LEFT, RIGHT]);
        match what {
            0 => {
                server.button(MOUSE, button, true);
                self.buttons.insert(button);
            }
            1 => {
                server.button(MOUSE, button, false);
                self.buttons.remove(&button);
            }
            2 => {
                server.scroll(AxisFrame::new(InputTime::now()).value(Axis::Vertical, 15.0));
            }
            _ => {}
        }
    }

    pub(super) fn uses_the_pen(&mut self) {
        let at = (self.dice.below(1_000), self.dice.below(1_000));
        let what = self.dice.below(6);
        self.does(format!("the pen goes to {at:?}, {what}"));
        let at = (f64::from(at.0) / 1_000.0, f64::from(at.1) / 1_000.0);
        let server = &mut self.bench.server;
        if server.hands.tablets.is_empty() {
            tablet_comes(server);
        }
        match what {
            0 | 1 => touches(server, at),
            2 => lifts(server, at),
            3 => server.pen_left(TABLET),
            4 => server.device_gone(TABLET),
            _ => hovers(server, at),
        }
    }

    pub(super) fn the_pen_touches(&mut self) -> Vec<Says> {
        self.does("the pen touches a window".to_string());
        let server = &mut self.bench.server;
        tablet_comes(server);
        touches(server, (0.5, 0.5));
        let heard = self.bench.app.heard(server);
        self.pens.learns(&heard);
        self.pens.said(&heard)
    }

    pub(super) fn plugs(&mut self) {
        let place = self.dice.below(3);
        let size = SIZES[self.dice.below(4) as usize];
        let port = PORTS[place as usize];
        let at = self.screens.iter().position(|one| one.port == port);
        match at {
            Some(at) if self.dice.below(3) > 0 => {
                self.does(format!("screen {place} goes"));
                self.screens.remove(at);
            }
            Some(at) => {
                self.does(format!("screen {place} is {size:?} now"));
                self.screens[at] = a_screen(place, size);
            }
            None => {
                self.does(format!("screen {place} comes with {size:?}"));
                let at = u32::try_from(self.screens.len()).unwrap() + 1;
                let at = self.dice.below(at) as usize;
                self.screens.insert(at, a_screen(place, size));
            }
        }
        self.arranges();
    }

    pub(super) fn a_screen_takes_the_place_of_another(&mut self) {
        if self.screens.len() < 2 {
            self.plugs();
            return;
        }
        let most = u32::try_from(self.screens.len()).unwrap();
        let gone = self.screens.remove(self.dice.below(most) as usize);
        self.arranges();
        let is_dark = |place: &u32| {
            let port = PORTS[*place as usize];
            self.screens.iter().all(|screen| screen.port != port)
        };
        let mut free: Vec<u32> = (0..3).filter(is_dark).collect();
        free.sort_by_key(|place| PORTS[*place as usize] == gone.port);
        let size = SIZES[self.dice.below(4) as usize];
        self.does(format!("{} goes, screen {} comes", gone.port, free[0]));
        let at = self.dice.below(most) as usize;
        self.screens.insert(at, a_screen(free[0], size));
        self.arranges();
        let screen = &self.screens[at];
        let (x, y) = (f64::from(screen.at.x), f64::from(screen.at.y));
        self.bench.server.pointer_to(x + 100.0, y + 100.0);
    }

    pub(super) fn all_go_dark(&mut self) {
        self.does("every screen goes dark".to_string());
        self.screens.clear();
        self.arranges();
    }

    pub(super) fn goes_away(&mut self) {
        self.does("the display goes away".to_string());
        self.away = true;
        self.held.clear();
        let Bench { life, server, .. } = &mut self.bench;
        life.display_away(true);
        server.screens_out_of_sight();
        server.hands_away();
    }

    pub(super) fn comes_back(&mut self) {
        self.does("the display comes back".to_string());
        self.away = false;
        let now = self.bench.later(self.ms);
        let Bench { life, server, .. } = &mut self.bench;
        life.display_back(server, now);
    }

    pub(super) fn sleeps(&mut self) {
        self.goes_on();
        let started = self.programs_started();
        let before = self.holder();
        let hears = |program: &Program| match program.by {
            By::Guarded { .. } => program.shield.was_typed_to,
            By::Bach(_) | By::Hand(_) => true,
            By::Itself => false,
        };
        let ends = before.filter(|_| self.program.as_ref().is_some_and(hears));
        let may_end = self.program.as_ref().is_some_and(hears);
        self.excused |= may_end;
        if self.dice.below(4) > 0 {
            self.does("the computer goes to sleep".to_string());
            let now = self.bench.later(self.ms);
            let Bench { life, server, .. } = &mut self.bench;
            life.goes_to_sleep(server, now);
            self.asleep = true;
            if self.chance(2) {
                self.all_go_dark();
            }
            if self.chance(2) {
                self.goes_on();
                self.somebody_says_yes("during the sleep");
                self.goes_on();
                assert!(self.bench.server.locked(), "it opens during the sleep");
            }
            self.time_passes();
        }
        self.does("the computer is awake".to_string());
        self.asleep = false;
        let now = self.bench.later(self.ms);
        let Bench { life, server, .. } = &mut self.bench;
        match self.dice.below(3) {
            0 => life.slept(server, now),
            1 => {
                life.slept(server, now);
                life.woke(server, now);
            }
            _ => {
                life.goes_to_sleep(server, now);
                life.woke(server, now);
            }
        }
        if let Some(number) = ends {
            assert!(self.is_replaced(number), "the program stays after a sleep");
        }
        let budget = self.budget.as_mut();
        if let Some(budget) = budget.filter(|_| before.is_none() || may_end) {
            budget.starts_for_nothing(usize::from(ends.is_some())..=2, started);
        }
    }

    pub(super) fn time_passes(&mut self) {
        let ms = u64::from(self.dice.pick(&PASSES));
        let are_silent = self.chance(4);
        let all = if are_silent { "silent" } else { "well" };
        self.does(format!("{ms} ms pass, all are {all}"));
        self.passes(ms, are_silent);
    }

    pub(super) fn the_program_draws(&mut self) {
        let (faces, drawn) = (self.dice.below(4), self.dice.below(4));
        self.draws(faces as usize, drawn as usize);
    }

    pub(super) fn a_face_is_taken_back(&mut self) {
        let (which, goes_on) = (self.dice.below(3) as usize, self.chance(2));
        let Some(program) = &mut self.program else {
            return;
        };
        program.shield.hears(&mut self.bench.server);
        if program.shield.takes_a_face_back(which, goes_on) {
            program.shield.hears(&mut self.bench.server);
            self.does(format!(
                "the program takes a face back, draws on: {goes_on}"
            ));
        }
    }

    pub(super) fn is_shown(&mut self) {
        if self.bench.server.lock_waits() && !self.away {
            self.does("the lock is shown".to_string());
            self.bench.server.lock_shown();
        }
    }

    pub(super) fn the_program_goes(&mut self) {
        let Some(program) = self.program.take() else {
            return;
        };
        self.does("the lock program goes".to_string());
        self.excused = true;
        if self.chance(2) {
            return;
        }
        if let By::Hand(hired) = &program.by {
            hired.ends();
        }
        let index = match program.by {
            By::Bach(index) | By::Guarded { index, .. } => Some(index),
            By::Hand(_) | By::Itself => None,
        };
        drop(program);
        if let Some(index) = index {
            self.has_ended(index);
        }
    }

    pub(super) fn the_guard_goes(&mut self) {
        let Some(guard) = self.guard.take() else {
            return;
        };
        self.does("the guard goes".to_string());
        self.a_guard_failed();
        self.excused |= self.is_guarded();
        let index = guard.index;
        let has_ended = self.chance(2);
        if has_ended || self.chance(2) {
            drop(guard);
        } else {
            let _ = guard.end.tries_to_say("open");
            self.a_guard_is_over(Some(guard));
        }
        if has_ended {
            self.has_ended(index);
        }
    }

    pub(super) fn a_password_is_wrong(&mut self) {
        self.the_guard_listens();
        let Some(guard) = self.guard.as_ref().filter(|guard| guard.numbers.is_some()) else {
            return;
        };
        let until = self.dice.below(100_000);
        let how = ["waiting", "checking"][self.dice.below(2) as usize];
        let note = format!("{} {until} {how}", self.wrong + 1);
        if guard.end.tries_to_say(format!("note {note}")).is_ok() {
            self.wrong += 1;
            self.does(format!("a password is wrong: {note}"));
            self.note = Some(note);
        }
    }

    pub(super) fn a_yes_does_not_count(&mut self) {
        self.the_guard_listens();
        let Some(guard) = &self.guard else {
            return;
        };
        let Some((lock, sleep)) = guard.numbers else {
            return;
        };
        let which = self.dice.below(6);
        let mut is_wrong = false;
        match which {
            0 => guard.says_yes((lock + 1, sleep)),
            1 => guard.says_yes((lock, sleep + 1)),
            2 => guard.says_yes((lock, sleep.wrapping_sub(1))),
            3 => {
                for old in &self.old_guards {
                    old.says_yes((lock, sleep));
                }
            }
            4 => {
                let program = self.program.as_ref().map(|program| &program.by);
                if let Some(By::Guarded { talk, .. }) = program {
                    let _ = talk.tries_to_say(format!("yes password {lock} {sleep}"));
                    is_wrong = true;
                }
            }
            _ => {
                let word = NO_WORDS[self.dice.below(8) as usize];
                let _ = guard.end.tries_to_say(word);
                is_wrong = true;
            }
        }
        self.excused |= is_wrong;
        self.does(format!("a yes that does not count: {which}"));
        if which == 5 {
            self.a_guard_failed();
            let guard = self.guard.take();
            self.a_guard_is_over(guard);
        }
    }

    pub(super) fn a_guarded_program_opens_by_itself(&mut self) {
        if !self.is_guarded() {
            return;
        }
        self.does("a guarded lock program opens by itself".to_string());
        self.excused = true;
        let program = self.program.as_mut().unwrap();
        program.shield.asks_to_open(&mut self.bench.server);
    }

    pub(super) fn one_that_left_asks(&mut self) {
        let most = u32::try_from(self.left.len()).unwrap();
        if most == 0 {
            return;
        }
        let which = self.dice.below(most) as usize;
        let mut shield = self.left.swap_remove(which);
        self.does("one that lost the lock asks to open".to_string());
        shield.asks_to_open(&mut self.bench.server);
    }

    pub(super) fn a_stranger_tries(&mut self) {
        if self.bench.server.locked_by() == Some(LockedBy::Left) {
            return;
        }
        let server = &mut self.bench.server;
        hears_all(server);
        let (holder, was_locked) = (server.lock_holder(), server.locked());
        let what = self.dice.below(5);
        self.does(format!("a stranger tries: {what}"));
        let server = &mut self.bench.server;
        if self.strangers.is_empty() || self.strangers.len() < 3 && what == 0 {
            let hand = Hand::new(server, "restless-stranger");
            self.strangers.push(Shield::of(server, hand));
        } else {
            let mut stranger = self.strangers.remove(0);
            match what {
                0 | 1 => stranger.asks_for_the_lock(server),
                2 | 3 => {
                    if what == 3 {
                        stranger.lays_all_down();
                    }
                    stranger.asks_for_faces(3);
                    stranger.hears(server);
                    stranger.draws(3);
                    stranger.hears(server);
                }
                _ => stranger.asks_to_open(server),
            }
            if !stranger.is_let_go() {
                self.strangers.push(stranger);
            }
        }
        let server = &self.bench.server;
        assert_eq!(server.lock_holder(), holder, "a stranger has the lock");
        assert_eq!(server.locked(), was_locked, "a stranger moved the lock");
    }

    pub(super) fn somebody_says_yes(&mut self, when: &str) {
        if self.is_by_itself() || !self.can_say_yes() {
            return;
        }
        self.does(format!("a right yes comes {when}"));
        self.says_yes();
        self.excused |= !self.is_guarded();
    }

    pub(super) fn is_opened_while_away(&mut self) {
        self.somebody_says_yes("while the display is away");
        if self.chance(2) {
            self.comes_back();
        }
    }

    pub(super) fn opens(&mut self) {
        self.lets_go();
        let how = match self.program.as_ref().unwrap().by {
            By::Bach(_) => "plain",
            By::Hand(_) => "by hand",
            By::Guarded { .. } => "guarded",
            By::Itself => "itself",
        };
        let waits = !self.is_by_itself();
        let key = self.dice.below(4);
        self.does(format!("the lock OPENS, {how}: {key}"));
        if key > 0 {
            self.presses(KEYBOARDS[0], RETURN, true);
        }
        self.says_yes();
        self.follows();
        if key > 0 && waits {
            assert!(self.bench.server.locked(), "it opens with a key down");
            match key {
                1 => self.presses(KEYBOARDS[0], RETURN, false),
                2 => {
                    self.held.clear();
                    self.bench.server.device_gone(KEYBOARDS[0]);
                }
                _ => {
                    self.ms += KEYS_UP_WITHIN;
                    self.bench.tick(self.ms);
                }
            }
            self.follows();
        }
        assert!(!self.bench.server.locked(), "the session stays locked");
        self.lets_go();
        let Bench { app, server, .. } = &mut self.bench;
        let heard = app.heard(server);
        for struck in app.keyboard_heard(&heard, KEY) {
            assert!(!waits && word(&struck, 12) == UP, "the app hears {key}");
        }
        for comes in app.keyboard_heard(&heard, FOCUSED) {
            let held = word(&comes, 8);
            assert!(!waits || held == 0, "the app hears of a key of the lock");
        }
        let program = self.program.take().unwrap();
        if self.chance(2) {
            self.leaves(program);
        }
        let guard = self.guard.take();
        self.a_guard_is_over(guard);
    }

    pub(super) fn opens_and_locks_again(&mut self) {
        self.goes_on();
        if self.away || !self.can_say_yes() {
            return;
        }
        self.shelf = None;
        self.opens();
        let then = self.bench.started();
        self.note = None;
        self.wrong = 0;
        self.excused = true;
        self.goes_on();
        let lock = self.a_block();
        self.sets(Some(lock));
        self.goes_on();
        self.bench.server.keyboard(None);
        self.is_german = false;
        self.the_open_session_hears();
        self.a_stranger_tries();
        if self.chance(3) {
            self.passes(LEAVES_WITHIN, false);
            self.goes_on();
            let running = self.bench.still_run();
            assert!(running.iter().all(|index| *index >= then), "{running:?}");
        }
        let bach_locks = match self.dice.below(6) {
            0 | 1 => {
                self.sets(None);
                false
            }
            2 | 3 => self.says_nothing_of_the_lock() && self.chance(2),
            _ => true,
        };
        if !bach_locks {
            self.goes_on();
            self.the_manager_drags();
            self.comes_by_itself();
            self.the_drag_has_ended();
            self.begins_anew();
            self.bench.app.heard(&mut self.bench.server);
        } else {
            self.locks_again();
        }
    }

    fn says_nothing_of_the_lock(&mut self) -> bool {
        let opens = self.chance(2);
        self.does(format!(
            "the settings lose their lock line, the password opens: {opens}"
        ));
        self.sets_no_line(opens);
        for _ in 0..3 {
            self.goes_on();
        }
        let locks = self.bench.life.does_not_lock().is_none();
        assert!(opens || !locks, "Bach locks what nobody can open");
        self.settings = locks.then(|| own(None));
        self.counts(match locks {
            true => "NO LINE and a lock",
            false => "NO LINE and no lock",
        });
        locks
    }

    fn sets_no_line(&mut self, opens: bool) {
        let looked = match opens {
            true => "password\nready",
            false => "no-password it has none\nready",
        };
        self.bench.fake.0.borrow_mut().look_says = Some(looked.to_string());
        self.bench.reads(&Locking::Unsaid, self.ms);
        if !std::mem::replace(&mut self.has_no_line, true) {
            self.settings = None;
        }
    }

    fn the_manager_drags(&mut self) {
        let drags = self.chance(2);
        if drags && self.manager.is_none() {
            self.the_pen_touches();
        }
        if let Some(manager) = &mut self.manager {
            let server = &mut self.bench.server;
            if drags {
                server.button(MOUSE, LEFT, true);
            }
            manager.answers(server, if drags { DRAGS } else { 0 });
            manager.forgets();
        }
    }

    fn the_drag_has_ended(&mut self) {
        if let Some(manager) = &mut self.manager {
            manager.answers(&mut self.bench.server, 0);
            manager.hears_the_end_of_a_drag();
        }
    }

    pub(super) fn locks_again(&mut self) {
        let how = self.dice.below(8);
        self.does(format!("the session is locked again: {how}"));
        self.the_manager_drags();
        let now = self.bench.later(self.ms);
        let Bench { life, server, .. } = &mut self.bench;
        match how {
            0 => life.lock_asked(server, now).unwrap(),
            1 => life.logind_locks(server, now),
            2 => life.goes_dark(server, now),
            3 => {
                life.is_unused(Duration::from_secs(3_600), None, server, now);
            }
            4 => {
                life.goes_to_sleep(server, now);
                assert!(server.locked(), "the session sleeps open");
                life.woke(server, now);
            }
            _ => self.chord(LOCKS),
        }
        assert!(self.bench.server.locked(), "the session stays open");
        self.the_drag_has_ended();
        self.begins_anew();
        self.bench.app.heard(&mut self.bench.server);
    }

    pub(super) fn a_yes_is_void(&mut self) {
        self.goes_on();
        if self.away || self.is_by_itself() || !self.can_say_yes() {
            return;
        }
        self.lets_go();
        self.presses(KEYBOARDS[0], RETURN, true);
        self.does("a yes comes with a key down".to_string());
        self.says_yes();
        self.follows();
        assert!(self.bench.server.locked(), "it opens with a key down");
        self.excused = true;
        match self.dice.below(3) {
            0 => self.sleeps(),
            1 if self.takes() => {}
            _ => self.goes_away(),
        }
        self.lets_go();
        self.goes_on();
    }

    pub(super) fn an_app_moves(&mut self) {
        self.does("an app opens a window".to_string());
        self.opens_a_window();
    }

    pub(super) fn a_launcher_opens(&mut self) {
        if self.screens.is_empty() {
            return;
        }
        self.does("a launcher opens".to_string());
        let server = &mut self.bench.server;
        let mut shelf = Shelf::new(server, "restless-launcher");
        quiet(&shelf.hand);
        let (_, heard) = shelf.shows(server, LAUNCHER);
        let hears = hears_of_the_hands(&shelf.hand, &heard);
        assert!(!hears, "a launcher hears the hands");
        self.shelf = Some(shelf);
    }

    pub(super) fn is_taken(&mut self) {
        self.takes();
    }

    pub(super) fn takes(&mut self) -> bool {
        self.goes_on();
        self.forgets_what_was_struck();
        let before = self.program.as_ref().map(|program| program.number);
        let by_hand = self.chance(3);
        let taken = if by_hand {
            self.does("bachctl lock take PROGRAM".to_string());
            self.bench.by_hand(self.ms).is_ok()
        } else {
            self.does("bachctl lock take".to_string());
            !self.bench.takes(self.ms).starts_with("refused")
        };
        if !taken {
            return false;
        }
        if self.is_by_itself() {
            let server = &mut self.bench.server;
            for down in [true, false] {
                server.key_from(KEYBOARDS[0], A, down);
            }
            self.the_lock_hears();
            let struck = &self.program.as_ref().unwrap().shield.struck;
            assert_eq!(struck, &[], "a key goes to it after the take");
        }
        self.waits_by_hand = by_hand;
        self.begins_anew();
        if let Some(number) = before {
            assert!(self.is_replaced(number), "the program stays after a take");
        }
        if self.is_by_itself() {
            let shield = &self.program.as_ref().unwrap().shield;
            assert_eq!(shield.focus, None, "it keeps the keys after a take");
            assert_eq!(shield.pointed, None, "it keeps the pointer after a take");
        }
        true
    }

    pub(super) fn settings_change(&mut self) {
        self.goes_on();
        self.does("the settings change".to_string());
        if self.chance(2) {
            let layout = ["us", "us,ru", "de"][self.dice.below(3) as usize];
            let options = ["grp:alt_shift_toggle", "ctrl:nocaps"][self.dice.below(2) as usize];
            self.is_german = layout == "de";
            let block = keyed(layout, Some(options));
            self.bench.server.keyboard(Some(&block));
            return;
        }
        match self.dice.below(5) {
            0 => self.sets(None),
            1 => self.sets_no_line(true),
            _ => {
                let lock = self.a_block();
                self.sets(Some(lock));
            }
        }
    }

    pub(super) fn uses_the_windows_keys(&mut self) {
        self.lets_go();
        self.forgets_what_was_struck();
        let keys = OF_THE_WINDOWS[self.dice.below(4) as usize];
        self.does(format!("a key of the windows: {keys:?}"));
        let before = self.windows_stand();
        let must_hear = self.the_lock_must_hear();
        let device = KEYBOARDS[self.dice.below(3) as usize];
        for code in keys {
            self.presses(device, *code, true);
        }
        self.lets_go();
        assert_eq!(self.windows_stand(), before, "the windows moved");
        self.the_lock_hears();
        if must_hear {
            let last = *keys.last().unwrap();
            let struck = &self.program.as_ref().unwrap().shield.struck;
            assert!(struck.contains(&(last, DOWN)), "the lock misses {last}");
            assert!(struck.contains(&(last, UP)), "the lock misses {last}");
        }
    }

    pub(super) fn windows_stand(&self) -> Vec<WindowId> {
        let stack = self.bench.server.windows().stack();
        stack.iter().map(|window| window.id).collect()
    }

    pub(super) fn is_told_from_elsewhere(&mut self) {
        let what = self.dice.below(6);
        self.does(format!("something is told from elsewhere: {what}"));
        let now = self.bench.later(self.ms);
        let Bench { life, server, .. } = &mut self.bench;
        match what {
            0 => life.logind_unlocks(server, now),
            1 => life.logind_locks(server, now),
            2 => assert!(life.lock_check_asked(server, now).is_err()),
            3 => life.goes_dark(server, now),
            4 => life.lock_asked(server, now).unwrap(),
            _ => {
                life.is_unused(Duration::from_secs(3_600), None, server, now);
            }
        }
    }

    pub(super) fn nothing_starts(&mut self) {
        self.goes_on();
        self.does("no program can be started".to_string());
        self.bench.fake.0.borrow_mut().refuse = true;
        match self.dice.below(3) {
            0 => self.the_program_goes(),
            1 => self.the_guard_goes(),
            _ => self.is_taken(),
        }
        self.goes_on();
        self.time_passes();
        self.goes_on();
        self.bench.fake.0.borrow_mut().refuse = false;
        self.does("programs can be started again".to_string());
        self.excused = true;
        self.budget = None;
    }
}
