#[cfg(test)]
mod bach {
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::process::Command;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use bach_core::{Canvas, Server};
    use bach_kit::look::Faces;
    use bach_model::{DeviceId, PlaceId, Point, Size, Spot};
    use bach_settings::desk::Way;
    use bach_settings::page::{Key, List, Page, Spot as On, Tab, Worn};
    use bach_settings::painter::Painter;
    use bach_settings::plan::{Fitted, Plan, plan};
    use bach_settings::power::{BUTTON, works};
    use bach_settings::told::{Refused, State, Turn};
    use bach_theme::{BUILT_IN, Colours, Followed, Shade};
    use serde_json::{Value, json};
    use wayland_client::Connection;

    const LONGEST: Duration = Duration::from_secs(20);
    const MOUSE: DeviceId = DeviceId(1);
    const LEFT: u32 = 0x110;
    const ESCAPE: u32 = 1;
    const ENTER: u32 = 28;
    const TAB: u32 = 15;
    const UP: u32 = 103;
    const KEY_Q: u32 = 16;
    const LETTERS: [(u32, char); 4] = [(24, 'o'), (17, 'w'), (57, ' '), (30, 'a')];
    const BACKSPACE: u32 = 14;
    const SHIFT: u32 = 42;
    const SUPER: u32 = 125;
    const NEAR: u8 = 16;
    const AWAY: (f64, f64) = (1.0, 1.0);
    const ARROW: (f64, f64) = (8.0, 40.0);
    const CORNER: Point = Point { x: 0, y: 0 };
    const ROOM: (u32, u32) = (1400, 840);
    const PROGRAMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bin");

