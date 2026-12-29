#[cfg(test)]
mod bach {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    use std::fs::File;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::Shutdown;
    use std::os::fd::AsFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use bach_config::autoname::Autoname;
    use bach_core::{Monitor, Server};
    use bach_model::{DeviceId, PlaceId, Point, Size, Spot};
    use bach_wm::reload::Source;
    use bach_wm::{Beside, autoname, config, naming, talk, watch};
    use bach_wm_model::keys::{BUTTON_LEFT, BUTTON_RIGHT, RESIZE_STEP};
    use bach_wm_model::{Motion, Settings, Toast};
    use wayland_client::protocol::wl_buffer::WlBuffer;
    use wayland_client::protocol::wl_compositor::WlCompositor;
    use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::protocol::wl_seat::WlSeat;
    use wayland_client::protocol::wl_shm::{Format, WlShm};
    use wayland_client::protocol::wl_shm_pool::WlShmPool;
    use wayland_client::protocol::wl_surface::WlSurface;
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, event_created_child,
    };
    use wayland_protocols::ext::workspace::v1::client::{
        ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1,
        ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
        ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
    };
    use wayland_protocols::xdg::shell::client::xdg_surface::{self, XdgSurface};
    use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, XdgToplevel};
    use wayland_protocols::xdg::shell::client::xdg_wm_base::{self, XdgWmBase};
    use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
        Layer, ZwlrLayerShellV1,
    };
    use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
        self, Anchor, ZwlrLayerSurfaceV1,
    };

    const SCREEN: Spot = Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 1920,
            height: 1080,
        },
    };
    const BESIDE: Spot = Spot {
        place: PlaceId(2),
        at: Point { x: 1920, y: 0 },
        size: Size {
            width: 1280,
            height: 720,
        },
    };
    const FAR: Spot = Spot {
        place: PlaceId(3),
        at: Point { x: 3200, y: 0 },
        size: Size {
            width: 1600,
            height: 900,
        },
    };
    const HAND: DeviceId = DeviceId(0);
    const SUPER: u32 = 125;
    const KEY_2: u32 = 3;
    const KEY_A: u32 = 30;
    const KEY_BACKSPACE: u32 = 14;
    const KEY_ESCAPE: u32 = 1;
    const KEY_E: u32 = 18;
    const KEY_F: u32 = 33;
    const KEY_G: u32 = 34;
    const KEY_M: u32 = 50;
    const KEY_R: u32 = 19;
    const KEY_U: u32 = 22;
    const KEY_W: u32 = 17;
    const SHIFT: u32 = 42;
    const KEY_K: u32 = 37;
    const KEY_LEFT: u32 = 105;
    const KEY_O: u32 = 24;
    const KEY_SLASH: u32 = 53;
    const KEY_UP: u32 = 103;
    const KEY_RIGHT: u32 = 106;
    const KEY_RETURN: u32 = 28;
    const WAIT: Duration = Duration::from_secs(10);
    const FOR_A_BUSY_MACHINE: Duration = Duration::from_secs(5);
    const SET_DEFAULT: &[u8] = &((8_u32 << 16) | 1).to_ne_bytes();
    const SECOND_VIEW: &[u8] = &(-432_i32).to_ne_bytes();
    const ROUNDS: Duration = Duration::from_millis(500);

    enum Touched {
        Key(u32, bool),
        Pointer(f64, f64),
        LeftButton(bool),
        RightButton(bool),
        SwipeBegins(u32),
        Swipes(f64, f64),
        SwipeEnds,
        MainScreen(PlaceId),
        Count(SyncSender<[usize; 2]>),
    }

    #[derive(Default)]
    struct Meanwhile {
        keys: Vec<(u32, bool)>,
        times: Arc<AtomicU32>,
        holds: Option<Hold>,
    }

    struct Hold {
        from: &'static [u8],
        tells: SyncSender<()>,
        on: Arc<AtomicBool>,
        one_goes: Arc<AtomicBool>,
    }

    struct Bach {
        stop: Arc<AtomicBool>,
        apps: Sender<UnixStream>,
        plugs: Sender<Vec<(Spot, &'static str)>>,
        hands: Sender<Touched>,
        managers: Sender<UnixStream>,
        thread: Option<JoinHandle<()>>,
        wm: Option<(UnixStream, JoinHandle<Result<(), String>>)>,
    }

    fn followed(path: &Path, terminal: Vec<String>) -> Source {
        let (_, _, source) = Source::begin(Some(path.to_path_buf()), None, terminal);
        source.unwrap()
    }

    fn manages(
        settings: Settings,
        beside: Beside,
    ) -> (UnixStream, (UnixStream, JoinHandle<Result<(), String>>)) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let line = theirs.try_clone().unwrap();
        let wm = std::thread::spawn(move || {
            let connection = Connection::from_socket(theirs).map_err(|e| e.to_string())?;
            bach_wm::serve(&connection, settings, beside)
        });
        (ours, (line, wm))
    }

    impl Bach {
        fn start() -> Bach {
            Bach::with(Settings::i3(vec!["true".to_string()]))
        }

        fn with(settings: Settings) -> Bach {
            Bach::whole(settings, Beside::default(), None)
        }

        fn knowing(settings: Settings, state: Option<PathBuf>) -> Bach {
            let beside = Beside {
                state,
                ..Beside::default()
            };
            Bach::whole(settings, beside, None)
        }

        fn reading(settings: Settings, source: Source, meanwhile: Option<Meanwhile>) -> Bach {
            let beside = Beside {
                source: Some(source),
                ..Beside::default()
            };
            Bach::whole(settings, beside, meanwhile)
        }

        fn whole(settings: Settings, beside: Beside, meanwhile: Option<Meanwhile>) -> Bach {
            let stop = Arc::new(AtomicBool::new(false));
            let (apps, heard) = mpsc::channel();
            let (plugs, plugged) = mpsc::channel();
            let (hands, touched) = mpsc::channel();
            let (managers, hired) = mpsc::channel();
            let (ours, wm) = manages(settings, beside);
            let flag = Arc::clone(&stop);
            let thread = std::thread::spawn(move || {
                serve(&flag, ours, &heard, &plugged, &touched, &hired, meanwhile);
            });
            Bach {
                stop,
                apps,
                plugs,
                hands,
                managers,
                thread: Some(thread),
                wm: Some(wm),
            }
        }

        fn starts_another(&mut self, settings: Settings, beside: Beside) {
            if let Some((line, wm)) = self.wm.take() {
                line.shutdown(Shutdown::Both).unwrap();
                assert!(wm.join().unwrap().is_err());
            }
            let (ours, wm) = manages(settings, beside);
            self.wm = Some(wm);
            self.managers.send(ours).unwrap();
        }

        fn app(&self) -> App {
            let (ours, theirs) = UnixStream::pair().unwrap();
            self.apps.send(ours).unwrap();
            App::connect(theirs)
        }

        fn bar(&self, high: u32) -> Bar {
            let (ours, theirs) = UnixStream::pair().unwrap();
            self.apps.send(ours).unwrap();
            Bar::connect(theirs, high)
        }

        fn plug(&self, screens: &[(Spot, &'static str)]) {
            self.plugs.send(screens.to_vec()).unwrap();
        }

        fn names_the_main_screen(&self, place: PlaceId) {
            self.hands.send(Touched::MainScreen(place)).unwrap();
            std::thread::sleep(ROUNDS);
        }

        fn press(&self, keys: &[(u32, bool)]) {
            for (code, down) in keys {
                self.hands.send(Touched::Key(*code, *down)).unwrap();
            }
        }

        fn point(&self, x: f64, y: f64) {
            self.hands.send(Touched::Pointer(x, y)).unwrap();
        }

        fn left_button(&self, down: bool) {
            self.hands.send(Touched::LeftButton(down)).unwrap();
        }

        fn right_button(&self, down: bool) {
            self.hands.send(Touched::RightButton(down)).unwrap();
        }

        fn swipe(&self, fingers: u32, (across, down): (f64, f64)) {
            self.hands.send(Touched::SwipeBegins(fingers)).unwrap();
            for _ in 0..10 {
                let part = Touched::Swipes(across / 10.0, down / 10.0);
                self.hands.send(part).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            self.hands.send(Touched::SwipeEnds).unwrap();
        }

        fn is_heard_by(&self, app: &mut App) -> bool {
            app.window.heard.clear();
            let until = Instant::now() + WAIT;
            while Instant::now() < until {
                self.press(&[(KEY_U, true), (KEY_U, false)]);
                std::thread::sleep(Duration::from_millis(20));
                app.queue.roundtrip(&mut app.window).unwrap();
                if app.window.heard.contains(&KEY_U) {
                    return true;
                }
            }
            false
        }

        fn pictures(&self) -> [usize; 2] {
            let (told, hears) = mpsc::sync_channel(1);
            self.hands.send(Touched::Count(told)).unwrap();
            hears.recv_timeout(WAIT).unwrap()
        }

        fn comes_to_show(&self, wanted: [usize; 2]) {
            let until = Instant::now() + WAIT;
            while self.pictures() != wanted {
                assert!(Instant::now() < until, "{:?} {wanted:?}", self.pictures());
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn is_not_heard_by(&self, app: &mut App) -> bool {
            app.queue.roundtrip(&mut app.window).unwrap();
            app.window.heard.clear();
            self.press(&[(KEY_U, true), (KEY_U, false)]);
            std::thread::sleep(ROUNDS);
            app.queue.roundtrip(&mut app.window).unwrap();
            !app.window.heard.contains(&KEY_U)
        }

        fn press_with_super(&self, code: u32) {
            self.press(&with_super(code));
        }

        fn wm_still_runs(&self) -> bool {
            self.wm.as_ref().is_some_and(|(_, wm)| !wm.is_finished())
        }
    }

    impl Drop for Bach {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            if let Some((_, wm)) = self.wm.take() {
                let _ = wm.join();
            }
        }
    }

    fn with_super(code: u32) -> [(u32, bool); 4] {
        [(SUPER, true), (code, true), (code, false), (SUPER, false)]
    }

    fn serve(
        stop: &AtomicBool,
        manager: UnixStream,
        apps: &Receiver<UnixStream>,
        plugged: &Receiver<Vec<(Spot, &'static str)>>,
        touched: &Receiver<Touched>,
        hired: &Receiver<UnixStream>,
        meanwhile: Option<Meanwhile>,
    ) {
        let mut server = Server::new().unwrap();
        let (mut relay, manager) = match meanwhile {
            Some(meanwhile) => {
                let (relay, manager) = Relay::between(manager, meanwhile);
                (Some(relay), manager)
            }
            None => (None, manager),
        };
        let began = Instant::now();
        server.screens(&[SCREEN]);
        server.gives_rounds_more_time(FOR_A_BUSY_MACHINE);
        server.welcome_window_manager(manager).unwrap();
        while !stop.load(Ordering::Relaxed) {
            while let Ok(app) = apps.try_recv() {
                server.welcome(app).unwrap();
            }
            while let Ok(screens) = plugged.try_recv() {
                let monitors: Vec<Monitor> = screens
                    .iter()
                    .map(|(spot, own)| Monitor {
                        place: spot.place.0,
                        own: (*own).to_string(),
                        given: (*own == "Dell").then(|| "big".to_string()),
                    })
                    .collect();
                let spots: Vec<Spot> = screens.iter().map(|(spot, _)| *spot).collect();
                server.monitors(&monitors, &[]);
                server.screens(&spots);
                server.screens_settled();
            }
            let now = u64::try_from(began.elapsed().as_millis()).unwrap();
            while let Ok(one) = touched.try_recv() {
                match one {
                    Touched::Key(code, down) => server.key(code, down),
                    Touched::Pointer(x, y) => server.pointer_to(x, y),
                    Touched::SwipeBegins(fingers) => server.swipe_began(HAND, fingers, now),
                    Touched::Swipes(dx, dy) => server.swipe_moved(HAND, (dx, dy), now),
                    Touched::SwipeEnds => server.swipe_ended(HAND, false, now),
                    Touched::LeftButton(down) => server.button(HAND, BUTTON_LEFT, down),
                    Touched::RightButton(down) => server.button(HAND, BUTTON_RIGHT, down),
                    Touched::MainScreen(place) => server.wants_main(&[place]),
                    Touched::Count(told) => {
                        let seen = [SCREEN, BESIDE].map(|spot| server.shown_beside(spot).0.len());
                        told.send(seen).unwrap();
                    }
                }
            }
            if let Some(relay) = &mut relay {
                relay.pass();
            }
            let next = hired.try_recv();
            let _ = server.dispatch();
            if let Ok(manager) = next {
                server.welcome_window_manager(manager).unwrap();
            }
            for (code, down) in relay.iter().flat_map(Relay::keys) {
                server.key(*code, *down);
            }
            server.tick();
            let _ = server.flush();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    struct Relay {
        wm: UnixStream,
        bach: UnixStream,
        waits: VecDeque<u8>,
        holding: bool,
        meanwhile: Meanwhile,
    }

    impl Relay {
        const AT_ONCE: usize = 1024;

        fn between(wm: UnixStream, meanwhile: Meanwhile) -> (Relay, UnixStream) {
            let (bach, far) = UnixStream::pair().unwrap();
            wm.set_nonblocking(true).unwrap();
            bach.set_nonblocking(true).unwrap();
            let relay = Relay {
                wm,
                bach,
                waits: VecDeque::new(),
                holding: false,
                meanwhile,
            };
            (relay, far)
        }

        fn keys(&self) -> &[(u32, bool)] {
            let left = |times: u32| times.checked_sub(1);
            let times = &self.meanwhile.times;
            let presses = !self.waits.is_empty()
                && times
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, left)
                    .is_ok();
            if presses { &self.meanwhile.keys } else { &[] }
        }

        fn passes(&mut self) -> usize {
            let waits = self.waits.make_contiguous();
            let hold = self.meanwhile.holds.as_ref();
            let hold = hold.filter(|hold| hold.on.load(Ordering::Relaxed));
            let held = hold.and_then(|hold| {
                let parts = waits.windows(hold.from.len()).enumerate();
                let mut found = parts.filter(|(_, part)| *part == hold.from);
                let first = found.next();
                let goes = first.is_some() && hold.one_goes.swap(false, Ordering::Relaxed);
                self.holding &= !goes;
                let at = if goes { found.next() } else { first };
                if at.is_some() && !self.holding {
                    hold.tells.try_send(()).unwrap();
                }
                at.map(|(at, _)| at)
            });
            self.holding = held.is_some();
            held.unwrap_or(waits.len()).min(Relay::AT_ONCE)
        }

        fn pass(&mut self) {
            let mut bytes = [0; 4096];
            loop {
                match self.wm.read(&mut bytes) {
                    Ok(0) => {
                        self.waits.clear();
                        let _ = self.bach.shutdown(Shutdown::Both);
                        return;
                    }
                    Ok(count) => self.waits.extend(&bytes[..count]),
                    Err(_) => break,
                }
            }
            let some = self.passes();
            let part: Vec<u8> = self.waits.drain(..some).collect();
            self.bach.write_all(&part).unwrap();
            while let Ok(count @ 1..) = self.bach.read(&mut bytes) {
                let _ = self.wm.write_all(&bytes[..count]);
            }
        }
    }

    #[derive(Default)]
    struct Window {
        compositor: Option<WlCompositor>,
        base: Option<XdgWmBase>,
        shell: Option<ZwlrLayerShellV1>,
        shm: Option<WlShm>,
        across: Option<u32>,
        proposed: (i32, i32),
        sizes: BTreeMap<u32, BTreeSet<(i32, i32)>>,
        configured: u32,
        heard: Vec<u32>,
        closed: bool,
        spares: BTreeSet<u32>,
    }

    struct App {
        connection: Connection,
        queue: EventQueue<Window>,
        window: Window,
        surface: WlSurface,
        toplevel: XdgToplevel,
    }

    struct Bar {
        across: u32,
        _connection: Connection,
        _queue: EventQueue<Window>,
    }

    impl Bar {
        fn connect(socket: UnixStream, high: u32) -> Bar {
            let connection = Connection::from_socket(socket).unwrap();
            let mut queue = connection.new_event_queue();
            let handle = queue.handle();
            connection.display().get_registry(&handle, ());
            let mut window = Window::default();
            queue.roundtrip(&mut window).unwrap();
            let surface = window
                .compositor
                .clone()
                .unwrap()
                .create_surface(&handle, ());
            let bar = window.shell.clone().unwrap().get_layer_surface(
                &surface,
                None,
                Layer::Top,
                "bach-wm-test".to_string(),
                &handle,
                (),
            );
            bar.set_size(0, high);
            bar.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
            bar.set_exclusive_zone(i32::try_from(high).unwrap());
            surface.commit();
            while window.across.is_none() {
                queue.blocking_dispatch(&mut window).unwrap();
            }
            let across = window.across.unwrap();
            let file = tempfile();
            file.set_len(u64::from(across * high * 4)).unwrap();
            let int = |length: u32| i32::try_from(length).unwrap();
            let shm = window.shm.clone().unwrap();
            let pool = shm.create_pool(file.as_fd(), int(across * high * 4), &handle, ());
            let (width, height, stride) = (int(across), int(high), int(across * 4));
            let format = Format::Xrgb8888;
            let picture = pool.create_buffer(0, width, height, stride, format, &handle, ());
            surface.attach(Some(&picture), 0, 0);
            surface.commit();
            queue.roundtrip(&mut window).unwrap();
            Bar {
                across,
                _connection: connection,
                _queue: queue,
            }
        }
    }

    fn tempfile() -> File {
        let id = format!("{:?}", std::thread::current().id());
        let path = std::env::temp_dir().join(format!("bach-wm-bar-{}-{id}", std::process::id()));
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file
    }

    impl App {
        fn connect(socket: UnixStream) -> App {
            let connection = Connection::from_socket(socket).unwrap();
            let mut queue = connection.new_event_queue();
            let handle = queue.handle();
            connection.display().get_registry(&handle, ());
            let mut window = Window::default();
            queue.roundtrip(&mut window).unwrap();
            let compositor = window.compositor.clone().unwrap();
            let base = window.base.clone().unwrap();
            let surface = compositor.create_surface(&handle, ());
            let xdg = base.get_xdg_surface(&surface, &handle, ());
            let toplevel = xdg.get_toplevel(&handle, ());
            toplevel.set_app_id("bach-wm-test".to_string());
            surface.commit();
            connection.flush().unwrap();
            App {
                connection,
                queue,
                window,
                surface,
                toplevel,
            }
        }

        fn sizes_of(&self, toplevel: &XdgToplevel) -> BTreeSet<(i32, i32)> {
            let top = toplevel.id().protocol_id();
            self.window.sizes.get(&top).cloned().unwrap_or_default()
        }

        fn opens_a_dialog(&mut self) -> XdgToplevel {
            let handle = self.queue.handle();
            let compositor = self.window.compositor.clone().unwrap();
            let base = self.window.base.clone().unwrap();
            let surface = compositor.create_surface(&handle, ());
            let xdg = base.get_xdg_surface(&surface, &handle, ());
            let dialog = xdg.get_toplevel(&handle, ());
            self.queue.roundtrip(&mut self.window).unwrap();
            std::thread::sleep(ROUNDS);
            dialog.set_parent(Some(&self.toplevel));
            surface.commit();
            self.queue.roundtrip(&mut self.window).unwrap();
            dialog
        }

        fn draw(&mut self) {
            assert!(self.until(|window| window.configured > 0));
            let handle = self.queue.handle();
            let file = tempfile();
            file.set_len(64 * 64 * 4).unwrap();
            let shm = self.window.shm.clone().unwrap();
            let pool = shm.create_pool(file.as_fd(), 64 * 64 * 4, &handle, ());
            let picture = pool.create_buffer(0, 64, 64, 64 * 4, Format::Xrgb8888, &handle, ());
            self.surface.attach(Some(&picture), 0, 0);
            self.surface.commit();
            self.queue.roundtrip(&mut self.window).unwrap();
        }

        fn titled(&self, title: &str) {
            self.toplevel.set_title(title.to_string());
            self.connection.flush().unwrap();
        }

        fn told(&mut self, wanted: (i32, i32)) -> bool {
            self.until(|window| window.proposed == wanted)
        }

        fn until(&mut self, done: impl Fn(&Window) -> bool) -> bool {
            let until = Instant::now() + WAIT;
            while Instant::now() < until {
                if done(&self.window) {
                    return true;
                }
                self.connection.flush().unwrap();
                if let Some(guard) = self.queue.prepare_read() {
                    let _ = guard.read();
                }
                self.queue.dispatch_pending(&mut self.window).unwrap();
                std::thread::sleep(Duration::from_millis(5));
            }
            false
        }
    }

    impl Dispatch<WlRegistry, ()> for Window {
        fn event(
            window: &mut Self,
            registry: &WlRegistry,
            event: wl_registry::Event,
            (): &(),
            _: &Connection,
            handle: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name, interface, ..
            } = event
            {
                match interface.as_str() {
                    "wl_compositor" => {
                        window.compositor = Some(registry.bind(name, 4, handle, ()));
                    }
                    "xdg_wm_base" => window.base = Some(registry.bind(name, 1, handle, ())),
                    "ext_workspace_manager_v1" => {
                        registry.bind::<ExtWorkspaceManagerV1, _, _>(name, 1, handle, ());
                    }
                    "wl_shm" => window.shm = Some(registry.bind(name, 1, handle, ())),
                    "zwlr_layer_shell_v1" => {
                        window.shell = Some(registry.bind(name, 1, handle, ()));
                    }
                    "wl_seat" => {
                        let seat: WlSeat = registry.bind(name, 1, handle, ());
                        seat.get_keyboard(handle, ());
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<ExtWorkspaceManagerV1, ()> for Window {
        fn event(
            _: &mut Self,
            _: &ExtWorkspaceManagerV1,
            _: ext_workspace_manager_v1::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }

        event_created_child!(Window, ExtWorkspaceManagerV1, [
            ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
            ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
        ]);
    }

    impl Dispatch<ExtWorkspaceHandleV1, ()> for Window {
        fn event(
            window: &mut Self,
            workspace: &ExtWorkspaceHandleV1,
            event: ext_workspace_handle_v1::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            let id = workspace.id().protocol_id();
            match event {
                ext_workspace_handle_v1::Event::State { state }
                    if u32::from(state) & u32::from(ext_workspace_handle_v1::State::Hidden) > 0 =>
                {
                    window.spares.insert(id);
                }
                ext_workspace_handle_v1::Event::State { .. }
                | ext_workspace_handle_v1::Event::Removed => {
                    window.spares.remove(&id);
                }
                _ => {}
            }
        }
    }

    impl Dispatch<XdgWmBase, ()> for Window {
        fn event(
            _: &mut Self,
            base: &XdgWmBase,
            event: xdg_wm_base::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                base.pong(serial);
            }
        }
    }

    impl Dispatch<XdgSurface, ()> for Window {
        fn event(
            window: &mut Self,
            surface: &XdgSurface,
            event: xdg_surface::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                surface.ack_configure(serial);
                window.configured += 1;
            }
        }
    }

    impl Dispatch<WlKeyboard, ()> for Window {
        fn event(
            window: &mut Self,
            _: &WlKeyboard,
            event: wl_keyboard::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_keyboard::Event::Key { key, .. } = event {
                window.heard.push(key);
            }
        }
    }

    impl Dispatch<XdgToplevel, ()> for Window {
        fn event(
            window: &mut Self,
            toplevel: &XdgToplevel,
            event: xdg_toplevel::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                xdg_toplevel::Event::Configure { width, height, .. } => {
                    window.proposed = (width, height);
                    let top = toplevel.id().protocol_id();
                    let sizes = window.sizes.entry(top).or_default();
                    sizes.insert((width, height));
                }
                xdg_toplevel::Event::Close => window.closed = true,
                _ => {}
            }
        }
    }

    impl Dispatch<ZwlrLayerSurfaceV1, ()> for Window {
        fn event(
            window: &mut Self,
            bar: &ZwlrLayerSurfaceV1,
            event: zwlr_layer_surface_v1::Event,
            (): &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zwlr_layer_surface_v1::Event::Configure { serial, width, .. } = event {
                bar.ack_configure(serial);
                window.across = Some(width);
            }
        }
    }

    delegate_noop!(Window: ignore ExtWorkspaceGroupHandleV1);
    delegate_noop!(Window: ignore WlBuffer);
    delegate_noop!(Window: ignore WlCompositor);
    delegate_noop!(Window: ignore WlSeat);
    delegate_noop!(Window: ignore WlShm);
    delegate_noop!(Window: ignore WlShmPool);
    delegate_noop!(Window: ignore ZwlrLayerShellV1);
    delegate_noop!(Window: ignore WlSurface);

    #[test]
    fn a_window_fills_the_screen_inside_the_gaps_and_its_border_and_two_share_it() {
        let bach = Bach::start();
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        let mut second = bach.app();
        assert!(
            second.told((943, 1056)),
            "told {:?}",
            second.window.proposed
        );
        assert!(first.told((944, 1056)), "told {:?}", first.window.proposed);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_saved_settings_file_counts_at_once_and_a_broken_one_changes_nothing() {
        let folder = std::env::temp_dir().join(format!("bach-wm-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::reading(i3, source, None);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        std::fs::write(
            &path,
            "version 1\ngaps outer=20\nkeys {\n    bind \"Mod+h\" focus left\n}\n",
        )
        .unwrap();
        assert!(first.told((1876, 1036)), "told {:?}", first.window.proposed);
        std::fs::write(&path, "version 1\ngaps outer=900\n").unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let mut second = bach.app();
        assert!(
            second.told((933, 1036)),
            "told {:?}",
            second.window.proposed
        );
        std::fs::write(
            &path,
            "version 1\ngaps outer=10\nkeys {\n    unbind \"Mod+m\"\n    bind \"Mod+g\" maximize\n}\n",
        )
        .unwrap();
        assert!(
            second.told((943, 1056)),
            "told {:?}",
            second.window.proposed
        );
        bach.press_with_super(KEY_G);
        assert!(
            second.told((1896, 1056)),
            "told {:?}",
            second.window.proposed
        );
        bach.press_with_super(KEY_G);
        assert!(
            second.told((943, 1056)),
            "told {:?}",
            second.window.proposed
        );
        bach.press_with_super(KEY_M);
        bach.press_with_super(KEY_F);
        assert!(
            second.told((1920, 1080)),
            "told {:?}",
            second.window.proposed
        );
        bach.press_with_super(KEY_F);
        assert!(
            second.until(|window| window.proposed != (1920, 1080)),
            "still told the whole screen"
        );
        assert_eq!(second.window.proposed, (943, 1056));
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_key_that_both_files_bind_never_reaches_the_app_while_the_keys_change() {
        let folder = std::env::temp_dir().join(format!("bach-wm-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let meanwhile = Meanwhile {
            keys: with_super(KEY_U).to_vec(),
            times: Arc::new(AtomicU32::new(u32::MAX)),
            ..Meanwhile::default()
        };
        let bach = Bach::reading(i3, source, Some(meanwhile));
        let mut app = bach.app();
        app.draw();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        app.window.heard.clear();
        let text = format!("version 1\ngaps outer=20\n{}", many_keys());
        std::fs::write(&path, text).unwrap();
        assert!(app.told((1876, 1036)), "told {:?}", app.window.proposed);
        std::fs::write(&path, "version 1\ngaps outer=10\n").unwrap();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        app.queue.roundtrip(&mut app.window).unwrap();
        assert!(app.window.heard.contains(&SUPER));
        assert!(!app.window.heard.contains(&KEY_U));
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn many_keys() -> String {
        let mut text = String::new();
        for mode in 0..10 {
            text.push_str(&format!("mode \"m{mode}\" {{\n"));
            text.push_str("  bind \"Escape\" mode \"default\"\n");
            for key in 1..=20 {
                text.push_str(&format!("  bind \"Shift+F{key}\" workspace 1\n"));
            }
            text.push_str("}\n");
        }
        text
    }

    #[test]
    fn a_key_pressed_while_the_keys_change_does_what_it_does_in_its_mode() {
        let folder = std::env::temp_dir().join(format!("bach-wm-mode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let left = [(KEY_LEFT, true), (KEY_LEFT, false)];
        let times = Arc::new(AtomicU32::new(0));
        let meanwhile = Meanwhile {
            keys: left.to_vec(),
            times: Arc::clone(&times),
            ..Meanwhile::default()
        };
        let bach = Bach::reading(i3, source, Some(meanwhile));
        let _first = bach.app();
        let mut second = bach.app();
        assert!(second.told((943, 1056)));
        bach.press_with_super(KEY_R);
        bach.press(&left);
        assert!(second.until(|window| window.proposed != (943, 1056)));
        let before = second.window.proposed;
        times.store(1, Ordering::Relaxed);
        let text = format!(
            "version 1\nkeys {{\n  bind \"Left\" focus left\n}}\n{}",
            many_keys()
        );
        std::fs::write(&path, text).unwrap();
        assert!(second.until(|window| window.proposed != before));
        assert_eq!(times.load(Ordering::Relaxed), 0);
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_key_pressed_before_the_new_keys_count_still_does_what_it_did() {
        let folder = std::env::temp_dir().join(format!("bach-wm-still-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let times = Arc::new(AtomicU32::new(0));
        let meanwhile = Meanwhile {
            keys: with_super(KEY_M).to_vec(),
            times: Arc::clone(&times),
            ..Meanwhile::default()
        };
        let bach = Bach::reading(i3, source, Some(meanwhile));
        let _first = bach.app();
        let mut second = bach.app();
        assert!(second.told((943, 1056)));
        times.store(1, Ordering::Relaxed);
        let text = format!(
            "version 1\nkeys {{\n  bind \"Mod+m\" close\n}}\n{}",
            many_keys()
        );
        std::fs::write(&path, text).unwrap();
        assert!(second.told((1896, 1056)));
        second.queue.roundtrip(&mut second.window).unwrap();
        assert!(!second.window.closed);
        bach.press_with_super(KEY_M);
        assert!(second.until(|window| window.closed));
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_held_key_does_not_repeat_what_the_new_file_gave_it_until_it_is_pressed_again() {
        let folder = std::env::temp_dir().join(format!("bach-wm-hold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::reading(i3, source, None);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)));
        std::fs::write(
            &path,
            "version 1\ngaps outer=20\nkeys {\n  bind \"Mod+g\" focus left repeat=yes\n}\n",
        )
        .unwrap();
        assert!(app.told((1876, 1036)));
        bach.press(&[(SUPER, true), (KEY_G, true)]);
        std::fs::write(
            &path,
            "version 1\ngaps outer=10\nkeys {\n  bind \"Mod+g\" close repeat=yes\n}\n",
        )
        .unwrap();
        assert!(app.told((1896, 1056)));
        std::thread::sleep(Duration::from_secs(1));
        app.queue.roundtrip(&mut app.window).unwrap();
        assert!(!app.window.closed);
        bach.press(&[(KEY_G, false), (KEY_G, true), (KEY_G, false)]);
        assert!(app.until(|window| window.closed));
        bach.press(&[(SUPER, false)]);
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_dialog_is_never_tiled_not_even_until_its_app_says_whose_it_is() {
        let folder = std::env::temp_dir().join(format!("bach-wm-dialog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::whole(i3, beside, None);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        app.draw();
        app.window.sizes.clear();
        let dialog = app.opens_a_dialog();
        let until = Instant::now() + WAIT;
        let floats = || {
            let windows = asked(&socket, "windows --json").unwrap();
            let count = windows.matches("\"id\":").count();
            count == 2 && windows.matches("\"floating\":true").count() == 1
        };
        while !floats() {
            assert!(
                Instant::now() < until,
                "bach-wm never had a floating dialog"
            );
        }
        assert!(floats());
        app.queue.roundtrip(&mut app.window).unwrap();
        assert_eq!(app.sizes_of(&dialog), BTreeSet::from([(0, 0)]));
        let main = app.sizes_of(&app.toplevel);
        assert!(main.is_subset(&BTreeSet::from([(1896, 1056)])), "{main:?}");
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_rule_fits_the_app_of_a_window_that_opens_while_nothing_else_happens() {
        let text = "version 1\nrule {\n  match app-id=\"bach-wm-test\"\n  float yes\n  size width=600 height=400\n}\n";
        let file = bach_config::wm::read(text.as_bytes()).unwrap();
        let terminal = vec!["true".to_string()];
        let settings = config::settings(&file, text.as_bytes(), terminal).unwrap();
        let bach = Bach::with(settings);
        for _ in 0..2 {
            std::thread::sleep(ROUNDS);
            let mut app = bach.app();
            assert!(app.told((600, 400)), "told {:?}", app.window.proposed);
            let sizes = app.sizes_of(&app.toplevel);
            assert_eq!(sizes, BTreeSet::from([(0, 0), (600, 400)]));
        }
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_saved_rule_decides_how_and_where_the_next_window_opens() {
        let folder = std::env::temp_dir().join(format!("bach-wm-rule-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::reading(i3, source, None);
        bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        std::fs::write(
            &path,
            "version 1\ngaps outer=20\nrule {\n  match app-id=\"*wm-test\" window=main\n  float yes\n  size width=600 height=\"50%\"\n  monitor \"big\"\n}\n",
        )
        .unwrap();
        assert!(first.told((1876, 1036)), "told {:?}", first.window.proposed);
        let mut second = bach.app();
        assert!(second.told((600, 356)), "told {:?}", second.window.proposed);
        first.queue.roundtrip(&mut first.window).unwrap();
        assert_eq!(first.window.proposed, (1876, 1036));
        bach.press_with_super(KEY_F);
        assert!(
            second.told((1280, 720)),
            "told {:?}",
            second.window.proposed
        );
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_rule_gives_a_window_a_border_of_its_own_while_its_title_fits() {
        let folder = std::env::temp_dir().join(format!("bach-wm-look-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::reading(i3, source, None);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        app.titled("my secret");
        let saves = |border: u32| {
            let looks = format!("border width={border} focused=\"#ff0000\"\n  corners radius=0");
            let more = "shadow size=30\n  glow strength=80\n  opacity unfocused=80\n  dim unfocused=10\n  blur size=20";
            let rule = format!("rule {{\n  match title=\"*secret*\"\n  {looks}\n  {more}\n}}\n");
            std::fs::write(&path, format!("version 1\n{rule}")).unwrap();
        };
        saves(10);
        assert!(app.told((1880, 1040)), "told {:?}", app.window.proposed);
        app.titled("nothing to hide");
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        app.titled("another secret");
        assert!(app.told((1880, 1040)), "told {:?}", app.window.proposed);
        saves(20);
        assert!(app.told((1860, 1020)), "told {:?}", app.window.proposed);
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn asked(socket: &Path, line: &str) -> talk::Answer {
        asked_in_words(socket, &line.split(' ').collect::<Vec<_>>())
    }

    fn asked_in_words(socket: &Path, words: &[&str]) -> talk::Answer {
        let until = Instant::now() + WAIT;
        loop {
            let line = words.join(" ");
            let words = words.iter().map(ToString::to_string).collect();
            match talk::ask_within(WAIT, socket.to_path_buf(), words) {
                Ok(answer) => return answer,
                Err(why) => {
                    let nobody_yet = why.starts_with("no bach-wm is running here");
                    assert!(nobody_yet && Instant::now() < until, "{line}: {why}");
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }

    #[test]
    fn a_command_that_comes_at_a_restart_finds_the_windows_where_they_were() {
        let folder = std::env::temp_dir().join(format!("bach-wm-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let i3 = || Settings::i3(vec!["true".to_string()]);
        let beside = || Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let mut bach = Bach::whole(i3(), beside(), None);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        for size in [(1920, 1080), (1896, 1056)].repeat(5) {
            assert_eq!(asked(&socket, "mode default"), Ok(String::new()));
            bach.starts_another(i3(), beside());
            assert_eq!(asked(&socket, "fullscreen"), Ok(String::new()));
            assert!(app.told(size), "told {:?}", app.window.proposed);
        }
        drop(bach);
        assert!(!socket.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn programs_start_once_for_a_login_and_some_with_every_bach_wm() {
        let folder = std::env::temp_dir().join(format!("bach-wm-begins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let writes = |name: &str| {
            let script = "echo x >> \"$1\"";
            let file = folder.join(name).display().to_string();
            ["sh", "-c", script, "sh", &file].map(ToString::to_string)
        };
        let mut settings = Settings::i3(vec!["true".to_string()]);
        settings.autostart.push(writes("once").to_vec());
        settings.autostart_always.push(writes("always").to_vec());
        let written = |name: &str, wanted: &str| {
            let until = Instant::now() + WAIT;
            while std::fs::read_to_string(folder.join(name)).unwrap_or_default() != wanted {
                assert!(Instant::now() < until, "{name}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let mut bach = Bach::with(settings.clone());
        written("once", "x\n");
        written("always", "x\n");
        bach.starts_another(settings.clone(), Beside::default());
        written("always", "x\nx\n");
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        bach.starts_another(settings, Beside::default());
        written("always", "x\nx\nx\n");
        written("once", "x\n");
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_login_program_waits_until_bach_has_the_note_that_says_so() {
        let file = std::env::temp_dir().join(format!("bach-wm-noted-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut settings = Settings::i3(vec!["true".to_string()]);
        let program = ["sh", "-c", "echo x >> \"$1\"", "sh", file.to_str().unwrap()];
        settings
            .autostart
            .push(program.map(ToString::to_string).to_vec());
        let (tells, held) = mpsc::sync_channel(1);
        let meanwhile = Meanwhile {
            holds: Some(Hold {
                from: b"bach-wm note",
                tells,
                on: Arc::new(AtomicBool::new(true)),
                one_goes: Arc::default(),
            }),
            ..Meanwhile::default()
        };
        let mut bach = Bach::whole(settings.clone(), Beside::default(), Some(meanwhile));
        held.recv_timeout(WAIT).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!file.exists());
        bach.starts_another(settings.clone(), Beside::default());
        let until = Instant::now() + WAIT;
        while !file.exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        bach.starts_another(settings, Beside::default());
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "x\n");
        drop(bach);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_command_does_what_a_key_does() {
        let folder = std::env::temp_dir().join(format!("bach-wm-msg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::whole(i3, beside, None);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        let ask = |line: &str| asked(&socket, line);
        assert_eq!(ask("fullscreen"), Ok(String::new()));
        assert!(app.told((1920, 1080)), "told {:?}", app.window.proposed);
        assert_eq!(ask("fullscreen"), Ok(String::new()));
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        let focused = |json: &str| json.contains("\"focused\":true");
        let seen = ask("windows --json").unwrap();
        assert!(focused(&seen), "{seen}");
        let (_, id) = seen.split_once("\"id\":").unwrap();
        let (id, _) = id.split_once(',').unwrap();
        assert_eq!(ask("workspace 2"), Ok(String::new()));
        let away = ask("windows --json").unwrap();
        assert!(!focused(&away), "{away}");
        assert_eq!(ask(&format!("focus-window {id}")), Ok(String::new()));
        let back = ask("windows --json").unwrap();
        assert!(focused(&back), "{back}");
        let refused = ask("focus-window first").unwrap_err();
        assert!(refused.starts_with("`focus-window` takes"), "{refused}");
        let refused = ask("mode dance").unwrap_err();
        assert_eq!(refused, "the settings have no mode `dance`");
        let refused = ask("focus north").unwrap_err();
        assert!(refused.starts_with("`focus` takes one of"), "{refused}");
        let spaced = folder.join("two words");
        std::fs::create_dir(&spaced).unwrap();
        let made = spaced.join("made");
        assert_eq!(
            asked_in_words(&socket, &["run", "touch", made.to_str().unwrap()]),
            Ok(String::new())
        );
        let until = Instant::now() + WAIT;
        while !made.exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ask("close"), Ok(String::new()));
        assert!(app.until(|window| window.closed));
        assert!(bach.wm_still_runs());
        drop(bach);
        assert!(!socket.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn commands_that_come_together_act_one_after_the_other() {
        let folder = std::env::temp_dir().join(format!("bach-wm-many-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let i3 = Settings {
            focus_follows_mouse: false,
            ..Settings::i3(vec!["true".to_string()])
        };
        let bach = Bach::whole(i3, beside, None);
        let mut left = bach.app();
        assert!(left.told((1896, 1056)), "told {:?}", left.window.proposed);
        let mut right = bach.app();
        assert!(right.until(|window| window.proposed.0 > 0));
        let asks = |line: &'static str| {
            let socket = socket.clone();
            std::thread::spawn(move || asked(&socket, line))
        };
        assert!(left.until(|window| window.proposed.0 < 960));
        let halves = (left.window.proposed, right.window.proposed);
        assert_eq!(asks("resize right").join().unwrap(), Ok(String::new()));
        assert!(left.until(|window| window.proposed != halves.0));
        assert!(right.until(|window| window.proposed != halves.1));
        let (before, after) = (left.window.proposed, right.window.proposed);
        assert_ne!(before, after);
        for (line, told) in [("move left", before), ("move right", after)].repeat(4) {
            let asked: Vec<_> = (0..8).map(|_| asks(line)).collect();
            for asked in asked {
                assert_eq!(asked.join().unwrap(), Ok(String::new()));
            }
            assert_eq!(asks("mode default").join().unwrap(), Ok(String::new()));
            assert!(right.told(told), "{line}: {:?}", right.window.proposed);
        }
        let done = Arc::new(AtomicU32::new(0));
        let floods_on = Arc::new(());
        let began = Instant::now();
        let more = |count: u32| {
            let wanted = done.load(Ordering::Relaxed) + count;
            let until = Instant::now() + WAIT;
            while done.load(Ordering::Relaxed) < wanted {
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let floods: Vec<_> = (0..12)
            .map(|_| {
                std::thread::spawn({
                    let (socket, done) = (socket.clone(), Arc::clone(&done));
                    let on = Arc::downgrade(&floods_on);
                    move || {
                        while on.strong_count() > 0 {
                            if asked(&socket, "mode default").is_ok() {
                                done.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                })
            })
            .collect();
        more(24);
        let mut third = bach.app();
        assert!(third.until(|window| window.proposed.0 > 0));
        more(24);
        std::thread::sleep(Duration::from_secs(2).saturating_sub(began.elapsed()));
        drop(floods_on);
        for flood in floods {
            flood.join().unwrap();
        }
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_question_is_answered_from_what_bach_wm_knows_at_that_moment() {
        let folder = std::env::temp_dir().join(format!("bach-wm-asked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let path = folder.join("wm.kdl");
        std::fs::write(
            &path,
            "version 1\nrule {\n    match app-id=\"bach-wm-*\"\n    maximize no\n}\n",
        )
        .unwrap();
        let terminal = vec!["true".to_string()];
        let (settings, standing, source) = Source::begin(Some(path.clone()), None, terminal);
        let beside = Beside {
            socket: Some(socket.clone()),
            source,
            standing,
            ..Beside::default()
        };
        let bach = Bach::whole(settings, beside, None);
        bach.plug(&[(SCREEN, "panel")]);
        let ask = |words: &[&str]| asked_in_words(&socket, words).unwrap();
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        assert_eq!(ask(&["windows", "--json"]).matches("\"id\":").count(), 1);
        assert!(ask(&["windows"]).contains(", focused, "));
        let rules = ask(&["rules"]);
        assert!(rules.ends_with(": the rule on line 2\n"), "{rules}");
        ask(&["workspace", "4"]);
        let workspaces = ask(&["workspaces"]);
        assert!(workspaces.contains("\n4 on panel: "), "{workspaces}");
        assert!(ask(&["windows"]).starts_with("workspace 1 on panel, not shown\n"));
        let monitors = "panel: 1920x1080 at 0,0, focused, shows workspace 4\n";
        assert_eq!(ask(&["monitors"]), monitors);
        ask(&["workspace", "1"]);
        ask(&["send-to-scratchpad", "music"]);
        assert!(ask(&["windows"]).starts_with("scratchpad music\n  "));
        ask(&["scratchpad", "music"]);
        assert!(app.told((956, 806)), "told {:?}", app.window.proposed);
        let windows = ask(&["windows"]);
        assert!(windows.contains("floating, focused, of the scratchpad music, "));
        ask(&["workspace", "4"]);
        ask(&["mode", "resize"]);
        assert_eq!(ask(&["mode"]), "resize\n");
        let used = format!("the settings of {} are used\n", path.display());
        assert!(ask(&["settings"]).starts_with(&used));
        std::fs::write(&path, "version 1\ngaps outer=900\n").unwrap();
        let until = Instant::now() + WAIT;
        let refused = format!("{} was not taken; the settings from before", path.display());
        while !ask(&["settings"]).starts_with(&refused) {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            ask(&["settings", "--json"])
                .contains("\"state\":\"refused\",\"kept\":true,\"problems\":[\"")
        );
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_key_for_the_focus_counts_after_the_mouse_that_moved_before_it() {
        let folder = std::env::temp_dir().join(format!("bach-wm-order-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(Settings::i3(vec!["true".to_string()]), beside, None);
        let focused = || {
            let windows = asked(&socket, "windows --json").unwrap();
            let marks: Vec<&str> = windows.split("\"focused\":").skip(1).collect();
            marks.iter().position(|mark| mark.starts_with("true"))
        };
        let comes = |wanted: usize| {
            let until = Instant::now() + WAIT;
            while focused() != Some(wanted) {
                assert!(Instant::now() < until, "{:?}, not {wanted}", focused());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        bach.point(40.0, 40.0);
        let mut first = bach.app();
        first.draw();
        comes(0);
        let mut second = bach.app();
        assert!(second.told((943, 1056)));
        bach.point(41.0, 40.0);
        bach.press_with_super(KEY_RIGHT);
        std::thread::sleep(ROUNDS);
        assert_eq!(focused(), Some(1));
        second.draw();
        bach.point(1000.0, 40.0);
        std::thread::sleep(ROUNDS);
        bach.point(40.0, 40.0);
        comes(0);
        bach.point(1000.0, 40.0);
        comes(1);
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_mouse_goes_with_the_focus_that_a_key_moves() {
        let folder = std::env::temp_dir().join(format!("bach-wm-led-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(Settings::i3(vec!["true".to_string()]), beside, None);
        let comes = |wanted: usize| {
            let until = Instant::now() + WAIT;
            loop {
                let windows = asked(&socket, "windows --json").unwrap();
                let mut marks = windows.split("\"focused\":").skip(1);
                if marks.position(|mark| mark.starts_with("true")) == Some(wanted) {
                    return;
                }
                assert!(Instant::now() < until, "{windows}, not {wanted}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        bach.point(960.0, 540.0);
        let mut first = bach.app();
        first.draw();
        comes(0);
        let mut second = bach.app();
        assert!(second.told((943, 1056)));
        second.draw();
        assert!(first.told((944, 1056)));
        first.draw();
        comes(1);
        bach.point(1400.0, 40.0);
        std::thread::sleep(ROUNDS);
        for (key, wanted) in [(KEY_LEFT, 0), (KEY_RIGHT, 1), (KEY_LEFT, 0)] {
            bach.press_with_super(key);
            comes(wanted);
            std::thread::sleep(ROUNDS);
            bach.left_button(true);
            bach.left_button(false);
            std::thread::sleep(ROUNDS);
            comes(wanted);
        }
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn alt_and_tab_walk_through_the_windows_by_their_last_use_until_alt_is_let_go() {
        const ALT: u32 = 56;
        const TAB: u32 = 15;
        let folder = std::env::temp_dir().join(format!("bach-wm-switch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(Settings::i3(vec!["true".to_string()]), beside, None);
        let focused = || {
            let windows = asked(&socket, "windows --json").unwrap();
            let marks: Vec<&str> = windows.split("\"focused\":").skip(1).collect();
            marks.iter().position(|mark| mark.starts_with("true"))
        };
        let comes = |wanted: usize| {
            let until = Instant::now() + WAIT;
            while focused() != Some(wanted) {
                assert!(Instant::now() < until, "{:?}, not {wanted}", focused());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let mut apps = Vec::new();
        for at in 0..3 {
            let mut app = bach.app();
            app.draw();
            comes(at);
            apps.push(app);
        }
        let tab = [(TAB, true), (TAB, false)];
        bach.press(&[(ALT, true)]);
        bach.press(&tab);
        comes(1);
        bach.press(&tab);
        comes(0);
        bach.press(&[(ALT, false)]);
        for wanted in [2, 0, 2] {
            bach.press(&[(ALT, true), (TAB, true), (ALT, false), (TAB, false)]);
            comes(wanted);
        }
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_program_names_the_workspace_after_its_apps_and_a_name_by_hand_wins() {
        let folder = std::env::temp_dir().join(format!("bach-wm-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(Settings::i3(vec!["true".to_string()]), beside, None);
        let named = |name: &str| {
            let wanted = format!("\"name\":{name},");
            let until = Instant::now() + WAIT;
            loop {
                let told = asked(&socket, "workspaces --json").unwrap();
                if told.contains(&wanted) {
                    return;
                }
                assert!(Instant::now() < until, "{told} has no {wanted}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        named("null");
        let path = socket.clone();
        let program = std::thread::spawn(move || {
            let settings = Autoname::default();
            naming::name_all(&path, || {}, |rooms| autoname::names(&settings, &rooms))
        });
        named("\"1\"");
        let mut app = bach.app();
        app.draw();
        named("\"1 bach-wm-test\"");
        asked(&socket, "name-workspace mail").unwrap();
        named("\"mail\"");
        asked(&socket, "name-workspace").unwrap();
        named("\"1 bach-wm-test\"");
        drop(app);
        named("\"1\"");
        assert!(bach.wm_still_runs());
        drop(bach);
        assert_eq!(program.join().unwrap(), Err("bach-wm ended".to_string()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    const OWN_PROCESS: &str = "BACH_WM_TEST_APP_ON";

    #[test]
    fn an_app_in_a_process_of_its_own() {
        let Some(socket) = std::env::var_os(OWN_PROCESS) else {
            return;
        };
        let mut app = App::connect(UnixStream::connect(socket).unwrap());
        app.draw();
        let _ = std::io::stdin().read(&mut [0]);
    }

    struct Ended(std::process::Child);

    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn an_app_started_in_a_terminal_takes_its_place_until_it_closes() {
        let folder = std::env::temp_dir().join(format!("bach-wm-swallow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let path = folder.join("wm.kdl");
        let settings = "version 1\nrule {\n    match app-id=\"bach-wm-*\"\n    swallow yes\n    swallowed yes\n}\n";
        std::fs::write(&path, settings).unwrap();
        let (settings, _, _) = Source::begin(Some(path.clone()), None, vec!["true".to_string()]);
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(settings, beside, None);
        let comes = |fits: &dyn Fn(&str) -> bool| {
            let until = Instant::now() + WAIT;
            loop {
                let told = asked(&socket, "windows --json").unwrap();
                if fits(&told) {
                    return;
                }
                assert!(Instant::now() < until, "{told}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let count = |told: &str, what: &str| told.matches(what).count();
        let mut terminal = bach.app();
        terminal.draw();
        comes(&|told| count(told, "\"shown\":true") == 1);
        let door = folder.join("wayland");
        let listener = UnixListener::bind(&door).unwrap();
        listener.set_nonblocking(true).unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bach::an_app_in_a_process_of_its_own"])
            .env(OWN_PROCESS, &door)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut child = Ended(child);
        let until = Instant::now() + WAIT;
        let connection = loop {
            if let Ok((connection, _)) = listener.accept() {
                break connection;
            }
            assert_eq!(child.0.try_wait().unwrap(), None);
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        };
        bach.apps.send(connection).unwrap();
        comes(&|told| {
            count(told, "\"id\":") == 2
                && count(told, "\"shown\":true") == 1
                && count(told, "\"behind\":null") == 1
        });
        drop(child.0.stdin.take());
        let until = Instant::now() + WAIT;
        let code = loop {
            if let Some(code) = child.0.try_wait().unwrap() {
                break code;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(code.success());
        comes(&|told| {
            count(told, "\"id\":") == 1
                && count(told, "\"shown\":true") == 1
                && count(told, "\"behind\":null") == 1
        });
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_empty_scratchpad_starts_its_program_whose_window_a_rule_puts_there() {
        let folder = std::env::temp_dir().join(format!("bach-wm-pads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let path = folder.join("wm.kdl");
        let started = folder.join("started");
        let settings = format!(
            "version 1\nscratchpad \"term\" \"sh\" \"-c\" \"echo x >> \\\"$1\\\"\" \"sh\" \"{}\"\nrule {{\n    match app-id=\"bach-wm-*\"\n    scratchpad \"term\"\n    size width=600 height=400\n}}\n",
            started.display()
        );
        std::fs::write(&path, settings).unwrap();
        let (settings, _, _) = Source::begin(Some(path.clone()), None, vec!["true".to_string()]);
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(settings, beside, None);
        let ask = |words: &str| asked(&socket, words).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let mut quiet = bach.app();
        quiet.draw();
        let until = Instant::now() + WAIT;
        while !ask("windows").starts_with("scratchpad term\n") {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!started.exists());
        ask("scratchpad term");
        assert!(quiet.told((600, 400)), "told {:?}", quiet.window.proposed);
        ask("close");
        drop(quiet);
        let until = Instant::now() + WAIT;
        while !ask("windows --json").starts_with("[]") {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        ask("scratchpad term");
        while std::fs::read_to_string(&started).unwrap_or_default() != "x\n" {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        ask("scratchpad term");
        std::thread::sleep(Duration::from_millis(500));
        let mut called = bach.app();
        assert!(
            called.told((600, 400)),
            "told {:?} {}",
            called.window.proposed,
            ask("windows")
        );
        assert_eq!(std::fs::read_to_string(&started).unwrap(), "x\n");
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_answer_never_mixes_what_an_app_just_asked_with_the_layout_from_before() {
        let folder = std::env::temp_dir().join(format!("bach-wm-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let i3 = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::whole(i3, beside, None);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        let (covers, tiled) = (AtomicU32::new(0), AtomicU32::new(0));
        let over = AtomicBool::new(false);
        let asks = || {
            while !over.load(Ordering::Relaxed) {
                let answer = asked(&socket, "windows --json").unwrap();
                let (heard, rect) = if answer.contains("\"fullscreen\":true") {
                    (&covers, "{\"x\":0,\"y\":0,\"width\":1920,\"height\":1080}")
                } else {
                    (&tiled, "{\"x\":10,\"y\":10,\"width\":1900,\"height\":1060}")
                };
                if !answer.contains(&format!("\"rect\":{rect}")) {
                    return Err(answer);
                }
                heard.fetch_add(1, Ordering::Relaxed);
            }
            Ok(())
        };
        let wrong = std::thread::scope(|scope| {
            let asking = scope.spawn(asks);
            let hears = |answers: &AtomicU32| {
                let until = Instant::now() + WAIT;
                let before = answers.load(Ordering::Relaxed);
                while answers.load(Ordering::Relaxed) == before
                    && !asking.is_finished()
                    && Instant::now() < until
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
                answers.load(Ordering::Relaxed) > before
            };
            let mut all = hears(&tiled);
            for _ in 0..10 {
                app.toplevel.set_fullscreen(None);
                all &= app.told((1920, 1080)) && hears(&covers);
                app.toplevel.unset_fullscreen();
                all &= app.told((1896, 1056)) && hears(&tiled);
            }
            over.store(true, Ordering::Relaxed);
            asking
                .join()
                .unwrap()
                .and(all.then_some(()).ok_or("not heard".to_string()))
        });
        assert_eq!(wrong, Ok(()));
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_watcher_hears_of_every_change_until_bach_wm_ends() {
        let folder = std::env::temp_dir().join(format!("bach-wm-watched-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let bach = Bach::whole(Settings::i3(vec!["true".to_string()]), beside, None);
        bach.plug(&[(SCREEN, "panel")]);
        let mut app = bach.app();
        assert!(app.told((1896, 1056)), "told {:?}", app.window.proposed);
        asked(&socket, "mode").unwrap();
        let (shown, out) = std::io::pipe().unwrap();
        let there = socket.clone();
        let watching = std::thread::spawn(move || {
            let words = ["watch", "windows", "workspaces", "mode"].map(ToString::to_string);
            watch::watch(WAIT, there, words.to_vec(), out)
        });
        let (tells, told) = mpsc::channel();
        std::thread::spawn(move || {
            let lines = BufReader::new(shown).lines().map_while(Result::ok);
            lines.for_each(|line| tells.send(line).unwrap());
        });
        let hears = |part: &str| loop {
            let line = told.recv_timeout(WAIT).unwrap();
            assert!(line.starts_with("{\"windows\":[") && line.ends_with("}"));
            if line.contains(part) {
                return;
            }
        };
        hears("\"app_id\":\"bach-wm-test\"");
        app.titled("a new name");
        hears("\"title\":\"a new name\"");
        bach.press_with_super(KEY_F);
        hears("\"fullscreen\":true");
        let words = ["mode", "resize"].map(ToString::to_string).to_vec();
        talk::ask_within(WAIT, socket, words).unwrap().unwrap();
        hears("\"mode\":\"resize\"");
        let second = bach.app();
        hears("\"windows\":2}");
        drop(second);
        hears("\"windows\":1}");
        assert!(bach.wm_still_runs());
        drop(bach);
        assert_eq!(watching.join().unwrap(), Err("bach-wm ended".to_string()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_window_dragged_to_another_screen_shares_it_where_it_is_dropped() {
        for (x, dropped, other) in [
            (2000.0, (624, 696), (623, 696)),
            (3000.0, (623, 696), (624, 696)),
        ] {
            let bach = Bach::start();
            bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
            let mut stays = bach.app();
            assert!(stays.told((1896, 1056)), "told {:?}", stays.window.proposed);
            let mut goes = bach.app();
            assert!(goes.told((943, 1056)), "told {:?}", goes.window.proposed);
            stays.draw();
            goes.draw();
            bach.press_with_super(KEY_2);
            std::thread::sleep(ROUNDS);
            let mut there = bach.app();
            assert!(there.told((1256, 696)), "told {:?}", there.window.proposed);
            there.draw();
            std::thread::sleep(ROUNDS);
            bach.point(1000.0, 40.0);
            bach.press(&[(SUPER, true)]);
            bach.left_button(true);
            bach.point(1200.0, 40.0);
            assert!(stays.told((1896, 1056)), "told {:?}", stays.window.proposed);
            bach.point(x, 300.0);
            bach.left_button(false);
            bach.press(&[(SUPER, false)]);
            assert!(goes.told(dropped), "told {:?}", goes.window.proposed);
            assert!(there.told(other), "told {:?}", there.window.proposed);
            stays.queue.roundtrip(&mut stays.window).unwrap();
            assert_eq!(stays.window.proposed, (1896, 1056));
            assert!(bach.wm_still_runs());
        }
    }

    #[test]
    fn the_mouse_resizes_a_tile_in_its_place() {
        let bach = Bach::start();
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        let mut second = bach.app();
        assert!(first.told((944, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        second.draw();
        std::thread::sleep(ROUNDS);
        let drags = || {
            bach.point(60.0, 60.0);
            bach.press(&[(SUPER, true)]);
            bach.right_button(true);
            bach.point(160.0, 60.0);
            bach.point(260.0, 60.0);
        };
        let lets_go = || {
            bach.right_button(false);
            bach.press(&[(SUPER, false)]);
        };
        drags();
        assert!(first.told((1144, 1056)), "told {:?}", first.window.proposed);
        assert!(
            second.told((743, 1056)),
            "told {:?}",
            second.window.proposed
        );
        lets_go();
        bach.press_with_super(KEY_W);
        assert!(first.told((943, 1056)), "told {:?}", first.window.proposed);
        assert!(
            second.told((943, 1056)),
            "told {:?}",
            second.window.proposed
        );
        std::thread::sleep(ROUNDS);
        drags();
        assert!(first.told((743, 1056)), "told {:?}", first.window.proposed);
        lets_go();
        std::thread::sleep(ROUNDS);
        second.queue.roundtrip(&mut second.window).unwrap();
        assert_eq!(second.window.proposed, (943, 1056));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn columns_scroll_on_their_own_screen_and_never_reach_the_one_beside() {
        let bach = Bach::start();
        bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.press_with_super(KEY_W);
        assert!(first.told((943, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        let mut others = [bach.app(), bach.app()];
        for other in &mut others {
            assert!(other.told((943, 1056)), "told {:?}", other.window.proposed);
            other.draw();
        }
        std::thread::sleep(ROUNDS);
        bach.press_with_super(KEY_LEFT);
        bach.press_with_super(KEY_LEFT);
        std::thread::sleep(ROUNDS);
        let [_, third] = &mut others;
        bach.point(1900.0, 700.0);
        bach.point(1950.0, 40.0);
        std::thread::sleep(ROUNDS);
        let mut there = bach.app();
        assert!(there.told((1256, 696)), "told {:?}", there.window.proposed);
        bach.press_with_super(KEY_LEFT);
        std::thread::sleep(ROUNDS);
        let wider = [(SUPER, true), (SHIFT, true), (KEY_W, true), (KEY_W, false)];
        bach.press(&wider);
        bach.press(&[(SHIFT, false), (SUPER, false)]);
        assert!(first.told((1261, 1056)), "told {:?}", first.window.proposed);
        third.queue.roundtrip(&mut third.window).unwrap();
        assert_eq!(third.window.proposed, (943, 1056));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_workspace_goes_home_when_its_monitor_returns() {
        let panel = (SCREEN, "panel");
        let dell = (BESIDE, "Dell");
        let bach = Bach::start();
        bach.plug(&[panel, dell]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        for _ in 0..2 {
            bach.plug(&[dell]);
            assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
            bach.plug(&[panel, dell]);
            assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        }
        bach.plug(&[dell]);
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        let stranger = Spot {
            place: PlaceId(3),
            ..SCREEN
        };
        bach.plug(&[dell, (stranger, "projector")]);
        let mut second = bach.app();
        assert!(second.told((623, 696)), "told {:?}", second.window.proposed);
        assert!(first.told((624, 696)), "told {:?}", first.window.proposed);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_workspace_waits_on_the_main_screen_while_its_monitor_is_away() {
        let panel = (SCREEN, "panel");
        let dell = (BESIDE, "Dell");
        let projector = (FAR, "projector");
        let bach = Bach::start();
        bach.plug(&[panel, dell, projector]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.names_the_main_screen(FAR.place);
        bach.plug(&[dell, projector]);
        assert!(first.told((1576, 876)), "told {:?}", first.window.proposed);
        bach.names_the_main_screen(BESIDE.place);
        std::thread::sleep(ROUNDS);
        first.queue.roundtrip(&mut first.window).unwrap();
        assert_eq!(first.window.proposed, (1576, 876));
        bach.plug(&[panel, dell, projector]);
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.plug(&[dell, projector]);
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn without_a_named_main_screen_workspaces_wait_where_a_screen_was_longest() {
        let panel = (SCREEN, "panel");
        let dell = (BESIDE, "Dell");
        let projector = (FAR, "projector");
        let bach = Bach::start();
        bach.plug(&[panel, dell, projector]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.plug(&[dell, projector]);
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        bach.plug(&[panel, dell, projector]);
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.point(3300.0, 700.0);
        bach.point(3400.0, 720.0);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        assert!(
            second.told((1576, 876)),
            "told {:?}",
            second.window.proposed
        );
        bach.plug(&[panel, dell]);
        assert!(
            second.told((1256, 696)),
            "told {:?}",
            second.window.proposed
        );
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_workspace_tied_to_a_monitor_by_its_given_name_goes_there() {
        let mut settings = Settings::i3(vec!["true".to_string()]);
        settings.ties.insert(1, "big".to_string());
        let bach = Bach::with(settings);
        bach.plug(&[(SCREEN, "panel")]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_workspace_goes_to_the_monitor_it_was_on_before_a_reboot() {
        let folder = std::env::temp_dir().join(format!("bach-wm-reboot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let homes = folder.join("bach-wm/homes");
        let i3 = || Settings::i3(vec!["true".to_string()]);
        let panel = (SCREEN, "panel");
        let dell = (BESIDE, "Dell");
        let bach = Bach::knowing(i3(), Some(folder.clone()));
        bach.plug(&[dell]);
        let mut first = bach.app();
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        let kept = "bach-wm homes 1\nhome 1 Dell\n";
        let written = || std::fs::read_to_string(&homes).is_ok_and(|text| text == kept);
        assert!(first.until(|_| written()));
        drop(first);
        drop(bach);
        assert!(written());
        let bach = Bach::knowing(i3(), Some(folder.clone()));
        bach.plug(&[panel]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.plug(&[panel, dell]);
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        drop(first);
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_window_opens_where_it_was_left_before_a_reboot() {
        let folder = std::env::temp_dir().join(format!("bach-wm-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let text = "version 1\nrule {\n  match app-id=\"bach-wm-test\"\n  float yes\n  size width=400 height=300\n  remember yes\n}\n";
        let ruled = || config::from_bytes(text.as_bytes(), vec!["true".to_string()]).unwrap();
        let places = folder.join("bach-wm/places");
        let bach = Bach::knowing(ruled(), Some(folder.clone()));
        let mut first = bach.app();
        assert!(first.told((400, 300)), "told {:?}", first.window.proposed);
        bach.press_with_super(KEY_R);
        for _ in 0..2 {
            bach.press(&[(KEY_RIGHT, true), (KEY_RIGHT, false)]);
        }
        let width = 400 + 2 * RESIZE_STEP;
        assert!(first.told((width, 300)), "told {:?}", first.window.proposed);
        let last = format!(" {width} 300 main bach-wm-test\n");
        let kept = || std::fs::read_to_string(&places).unwrap_or_default();
        assert!(first.until(|_| kept().ends_with(&last)), "{}", kept());
        drop(first);
        drop(bach);
        assert!(kept().ends_with(&last), "{}", kept());
        let bach = Bach::knowing(ruled(), Some(folder.clone()));
        let mut first = bach.app();
        assert!(first.told((width, 300)), "told {:?}", first.window.proposed);
        drop(first);
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_places_file_of_a_newer_bach_wm_is_left_as_it_is() {
        let folder = std::env::temp_dir().join(format!("bach-wm-newer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let text =
            "version 1\nrule {\n  float yes\n  size width=400 height=300\n  remember yes\n}\n";
        let ruled = config::from_bytes(text.as_bytes(), vec!["true".to_string()]).unwrap();
        let places = folder.join("bach-wm/places");
        std::fs::create_dir_all(places.parent().unwrap()).unwrap();
        let newer = "bach-wm places 2\nplace 1 2 3 4 main other\n";
        std::fs::write(&places, newer).unwrap();
        let bach = Bach::knowing(ruled, Some(folder.clone()));
        let mut first = bach.app();
        assert!(first.told((400, 300)), "told {:?}", first.window.proposed);
        bach.press_with_super(KEY_R);
        for width in [400 + RESIZE_STEP, 400 + 2 * RESIZE_STEP] {
            bach.press(&[(KEY_RIGHT, true), (KEY_RIGHT, false)]);
            assert!(first.told((width, 300)), "told {:?}", first.window.proposed);
        }
        drop(first);
        drop(bach);
        assert_eq!(std::fs::read_to_string(&places).unwrap(), newer);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn windows_make_room_for_a_bar_and_take_it_back_when_the_bar_goes() {
        let bach = Bach::start();
        let mut first = bach.app();
        let mut second = bach.app();
        assert!(first.told((944, 1056)), "told {:?}", first.window.proposed);
        let bar = bach.bar(30);
        assert!(first.told((944, 1026)), "told {:?}", first.window.proposed);
        assert!(
            second.told((943, 1026)),
            "told {:?}",
            second.window.proposed
        );
        drop(bar);
        assert!(first.told((944, 1056)), "told {:?}", first.window.proposed);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_bar_that_names_no_screen_opens_on_the_screen_bach_wm_has_in_focus() {
        let mut settings = Settings::i3(vec!["true".to_string()]);
        settings.ties.insert(1, "big".to_string());
        let bach = Bach::with(settings);
        bach.plug(&[(SCREEN, "panel")]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
        assert!(first.told((1256, 696)), "told {:?}", first.window.proposed);
        let _bar = bach.bar(30);
        assert!(first.told((1256, 666)), "told {:?}", first.window.proposed);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn windows_and_launchers_open_on_the_empty_monitor_the_mouse_went_to() {
        let folder = std::env::temp_dir().join(format!("bach-wm-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("bach-wm.sock");
        let started = folder.join("started");
        let beside = Beside {
            socket: Some(socket.clone()),
            ..Beside::default()
        };
        let program = vec!["touch".to_string(), started.display().to_string()];
        let (tells, held) = mpsc::sync_channel(1);
        let holds = Arc::new(AtomicBool::new(false));
        let meanwhile = Meanwhile {
            holds: Some(Hold {
                from: SET_DEFAULT,
                tells,
                on: Arc::clone(&holds),
                one_goes: Arc::default(),
            }),
            ..Meanwhile::default()
        };
        let bach = Bach::whole(Settings::i3(program), beside, Some(meanwhile));
        bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        let has_the_focus = |name: &str| {
            let until = Instant::now() + WAIT;
            loop {
                let monitors = asked(&socket, "monitors").unwrap();
                let mut lines = monitors.lines();
                if lines.any(|line| line.starts_with(name) && line.contains(", focused, ")) {
                    return;
                }
                assert!(Instant::now() < until, "{name}: {monitors}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        bach.point(960.0, 540.0);
        bach.point(2500.0, 300.0);
        has_the_focus("big");
        let mut second = bach.app();
        assert!(
            second.told((1256, 696)),
            "told {:?}",
            second.window.proposed
        );
        drop(second);
        bach.point(960.0, 540.0);
        has_the_focus("panel");
        let mut slow = bach.app();
        assert!(slow.told((943, 1056)), "told {:?}", slow.window.proposed);
        holds.store(true, Ordering::Relaxed);
        bach.point(2500.0, 300.0);
        bach.press_with_super(KEY_RETURN);
        held.recv_timeout(WAIT).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!started.exists());
        holds.store(false, Ordering::Relaxed);
        let until = Instant::now() + WAIT;
        while !started.exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(bach.bar(30).across, BESIDE.size.width);
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_program_starts_once_bach_knows_its_monitor_also_when_the_mouse_went_back() {
        let started = std::env::temp_dir().join(format!("bach-wm-back-{}", std::process::id()));
        let _ = std::fs::remove_file(&started);
        let program = vec!["touch".to_string(), started.display().to_string()];
        let (tells, held) = mpsc::sync_channel(1);
        let on = Arc::new(AtomicBool::new(false));
        let one_goes = Arc::new(AtomicBool::new(false));
        let meanwhile = Meanwhile {
            holds: Some(Hold {
                from: SET_DEFAULT,
                tells,
                on: Arc::clone(&on),
                one_goes: Arc::clone(&one_goes),
            }),
            ..Meanwhile::default()
        };
        let i3 = Settings::i3(program);
        let bach = Bach::whole(i3, Beside::default(), Some(meanwhile));
        bach.plug(&[(SCREEN, "panel"), (BESIDE, "Dell")]);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        bach.point(960.0, 540.0);
        let mut slow = bach.app();
        assert!(slow.told((943, 1056)), "told {:?}", slow.window.proposed);
        on.store(true, Ordering::Relaxed);
        let [down, press, release, up] = with_super(KEY_RETURN);
        bach.point(2500.0, 300.0);
        bach.press(&[down, press]);
        bach.point(960.0, 540.0);
        bach.press(&[release, up]);
        held.recv_timeout(WAIT).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!started.exists());
        one_goes.store(true, Ordering::Relaxed);
        let until = Instant::now() + WAIT;
        while !started.exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        held.recv_timeout(WAIT).unwrap();
        on.store(false, Ordering::Relaxed);
        let _ = std::fs::remove_file(&started);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_swipe_of_three_fingers_brings_the_workspace_beside_and_the_keys_with_it() {
        let folder = std::env::temp_dir().join(format!("bach-wm-swipe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wm.kdl");
        let source = followed(&path, vec!["true".to_string()]);
        let bach = Bach::reading(Settings::i3(vec!["true".to_string()]), source, None);
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        bach.press_with_super(KEY_2);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        second.draw();
        assert!(bach.is_heard_by(&mut second));
        bach.swipe(3, (5.0, 250.0));
        assert!(bach.is_heard_by(&mut first));
        assert!(bach.is_not_heard_by(&mut second));
        let text = "version 1\nworkspace-swipe 4\noverview-swipe off\ngaps outer=20\n";
        std::fs::write(&path, text).unwrap();
        assert!(first.told((1876, 1036)), "told {:?}", first.window.proposed);
        bach.swipe(3, (5.0, -250.0));
        std::thread::sleep(ROUNDS);
        assert!(bach.is_not_heard_by(&mut second));
        bach.swipe(4, (5.0, -250.0));
        assert!(bach.is_heard_by(&mut second));
        assert!(bach.wm_still_runs());
        drop(bach);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_overview_opens_by_key_and_hand_and_a_key_or_a_click_goes_to_a_window() {
        let bach = Bach::start();
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        bach.press_with_super(KEY_2);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        second.draw();
        assert!(bach.is_heard_by(&mut second));
        bach.press_with_super(KEY_O);
        std::thread::sleep(ROUNDS);
        assert!(bach.is_not_heard_by(&mut second));
        bach.press(&[(KEY_ESCAPE, true), (KEY_ESCAPE, false)]);
        bach.press(&[(KEY_UP, true), (KEY_UP, false)]);
        bach.press(&[(KEY_RETURN, true), (KEY_RETURN, false)]);
        assert!(bach.is_heard_by(&mut first));
        bach.swipe(4, (5.0, -250.0));
        std::thread::sleep(ROUNDS);
        assert!(bach.is_not_heard_by(&mut first));
        bach.swipe(4, (5.0, 250.0));
        assert!(bach.is_heard_by(&mut first));
        bach.swipe(4, (5.0, -250.0));
        std::thread::sleep(ROUNDS);
        bach.point(960.0, 540.0);
        bach.left_button(true);
        bach.left_button(false);
        assert!(bach.is_heard_by(&mut second));
        assert!(bach.is_not_heard_by(&mut first));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn an_overview_of_many_windows_keeps_the_window_manager_where_bach_may_open_few_files() {
        let inner = "bach::an_overview_of_many_windows_with_few_files";
        let limited = "ulimit -n 1024 && exec \"$0\" \"$@\"";
        let ended = std::process::Command::new("sh")
            .args(["-c", limited])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", inner, "--ignored"])
            .output()
            .unwrap();
        let said = [ended.stdout, ended.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(ended.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
    }

    #[test]
    #[ignore = "run by the test above, which lowers how many files the process may open"]
    fn an_overview_of_many_windows_with_few_files() {
        let bach = Bach::start();
        let mut apps = Vec::new();
        for number in 0..8 {
            bach.press_with_super(KEY_2 + number);
            std::thread::sleep(ROUNDS);
            for _ in 0..4 {
                let mut app = bach.app();
                app.draw();
                apps.push(app);
            }
        }
        let last = apps.last_mut().unwrap();
        for _ in 0..2 {
            assert!(bach.is_heard_by(last));
            bach.press_with_super(KEY_O);
            std::thread::sleep(ROUNDS);
            assert!(bach.is_not_heard_by(last));
            bach.press_with_super(KEY_O);
        }
        assert!(bach.is_heard_by(last));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_window_dragged_in_the_overview_stands_beside_the_one_it_is_let_go_over() {
        let bach = Bach::start();
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        bach.press_with_super(KEY_2);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        assert!(second.told((1896, 1056)));
        second.draw();
        bach.press_with_super(KEY_O);
        std::thread::sleep(ROUNDS);
        let drags = |ends: &dyn Fn()| {
            bach.point(960.0, 200.0);
            bach.left_button(true);
            for at in [(980.0, 260.0), (1060.0, 480.0), (1100.0, 540.0)] {
                bach.point(at.0, at.1);
                std::thread::sleep(ROUNDS);
            }
            ends();
            bach.left_button(false);
            std::thread::sleep(ROUNDS);
        };
        drags(&|| bach.press(&[(KEY_ESCAPE, true), (KEY_ESCAPE, false)]));
        second.queue.roundtrip(&mut second.window).unwrap();
        assert_eq!(second.window.proposed, (1896, 1056));
        drags(&|| ());
        assert!(
            second.told((944, 1056)),
            "told {:?}",
            second.window.proposed
        );
        assert!(first.told((943, 1056)), "told {:?}", first.window.proposed);
        bach.press_with_super(KEY_O);
        assert!(bach.is_heard_by(&mut first));
        bach.press_with_super(KEY_LEFT);
        assert!(bach.is_heard_by(&mut second));
        assert!(bach.wm_still_runs());
    }

    fn toasts_for(ms: u32) -> Settings {
        let mut settings = Settings::i3(vec!["true".to_string()]);
        settings.motion = Motion::Off;
        settings.toast = settings.toast.map(|toast| Toast { ms, ..toast });
        settings
    }

    #[test]
    fn a_toast_for_the_layout_leaves_the_keyboard_to_the_app_and_goes() {
        let bach = Bach::with(toasts_for(2000));
        let mut app = bach.app();
        assert!(app.told((1896, 1056)));
        app.draw();
        assert!(bach.is_heard_by(&mut app));
        let [one, two] = bach.pictures();
        bach.press_with_super(KEY_W);
        bach.comes_to_show([one + 1, two]);
        assert!(!bach.is_not_heard_by(&mut app));
        std::thread::sleep(ROUNDS);
        bach.press_with_super(KEY_E);
        let since = Instant::now();
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(bach.pictures(), [one + 1, two]);
        bach.comes_to_show([one, two]);
        assert!(since.elapsed() > Duration::from_millis(1900));
        assert!(bach.is_heard_by(&mut app));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_toast_goes_to_the_screen_in_focus_and_not_into_the_overview() {
        let bach = Bach::with(toasts_for(10_000));
        bach.plug(&[(SCREEN, "Dell"), (BESIDE, "Samsung")]);
        std::thread::sleep(ROUNDS);
        let mut app = bach.app();
        app.draw();
        assert!(bach.is_heard_by(&mut app));
        let [one, _] = bach.pictures();
        bach.press_with_super(KEY_W);
        bach.comes_to_show([one + 1, 0]);
        bach.press_with_super(KEY_RIGHT);
        bach.press_with_super(KEY_E);
        bach.comes_to_show([one, 1]);
        bach.press_with_super(KEY_O);
        std::thread::sleep(ROUNDS);
        bach.press_with_super(KEY_O);
        std::thread::sleep(ROUNDS);
        assert_eq!(bach.pictures(), [one, 0]);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn the_empty_workspace_of_the_overview_goes_a_second_after_it_closed_by_itself() {
        let bach = Bach::start();
        let mut app = bach.app();
        app.draw();
        assert!(bach.is_heard_by(&mut app));
        bach.press_with_super(KEY_O);
        assert!(app.until(|window| window.spares.len() == 1));
        bach.press_with_super(KEY_O);
        assert!(bach.is_heard_by(&mut app));
        assert!(app.until(|window| window.spares.is_empty()));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn what_is_typed_in_the_overview_finds_a_window_and_enter_goes_there() {
        let bach = Bach::start();
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.toplevel.set_title("a fugue".to_string());
        first.draw();
        bach.press_with_super(KEY_2);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        second.toplevel.set_title("mirror".to_string());
        second.draw();
        assert!(bach.is_heard_by(&mut second));
        let types = |code: u32| bach.press(&[(code, true), (code, false)]);
        for _ in 0..2 {
            bach.press_with_super(KEY_O);
            std::thread::sleep(ROUNDS);
            for code in [KEY_M, KEY_BACKSPACE, KEY_F, KEY_U, KEY_G] {
                types(code);
            }
            types(KEY_RETURN);
            std::thread::sleep(ROUNDS);
            assert!(bach.is_heard_by(&mut first));
            assert!(bach.is_not_heard_by(&mut second));
            bach.press_with_super(KEY_O);
            std::thread::sleep(ROUNDS);
            types(KEY_M);
            types(KEY_ESCAPE);
            types(KEY_A);
            types(KEY_ESCAPE);
            types(KEY_ESCAPE);
            std::thread::sleep(ROUNDS);
            assert!(bach.is_heard_by(&mut first));
            bach.press_with_super(KEY_2);
            std::thread::sleep(ROUNDS);
        }
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn letters_of_the_overview_go_from_window_to_window_and_after_a_slash_they_search() {
        let keys = "mode \"overview\" {\n  bind \"k\" focus up\n  bind \"slash\" search\n}\n";
        let text = format!("version 1\n{keys}");
        let settings =
            bach_wm::config::from_bytes(text.as_bytes(), vec!["true".to_string()]).unwrap();
        let bach = Bach::with(settings);
        let mut first = bach.app();
        first.toplevel.set_title("a fugue".to_string());
        first.draw();
        bach.press_with_super(KEY_2);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        second.toplevel.set_title("kiki".to_string());
        second.draw();
        assert!(bach.is_heard_by(&mut second));
        let types = |code: u32| bach.press(&[(code, true), (code, false)]);
        bach.press_with_super(KEY_O);
        std::thread::sleep(ROUNDS);
        types(KEY_K);
        types(KEY_RETURN);
        assert!(bach.is_heard_by(&mut first));
        bach.press_with_super(KEY_O);
        std::thread::sleep(ROUNDS);
        types(KEY_SLASH);
        types(KEY_K);
        types(KEY_RETURN);
        assert!(bach.is_heard_by(&mut second));
        assert!(bach.is_not_heard_by(&mut first));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_swipe_to_the_side_scrolls_the_strip_and_the_keys_go_to_a_column_in_view() {
        let bach = Bach::start();
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        bach.press_with_super(KEY_W);
        assert!(first.told((943, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        let mut others = [bach.app(), bach.app()];
        for other in &mut others {
            assert!(other.told((943, 1056)), "told {:?}", other.window.proposed);
            other.draw();
        }
        let [second, third] = &mut others;
        assert!(bach.is_heard_by(third));
        bach.swipe(3, (900.0, 5.0));
        assert!(bach.is_heard_by(second));
        assert!(bach.is_not_heard_by(third));
        bach.press_with_super(KEY_LEFT);
        assert!(bach.is_heard_by(&mut first));
        bach.swipe(3, (-900.0, 5.0));
        assert!(bach.is_heard_by(second));
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn a_second_swipe_told_with_the_end_of_the_first_holds_the_view_though_the_hand_rests() {
        let (tells, held) = mpsc::sync_channel(1);
        let holds = Arc::new(AtomicBool::new(true));
        let meanwhile = Meanwhile {
            holds: Some(Hold {
                from: SECOND_VIEW,
                tells,
                on: Arc::clone(&holds),
                one_goes: Arc::default(),
            }),
            ..Meanwhile::default()
        };
        let settings = Settings::i3(vec!["true".to_string()]);
        let bach = Bach::whole(settings, Beside::default(), Some(meanwhile));
        let mut first = bach.app();
        assert!(first.told((1896, 1056)), "told {:?}", first.window.proposed);
        first.draw();
        bach.press_with_super(KEY_2);
        std::thread::sleep(ROUNDS);
        let mut second = bach.app();
        second.draw();
        bach.hands.send(Touched::SwipeBegins(3)).unwrap();
        bach.hands.send(Touched::Swipes(0.0, 100.0)).unwrap();
        std::thread::sleep(ROUNDS);
        let _third = bach.app();
        std::thread::sleep(Duration::from_millis(60));
        bach.hands.send(Touched::SwipeEnds).unwrap();
        bach.hands.send(Touched::SwipeBegins(3)).unwrap();
        bach.hands.send(Touched::Swipes(0.0, 130.0)).unwrap();
        held.recv_timeout(WAIT).unwrap();
        holds.store(false, Ordering::Relaxed);
        std::thread::sleep(ROUNDS);
        assert!(bach.wm_still_runs());
    }

    #[test]
    fn bach_wm_stays_in_control_through_many_rounds() {
        let bach = Bach::start();
        let mut apps: Vec<App> = (0..6).map(|_| bach.app()).collect();
        for app in &mut apps {
            assert!(app.until(|window| window.configured > 0 && window.proposed.0 > 0));
        }
        std::thread::sleep(Duration::from_millis(500));
        assert!(bach.wm_still_runs());
    }
}