    fn until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
        let begun = Instant::now();
        loop {
            if let Some(found) = found() {
                return found;
            }
            assert!(begun.elapsed() < LONGEST, "{what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn monitor(id: u64, name: &str, port: &str, x: i64) -> Value {
        let mode =
            |width: u32, height: u32| json!({"width": width, "height": height, "mhz": 60000});
        json!({
            "id": id, "place": id, "name": name, "given": null, "port": port, "plugged": true,
            "standing": "lit", "why": null,
            "shows": {
                "mode": mode(1920, 1080), "scale_percent": 100, "turned": "upright",
                "flipped": false, "x": x, "y": 0, "mirrors": null
            },
            "modes": [mode(1920, 1080), mode(1280, 720)], "more_modes": 0, "settings": []
        })
    }

    fn two() -> Value {
        json!({
            "monitors": [
                monitor(3, "DEL-S3221QS-ABC1", "DP-1", 0),
                monitor(5, "DEL-P2414H-42XY", "DP-2", 1920),
            ],
            "more_monitors": 0, "trial": null, "screens": "on",
            "settings": {"source": "file", "safe_mode": false, "trouble": null, "mistakes": 0},
            "session": {"locked": false}, "captured": [], "captured_windows": 0,
            "window_manager": "in control"
        })
    }

    #[derive(Default)]
    struct Kept {
        state: Value,
        version: u64,
        asked: Vec<String>,
        refuses: Option<&'static str>,
        watched: Vec<UnixStream>,
    }

    type Shared = Arc<(Mutex<Kept>, Condvar)>;

    struct Control {
        kept: Shared,
        path: PathBuf,
        over: Arc<AtomicBool>,
    }

    impl Control {
        fn new() -> Self {
            static NUMBER: AtomicU32 = AtomicU32::new(0);
            let number = NUMBER.fetch_add(1, Ordering::Relaxed);
            let name = format!("bach-settings-{}-{number}.sock", std::process::id());
            let path = std::env::temp_dir().join(name);
            let _ = fs::remove_file(&path);
            let listener = UnixListener::bind(&path).unwrap();
            let kept = Shared::default();
            kept.0.lock().unwrap().state = two();
            let over = Arc::new(AtomicBool::new(false));
            let (shared, ends) = (Arc::clone(&kept), Arc::clone(&over));
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if ends.load(Ordering::Relaxed) {
                        return;
                    }
                    let shared = Arc::clone(&shared);
                    thread::spawn(move || answers(stream.unwrap(), &shared));
                }
            });
            Self { kept, path, over }
        }

        fn becomes(&self, change: impl FnOnce(&mut Value)) {
            let mut kept = self.kept.0.lock().unwrap();
            change(&mut kept.state);
            kept.version += 1;
            self.kept.1.notify_all();
        }

        fn state(&self) -> State {
            let state = self.kept.0.lock().unwrap().state.clone();
            State::told(&json!({"state": state})).unwrap()
        }

        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut self.kept.0.lock().unwrap().asked)
        }

        fn hangs_up(&self) {
            for stream in self.kept.0.lock().unwrap().watched.drain(..) {
                stream.shutdown(std::net::Shutdown::Both).unwrap();
            }
        }
    }

    impl Drop for Control {
        fn drop(&mut self) {
            self.over.store(true, Ordering::Relaxed);
            let _ = UnixStream::connect(&self.path);
            let _ = fs::remove_file(&self.path);
        }
    }

    fn answers(stream: UnixStream, shared: &Shared) -> Option<()> {
        let mut lines = BufReader::new(stream.try_clone().ok()?).lines();
        let says = |told: &Value| writeln!(&stream, "{told}").ok();
        let greeting = lines.next()?.ok()?;
        says(&json!({"bach-control": 1, "speaks": [1], "run": "00ff"}))?;
        let first = lines.next()?.ok()?;
        if first == "watch" {
            assert_eq!(greeting, "bach-control 1");
            let mut told = None;
            let again = stream.try_clone().ok()?;
            shared.0.lock().unwrap().watched.push(again);
            loop {
                let kept = shared.0.lock().unwrap();
                let same = |kept: &mut Kept| Some(kept.version) == told;
                let kept = shared.1.wait_while(kept, same).unwrap();
                told = Some(kept.version);
                let state = json!({"state": kept.state});
                drop(kept);
                says(&state)?;
                assert_eq!(lines.next()?.ok()?, "next");
            }
        }
        assert_eq!(greeting, "bach-control 1 00ff");
        let (last, answers) = match first.split(' ').next() {
            Some("change") => ("apply".to_owned(), 1),
            Some("tablet") => ("tablet keep".to_owned(), 2),
            _ => (first.clone(), 1),
        };
        let mut request = vec![first];
        while *request.last()? != last {
            request.push(lines.next()?.ok()?);
        }
        let mut kept = shared.0.lock().unwrap();
        kept.asked.push(request.join("\n"));
        let refused = kept.refuses.take();
        drop(kept);
        let answer = refused.map_or_else(
            || json!({"done": {"trial": 7}}),
            |text| json!({"refused": {"code": "taken", "text": text}}),
        );
        (0..answers).try_for_each(|_| says(&answer))
    }

    struct Stage {
        server: Server,
        control: Control,
        runs: JoinHandle<Result<(), String>>,
        room: (u32, u32),
        canvas: Canvas,
        pointer: (f64, f64),
        page: Page,
        faces: Rc<Faces>,
        colours: Colours,
    }

    impl Stage {
        fn on(room: (u32, u32), with_bach: bool) -> Self {
            let mut server = Server::new().unwrap();
            server.keyboard(None);
            server.screens(&[Spot {
                place: PlaceId(1),
                at: CORNER,
                size: Size {
                    width: room.0,
                    height: room.1,
                },
            }]);
            let control = Control::new();
            let (ours, theirs) = UnixStream::pair().unwrap();
            server.welcome(ours).unwrap();
            let config = control.path.with_extension("config").into_os_string();
            let path = with_bach.then(|| control.path.clone());
            let runs = thread::spawn(move || {
                let wayland = Connection::from_socket(theirs).map_err(|error| error.to_string())?;
                bach_settings::serves(&wayland, path, |name| match name {
                    "XDG_CONFIG_HOME" => Some(config.clone()),
                    "PATH" => Some(PROGRAMS.into()),
                    _ => None,
                })
            });
            server.pointer_to(AWAY.0, AWAY.1);
            let mut page = Page::default();
            if with_bach {
                page.hears(control.state(), Instant::now());
            }
            Self {
                server,
                control,
                runs,
                room,
                canvas: Canvas::new(room.0, room.1).unwrap(),
                pointer: AWAY,
                page,
                faces: Rc::new(Faces::built_in().unwrap()),
                colours: BUILT_IN.dark,
            }
        }

        fn new() -> Self {
            let mut stage = Self::on(ROOM, true);
            stage.reads("the first picture");
            stage
        }

        fn goes_on(&mut self) {
            self.server.dispatch().unwrap();
            self.server.tick();
            self.server.flush().unwrap();
            assert!(!self.runs.is_finished(), "the window ended by itself");
        }

        fn size(&self) -> (u32, u32) {
            Fitted::largest(Some(self.room))
        }

        fn planned(&self) -> (Plan, Fitted) {
            let size = self.size();
            let fitted = Fitted::new((size.0 as f32, size.1 as f32));
            let now = Instant::now();
            (plan(&self.page, &self.faces, fitted.board, now), fitted)
        }

        fn corner(&self) -> (f64, f64) {
            let size = self.size();
            let half = |room: u32, side: u32| f64::from((room - side) / 2);
            (half(self.room.0, size.0), half(self.room.1, size.1))
        }

        fn points(&mut self, to: (f64, f64)) {
            self.pointer = to;
            self.server.pointer_to(to.0, to.1);
        }

        fn is_under_the_arrow(&self, x: u32, y: u32) -> bool {
            let (before, after) = ARROW;
            let near = |at: u32, hand: f64| (hand - before..hand + after).contains(&f64::from(at));
            near(x, self.pointer.0) && near(y, self.pointer.1)
        }

        fn reads(&mut self, what: &str) {
            let (plan, fitted) = self.planned();
            let size = self.size();
            let mut painter = Painter::new(Rc::clone(&self.faces), self.colours);
            painter.paint(plan, fitted, size, 1.0).unwrap();
            let wanted = painter.pixmap().unwrap();
            let corner = self.corner();
            let (left, top) = (corner.0 as u32, corner.1 as u32);
            until(what, || {
                self.goes_on();
                assert_eq!(self.canvas.draw(&mut self.server, CORNER), Ok(None));
                let seen = self.canvas.pixels().unwrap();
                let same = (0..size.1).all(|y| {
                    (0..size.0).all(|x| {
                        let (over, down) = (left + x, top + y);
                        let at = ((down * self.room.0 + over) * 4) as usize;
                        let wanted = wanted.pixel(x, y).unwrap();
                        let wanted = [wanted.red(), wanted.green(), wanted.blue()];
                        let near = |(one, other): (&u8, u8)| one.abs_diff(other) <= NEAR;
                        self.is_under_the_arrow(over, down)
                            || seen[at..at + 3].iter().zip(wanted).all(near)
                    })
                });
                same.then_some(())
            });
        }

        fn points_at(&mut self, on: On, by: (f32, f32)) {
            let (plan, fitted) = self.planned();
            let middle = plan.area(on).unwrap().middle();
            let corner = self.corner();
            self.points((
                corner.0 + f64::from((middle.0 + by.0) * fitted.zoom),
                corner.1 + f64::from((middle.1 + by.1) * fitted.zoom),
            ));
        }

        fn clicks(&mut self, on: On) {
            self.points_at(on, (0.0, 0.0));
            self.server.button(MOUSE, LEFT, true);
            self.server.button(MOUSE, LEFT, false);
        }

        fn presses(&mut self, key: u32) {
            self.server.key(key, true);
            self.server.key(key, false);
        }

        fn hears(&mut self, change: impl FnOnce(&mut Value)) {
            self.control.becomes(change);
            self.page.hears(self.control.state(), Instant::now());
        }

        fn asks(&mut self, wanted: &str) {
            let asked = until(wanted, || {
                self.goes_on();
                let asked = self.control.asked();
                (!asked.is_empty()).then_some(asked)
            });
            assert_eq!(asked, [wanted]);
        }

        fn applies(&mut self, drafted: On, wanted: &str) {
            self.page.press(drafted, Instant::now());
            self.clicks(On::Apply);
            self.asks(wanted);
        }

        fn is_seen_over_back(&mut self, what: &str) {
            self.points_at(On::Back, (0.0, 0.0));
            self.page.under = Some(On::Back);
            self.reads(what);
        }

        fn ends(self) {
            let Self {
                mut server, runs, ..
            } = self;
            until("the end", || {
                server.dispatch().unwrap();
                server.flush().unwrap();
                runs.is_finished().then_some(())
            });
            assert_eq!(runs.join().unwrap(), Ok(()));
        }

        fn tries(&mut self, number: u64) {
            let left = number * 1_000;
            self.hears(|state| {
                state["monitors"][0]["settings"] =
                    json!([{"setting": "turned", "value": "upside-down", "from": "trial"}]);
                state["trial"] =
                    json!({"number": number, "left_ms": left, "clock": 1, "stands": true});
            });
            self.reads("the question");
        }
    }

    #[test]
    fn a_click_asks_for_a_change_and_the_question_can_be_answered_both_ways() {
        let mut stage = Stage::new();
        stage.clicks(On::Turn(Turn::UpsideDown));
        stage.points(AWAY);
        stage.page.press(On::Turn(Turn::UpsideDown), Instant::now());
        stage.reads("the draft with its two buttons");
        assert_eq!(stage.control.asked(), Vec::<String>::new());
        stage.clicks(On::Discard);
        stage.points(AWAY);
        stage.page.press(On::Discard, Instant::now());
        stage.reads("the screens as they are");
        let turned = On::Turn(Turn::UpsideDown);
        stage.clicks(turned);
        stage.applies(turned, "change none\nmonitor 3 turned upside-down\napply");
        stage.points(AWAY);
        stage.tries(7);
        stage.presses(ENTER);
        stage.asks("revert 7");
        stage.presses(ESCAPE);
        stage.asks("revert 7");
        stage.presses(TAB);
        stage.page.focus = Some(On::Keep);
        stage.reads("the focus on the other answer");
        stage.presses(ENTER);
        stage.asks("keep 7");
        stage.tries(8);
        stage.clicks(On::Keep);
        stage.asks("keep 8");
    }

    #[test]
    fn a_click_does_not_answer_a_question_that_came_after_the_press() {
        let mut stage = Stage::new();
        stage.tries(8);
        stage.points_at(On::Keep, (0.0, 0.0));
        stage.server.button(MOUSE, LEFT, true);
        stage.is_seen_over_back("the press was heard");
        stage.points_at(On::Keep, (0.0, 0.0));
        stage.page.under = Some(On::Keep);
        stage.reads("the pointer is on Keep again");
        stage.tries(9);
        stage.server.button(MOUSE, LEFT, false);
        stage.is_seen_over_back("the release was heard");
        stage.presses(ESCAPE);
        stage.asks("revert 9");
    }

    #[test]
    fn the_keyboard_alone_makes_a_screen_the_main_one() {
        let mut stage = Stage::new();
        stage.hears(|state| state["main"] = json!({"id": 3, "chosen": false}));
        stage.reads("the screen that stands in");
        stage.presses(UP);
        stage.page.focus = Some(On::Main);
        stage.reads("the focus on the last button");
        stage.presses(ENTER);
        stage.page.press(On::Main, Instant::now());
        stage.presses(ESCAPE);
        stage.presses(UP);
        stage.page.focus = Some(On::Apply);
        stage.reads("the focus on Apply");
        stage.presses(ENTER);
        stage.asks("change none\nmonitor 3 main yes\napply");
        stage.hears(|state| {
            state["main"] = json!({"id": 3, "chosen": true});
            state["monitors"][0]["settings"] =
                json!([{"setting": "main", "value": "yes", "from": "trial"}]);
            state["trial"] = json!({"number": 7, "left_ms": 9_000, "clock": 1, "stands": true});
        });
        stage.page.focus = Some(On::Back);
        stage.reads("the question about the main screen");
        stage.presses(TAB);
        stage.presses(ENTER);
        stage.asks("keep 7");
    }

    #[test]
    fn the_window_changes_its_colours_when_the_theme_is_saved() {
        let mut stage = Stage::new();
        let config = stage.control.path.with_extension("config");
        fs::create_dir_all(config.join("bach")).unwrap();
        fs::write(config.join("bach/theme.kdl"), "version 1\nmode light\n").unwrap();
        stage.colours = BUILT_IN.light;
        stage.reads("the light colours");
        fs::remove_dir_all(&config).unwrap();
        stage.colours = BUILT_IN.dark;
        stage.reads("the usual colours again");
    }

    #[test]
    fn a_click_picks_the_mode_and_saves_it_also_without_bach() {
        let mut stage = Stage::on(ROOM, false);
        stage.page.is_lost("lost-no-session");
        stage.reads("a session without Bach's socket");
        let config = stage.control.path.with_extension("config");
        stage.clicks(On::Tab(Tab::Colours));
        stage.page.press(On::Tab(Tab::Colours), Instant::now());
        stage.page.under = Some(On::Tab(Tab::Colours));
        stage.page.worn = Worn {
            themes: Followed::named(|name| {
                (name == "XDG_CONFIG_HOME").then(|| config.clone().into_os_string())
            })
            .offers(),
            name: "aurora".to_owned(),
            mode: Shade::Dark,
        };
        stage.reads("the page of the colours");
        stage.clicks(On::Mode(Shade::Light));
        stage.page.under = Some(On::Mode(Shade::Light));
        stage.page.worn.mode = Shade::Light;
        stage.page.saved = Some(Ok("theme.kdl"));
        stage.colours = BUILT_IN.light;
        stage.reads("the light mode");
        let saved = fs::read_to_string(config.join("bach/theme.kdl")).unwrap();
        assert_eq!(saved, "version 1\ntheme \"aurora\"\nmode light\n");
        fs::remove_dir_all(&config).unwrap();
    }

    #[test]
    fn a_click_on_the_power_page_changes_one_value_in_its_file() {
        let mut stage = Stage::new();
        let config = stage.control.path.with_extension("config");
        let saved = |file: &str| fs::read_to_string(config.join("bach").join(file)).unwrap();
        let told = Command::new(format!("{PROGRAMS}/bach-power")).output();
        let told = String::from_utf8(told.unwrap().stdout).unwrap();
        stage.clicks(On::Tab(Tab::Power));
        stage.page.press(On::Tab(Tab::Power), Instant::now());
        stage.page.under = Some(On::Tab(Tab::Power));
        stage.page.power.works = works(&told);
        stage.reads("the page of the power");
        let actions = On::Opens(List::Power(&BUTTON));
        stage.clicks(actions);
        stage.page.press(actions, Instant::now());
        stage.points_at(On::Row(0), (0.0, 0.0));
        stage.page.under = Some(On::Row(0));
        stage.reads("what the button can do");
        stage.clicks(On::Row(0));
        stage.page.shuts();
        stage.points(AWAY);
        stage.page.under = None;
        stage.page.power.set.insert(BUTTON.name, "ask".to_owned());
        stage.page.saved = Some(Ok("config.kdl"));
        stage.reads("the choice, and where it is saved");
        assert_eq!(saved("config.kdl"), "version 1\npower-button ask\n");
        stage.clicks(On::Manage(false));
        stage.page.under = Some(On::Manage(false));
        stage.page.power.set.insert("manage", "no".to_owned());
        stage.page.saved = Some(Ok("power.kdl"));
        stage.reads("Bach does not save power");
        assert_eq!(saved("power.kdl"), "version 1\nmanage no\n");
        fs::remove_dir_all(&config).unwrap();
    }

    #[test]
    fn the_tablet_page_turns_the_tablet_and_says_that_the_picker_is_missing() {
        let mut stage = Stage::new();
        stage.clicks(On::Tab(Tab::Tablet));
        stage.page.press(On::Tab(Tab::Tablet), Instant::now());
        stage.page.under = Some(On::Tab(Tab::Tablet));
        stage.reads("a Bach that tells nothing about tablets");
        stage.hears(|state| {
            let tablet =
                json!({"name": "Wacom Intuos S Pen", "width_um": 152_000, "height_um": 95_000});
            state["tablets"] = json!({"all": [tablet], "area": null, "kept": true});
        });
        stage.reads("the tablet");
        stage.clicks(On::Rotate(Turn::Right));
        stage.page.under = Some(On::Rotate(Turn::Right));
        stage.asks("tablet turned right\ntablet keep");
        stage.hears(|state| state["tablets"]["turned"] = json!("right"));
        stage.reads("the tablet stands on its side");
        stage.clicks(On::Select);
        stage.page.under = Some(On::Select);
        let why = std::io::Error::from_raw_os_error(2);
        stage.page.trouble = Some(format!("bach-tablet: {why}"));
        stage.reads("the picker is not there");
    }

    #[test]
    fn a_size_is_chosen_from_the_list() {
        let mut stage = Stage::new();
        stage.clicks(On::Opens(List::Sizes));
        stage.page.press(On::Opens(List::Sizes), Instant::now());
        stage.points_at(On::Row(0), (0.0, 0.0));
        stage.page.under = Some(On::Row(0));
        stage.reads("the open list");
        stage.clicks(On::Row(1));
        let wanted = "change none\nmonitor 3 mode 1280x720@60\napply";
        stage.applies(On::Row(1), wanted);
    }

    #[test]
    fn a_screen_is_dragged_to_another_place() {
        let mut stage = Stage::new();
        stage.points_at(On::Screen(5), (0.0, 0.0));
        stage.server.button(MOUSE, LEFT, true);
        for step in 1..=10_u8 {
            stage.points_at(On::Screen(5), (-80.0 * f32::from(step), 0.0));
            stage.goes_on();
        }
        stage.server.button(MOUSE, LEFT, false);
        stage.page.press(On::Screen(5), Instant::now());
        let wanted =
            "change none\nmonitor 3 position x=1920 y=0\nmonitor 5 position x=0 y=0\napply";
        stage.applies(On::Move(Way::Left), wanted);
    }

    #[test]
    fn a_profile_is_picked_and_a_new_one_gets_a_name() {
        let mut stage = Stage::new();
        let profiles = |in_use: Value| {
            let names = ["DEL-S3221QS-ABC1", "DEL-P2414H-42XY"];
            json!({"in_use": in_use, "automatic": false, "all": [
                {"name": "Desk", "from": "saved", "fits": true, "monitors": names}
            ]})
        };
        let opens = |stage: &mut Stage, row: usize| {
            stage.clicks(On::Opens(List::Profiles));
            stage.page.press(On::Opens(List::Profiles), Instant::now());
            stage.clicks(On::Row(row));
            stage.points(AWAY);
        };
        stage.hears(|state| state["profiles"] = profiles(Value::Null));
        stage.reads("the field of the profiles");
        opens(&mut stage, 0);
        stage.asks("profile use none \"Desk\"");
        stage.page.shuts();
        stage.hears(|state| {
            state["profiles"] = profiles(json!("Desk"));
            state["trial"] = json!({
                "number": 7, "left_ms": 9_000, "clock": 1, "stands": true,
                "switches": {"from": null}
            });
        });
        stage.reads("the question about another profile");
        stage.clicks(On::Keep);
        stage.asks("keep 7");
        stage.points(AWAY);
        stage.hears(|state| state["trial"] = Value::Null);
        stage.reads("the profile in use");
        opens(&mut stage, 2);
        let now = Instant::now();
        stage.page.press(On::Row(2), now);
        for (code, letter) in LETTERS {
            stage.presses(code);
            stage.page.key(Key::Typed(letter), &[], now);
        }
        for _ in 0..2 {
            stage.presses(BACKSPACE);
            stage.page.key(Key::Rub, &[], now);
        }
        stage.reads("the name as it was typed");
        let taken = "There is one already.";
        stage.control.kept.0.lock().unwrap().refuses = Some(taken);
        stage.presses(ENTER);
        stage.asks("profile save \"ow\"");
        stage.page.press(On::Yes, now);
        stage
            .page
            .is_answered(Some(Refused::new("taken", taken)), now);
        stage.reads("why the name was refused");
        stage.hears(|state| state["profiles"] = profiles(Value::Null));
        stage.reads("the question is gone with the profile");
    }

    #[test]
    fn the_window_is_smaller_on_a_small_screen() {
        Stage::on((800, 600), true).reads("a small screen");
    }

    #[test]
    fn the_window_says_that_bach_is_not_there_and_goes_on_when_it_is_back() {
        let mut stage = Stage::on(ROOM, false);
        stage.page.is_lost("lost-no-session");
        stage.reads("a session without Bach's socket");
        let mut stage = Stage::new();
        stage.control.hangs_up();
        stage.page.is_lost("lost-silent");
        stage.reads("Bach hung up");
        stage.hears(|state| state["monitors"][1]["shows"]["scale_percent"] = json!(125));
        stage.reads("Bach is back");
    }

    #[test]
    fn the_program_ends_when_its_window_is_asked_to_close() {
        let mut stage = Stage::new();
        for (key, down) in [(SUPER, true), (SHIFT, true), (KEY_Q, true)] {
            stage.server.key(key, down);
        }
        stage.ends();
    }

    #[test]
    fn its_close_button_ends_the_program_whatever_the_window_shows() {
        let mut stage = Stage::new();
        stage.clicks(On::Close);
        stage.ends();
        let mut stage = Stage::new();
        stage.tries(7);
        stage.clicks(On::Close);
        stage.ends();
        let mut stage = Stage::on(ROOM, false);
        stage.page.is_lost("lost-no-session");
        stage.reads("a session without Bach's socket");
        stage.clicks(On::Close);
        stage.ends();
    }
}
