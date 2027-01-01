#[cfg(test)]
mod bach {
    use std::collections::HashMap;
    use std::future::poll_fn;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use std::pin::Pin;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use bach_core::Server;
    use bach_power::buses::Buses;
    use bach_power::serve::{Pace, Surroundings, serve};
    use bach_power::works;
    use wayland_client::Connection as Wayland;
    use zbus::connection::Builder;
    use zbus::export::futures_core::Stream;
    use zbus::{Connection, Message, MessageStream, ObjectPath, Variant};

    const SOON: Duration = Duration::from_secs(30);
    const MINUTE: Duration = Duration::from_millis(400);
    const A_WHILE: Duration = Duration::from_millis(1_200);
    const OFTEN: Duration = Duration::from_millis(20);
    const SELDOM: Duration = Duration::from_secs(3_600);

    const SWITCHER: &str = "org.freedesktop.UPower.PowerProfiles";
    const CHARGER: &str = "org.freedesktop.UPower";
    const MOUSE: &str = "/org/freedesktop/UPower/devices/mouse_hidpp_battery_0";
    const UNPLUGGED: &str = "/org/freedesktop/UPower/devices/headset_dev_1";
    const BATTERY: &str = "/org/freedesktop/UPower/devices/battery_BAT0";
    const REFUSES: &str = "/org/freedesktop/UPower/devices/battery_BAT1";
    const LIGHT: &str = "backlight/intel_backlight/brightness";
    const GONE: &str = "org.freedesktop.DBus.Error.ServiceUnknown";

    static FOLDERS: AtomicU32 = AtomicU32::new(0);

    type Inhibitor = (String, String, String, String, u32, u32);
    type Notify<'a> = (
        &'a str,
        u32,
        &'a str,
        String,
        &'a str,
        Vec<&'a str>,
        HashMap<&'a str, Variant<'a>>,
        i32,
    );

    #[derive(Debug, PartialEq, Eq)]
    enum Asked {
        Sleep,
        Takes(String),
        Lights(u32),
        Limits(bool),
        Warns {
            title: String,
            replaces: u32,
            urgency: u8,
            stays: bool,
        },
        TakesBack(u32),
    }

    struct Held {
        came: Sender<()>,
        goes_on: Receiver<()>,
    }

    struct Standing {
        holds: Option<Held>,
        active: bool,
        inhibitors: Vec<Inhibitor>,
        shows: bool,
        offers: bool,
        silent: &'static [&'static str],
        devices: Vec<&'static str>,
        limited: Option<bool>,
        backlight: PathBuf,
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Folder {
            let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let name = format!("bach-power-runs-{}-{number}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Folder(folder)
        }

        fn put(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let new = path.with_extension("new");
            std::fs::write(&new, text).unwrap();
            std::fs::rename(&new, &path).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Bus(Child);

    impl Bus {
        fn start(folder: &Path) -> (Bus, String) {
            let address = format!("unix:path={}", folder.join("bus").display());
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--nopidfile", "--print-address"])
                .arg(format!("--address={address}"))
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("these tests need dbus-daemon");
            let mut ready = String::new();
            BufReader::new(daemon.stdout.take().unwrap())
                .read_line(&mut ready)
                .unwrap();
            assert!(ready.starts_with("unix:path="), "{ready:?}");
            (Bus(daemon), address)
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    async fn answers(
        connection: Connection,
        mut calls: MessageStream,
        standing: Arc<Mutex<Standing>>,
        asked: Sender<Asked>,
    ) {
        while let Some(Ok(call)) = poll_fn(|context| Pin::new(&mut calls).poll_next(context)).await
        {
            let member = call.header().member().map(ToString::to_string);
            let Some(member) = member else {
                continue;
            };
            answer(&connection, &call, &member, &standing, &asked).await;
        }
    }

    async fn answer(
        connection: &Connection,
        call: &Message,
        member: &str,
        standing: &Mutex<Standing>,
        asked: &Sender<Asked>,
    ) {
        let header = call.header();
        let path = header.path().unwrap().to_string();
        match member {
            "Get" => {
                assert_eq!(path, "/org/freedesktop/login1/session/auto");
                let active = Variant::from(standing.lock().unwrap().active);
                connection.reply(&header, &active).await.unwrap();
            }
            "ListInhibitors" => {
                let held = standing.lock().unwrap().holds.take();
                if let Some(held) = held {
                    held.came.send(()).unwrap();
                    held.goes_on.recv_timeout(SOON).unwrap();
                }
                let inhibitors = standing.lock().unwrap().inhibitors.clone();
                connection.reply(&header, &inhibitors).await.unwrap();
            }
            "CanSuspend" => connection.reply(&header, &"yes").await.unwrap(),
            "Suspend" => {
                let interactive: bool = call.body().deserialize().unwrap();
                assert!(!interactive);
                asked.send(Asked::Sleep).unwrap();
                connection.reply(&header, &()).await.unwrap();
            }
            "Notify" => {
                let body = call.body();
                let (_, replaces, _, title, _, _, hints, stays): Notify<'_> =
                    body.deserialize().unwrap();
                if !standing.lock().unwrap().shows {
                    connection.reply_error(&header, GONE, &"no").await.unwrap();
                    return;
                }
                asked
                    .send(Asked::Warns {
                        title,
                        replaces,
                        urgency: u8::try_from(&hints["urgency"]).unwrap(),
                        stays: stays == 0,
                    })
                    .unwrap();
                let shown = if replaces == 0 { 7 } else { replaces };
                connection.reply(&header, &shown).await.unwrap();
            }
            _ if standing.lock().unwrap().silent.contains(&member) => {}
            "Set" | "GetAll" | "EnumerateDevices" if !standing.lock().unwrap().offers => {
                connection.reply_error(&header, GONE, &"no").await.unwrap();
            }
            "Set" => {
                let body = call.body();
                let (of, name, profile): (&str, &str, Variant<'_>) = body.deserialize().unwrap();
                assert_eq!((of, name), (SWITCHER, "ActiveProfile"));
                asked
                    .send(Asked::Takes(profile.try_into().unwrap()))
                    .unwrap();
                connection.reply(&header, &()).await.unwrap();
            }
            "EnumerateDevices" => {
                assert_eq!(path, "/org/freedesktop/UPower");
                let devices = standing.lock().unwrap().devices.clone();
                let path = |device| ObjectPath::try_from(device).unwrap();
                let devices: Vec<_> = devices.into_iter().map(path).collect();
                connection.reply(&header, &devices).await.unwrap();
            }
            "GetAll" if path == UNPLUGGED => {
                connection.reply_error(&header, GONE, &"no").await.unwrap();
            }
            "EnableChargeThreshold" if path == REFUSES => {
                connection.reply_error(&header, GONE, &"no").await.unwrap();
            }
            "EnableChargeThreshold" => {
                assert_eq!(path, BATTERY);
                let on = call.body().deserialize().unwrap();
                standing.lock().unwrap().limited = Some(on);
                asked.send(Asked::Limits(on)).unwrap();
                connection.reply(&header, &()).await.unwrap();
            }
            "GetAll" if path.contains("/devices/") => {
                let (limited, ends): (Option<bool>, u32) = match path == BATTERY {
                    true => (standing.lock().unwrap().limited, 80),
                    false => (Some(false), 90),
                };
                let all = HashMap::from([
                    ("PowerSupply", Variant::from(path != MOUSE)),
                    ("ChargeThresholdSupported", Variant::from(limited.is_some())),
                    (
                        "ChargeThresholdEnabled",
                        Variant::from(limited == Some(true)),
                    ),
                    ("ChargeEndThreshold", Variant::from(ends)),
                ]);
                connection.reply(&header, &all).await.unwrap();
            }
            "GetAll" => {
                assert_eq!(path, "/org/freedesktop/UPower/PowerProfiles");
                let named = |name: &'static str| {
                    let driver = ("Driver", Variant::from("placeholder"));
                    HashMap::from([("Profile", Variant::from(name)), driver])
                };
                let offers: Vec<_> = ["power-saver", "balanced"].map(named).into();
                let all = HashMap::from([
                    ("ActiveProfile", Variant::from("balanced")),
                    ("PerformanceDegraded", Variant::from("")),
                    ("Profiles", Variant::from(offers)),
                ]);
                connection.reply(&header, &all).await.unwrap();
            }
            "SetBrightness" => {
                assert_eq!(path, "/org/freedesktop/login1/session/auto");
                let body = call.body();
                let (class, name, to): (&str, &str, u32) = body.deserialize().unwrap();
                assert_eq!((class, name), ("backlight", "intel_backlight"));
                let file = standing.lock().unwrap().backlight.clone();
                std::fs::write(file, to.to_string()).unwrap();
                asked.send(Asked::Lights(to)).unwrap();
                connection.reply(&header, &()).await.unwrap();
            }
            "CloseNotification" => {
                let shown = call.body().deserialize().unwrap();
                asked.send(Asked::TakesBack(shown)).unwrap();
                connection.reply(&header, &()).await.unwrap();
            }
            _ => {}
        }
    }

    struct Laptop {
        folder: Folder,
        standing: Arc<Mutex<Standing>>,
        asked: Receiver<Asked>,
        said: Receiver<String>,
        slept: Arc<AtomicU64>,
        in_use: Arc<AtomicBool>,
        turns: Arc<AtomicU64>,
        stops: Sender<()>,
        bach: Option<JoinHandle<()>>,
        program: Option<JoinHandle<Result<(), String>>>,
        _connection: Connection,
        _bus: Bus,
    }

    struct Hands {
        on_real_screens: bool,
        in_use: Arc<AtomicBool>,
        turns: Arc<AtomicU64>,
        stops: Receiver<()>,
        up: Sender<()>,
    }

    fn bach(stream: UnixStream, hands: &Hands) {
        let mut server = Server::new().unwrap();
        if hands.on_real_screens {
            server.offers_idle();
        }
        server.welcome(stream).unwrap();
        hands.up.send(()).unwrap();
        while matches!(hands.stops.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            server.dispatch().unwrap();
            let now = Instant::now();
            if hands.in_use.load(Ordering::Acquire) {
                server.stirred(now);
            }
            server.idle_check(now, &[]);
            server.flush().unwrap();
            hands.turns.fetch_add(1, Ordering::AcqRel);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    impl Laptop {
        fn with(settings: &str, percent: u8) -> Laptop {
            Laptop::whole(settings, percent, true, OFTEN)
        }

        fn whole(
            settings: &str,
            percent: u8,
            on_real_screens: bool,
            reads_power_every: Duration,
        ) -> Laptop {
            let folder = Folder::new();
            let (bus, address) = Bus::start(&folder.0);
            let standing = Arc::new(Mutex::new(Standing {
                holds: None,
                active: true,
                inhibitors: Vec::new(),
                shows: true,
                offers: true,
                silent: &[],
                devices: vec![MOUSE, BATTERY],
                limited: Some(false),
                backlight: folder.0.join(LIGHT),
            }));
            let (tell, asked) = mpsc::channel();
            let (connection, calls) = zbus::block_on(async {
                let connection = Builder::address(address.as_str()).build().await.unwrap();
                let calls = MessageStream::from(&connection);
                for name in [
                    "org.freedesktop.login1",
                    "org.freedesktop.Notifications",
                    SWITCHER,
                    CHARGER,
                ] {
                    connection.request_name(name).await.unwrap();
                }
                (connection, calls)
            });
            let (serving, stands) = (connection.clone(), standing.clone());
            std::thread::spawn(move || zbus::block_on(answers(serving, calls, stands, tell)));

            let (ours, theirs) = UnixStream::pair().unwrap();
            let (stops, stopped) = mpsc::channel();
            let (up, is_up) = mpsc::channel();
            let in_use = Arc::new(AtomicBool::new(false));
            let turns = Arc::new(AtomicU64::new(0));
            let hands = Hands {
                on_real_screens,
                in_use: in_use.clone(),
                turns: turns.clone(),
                stops: stopped,
                up,
            };
            let bach = std::thread::spawn(move || bach(ours, &hands));
            is_up.recv_timeout(SOON).unwrap();

            let slept = Arc::new(AtomicU64::new(0));
            let (say, said) = mpsc::channel();
            let clock = slept.clone();
            let around = Surroundings {
                supplies: folder.0.join("supplies"),
                backlights: folder.0.join("backlight"),
                settings: Some(folder.0.join("power.kdl")),
                buses: Buses {
                    system: Some(address.clone()),
                    session: Some(address),
                },
                pace: Pace {
                    minute: MINUTE,
                    looks_every: Duration::from_millis(10),
                    reads_power_every,
                },
                slept: Box::new(move || Duration::from_secs(clock.load(Ordering::Acquire))),
                say: Box::new(move |line| {
                    let _ = say.send(line.to_string());
                }),
                named: Box::new(|_| None),
            };
            let laptop = Laptop {
                folder,
                standing,
                asked,
                said,
                slept,
                in_use,
                turns,
                stops,
                bach: Some(bach),
                program: None,
                _connection: connection,
                _bus: bus,
            };
            laptop.saves(settings);
            laptop.battery(percent);
            laptop.charger(false);
            Laptop {
                program: Some(std::thread::spawn(move || {
                    serve(&Wayland::from_socket(theirs).unwrap(), around)
                })),
                ..laptop
            }
        }

        fn saves(&self, settings: &str) {
            self.folder
                .put("power.kdl", &format!("version 1\n{settings}\n"));
        }

        fn battery(&self, percent: u8) {
            self.folder.put("supplies/BAT0/type", "Battery\n");
            self.folder
                .put("supplies/BAT0/capacity", &format!("{percent}\n"));
        }

        fn charger(&self, plugged: bool) {
            let status = if plugged { "Charging" } else { "Discharging" };
            self.folder.put("supplies/BAT0/status", status);
            self.folder.put("supplies/AC/type", "Mains\n");
            self.folder
                .put("supplies/AC/online", if plugged { "1\n" } else { "0\n" });
        }

        fn lights(&self) {
            self.folder.put(LIGHT, "400\n");
            let full = LIGHT.replace("brightness", "max_brightness");
            self.folder.put(&full, "400\n");
        }

        fn uses(&self) {
            self.in_use.store(true, Ordering::Release);
            let before = self.turns.load(Ordering::Acquire);
            let begun = Instant::now();
            while self.turns.load(Ordering::Acquire) < before + 2 {
                assert!(begun.elapsed() < SOON, "Bach stands still");
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn while_logind_thinks(&self, happens: impl FnOnce()) {
            let (came, comes) = mpsc::channel();
            let (goes, goes_on) = mpsc::channel();
            self.standing.lock().unwrap().holds = Some(Held { came, goes_on });
            self.saves(ONE_MINUTE);
            comes.recv_timeout(SOON).unwrap();
            happens();
            goes.send(()).unwrap();
        }

        fn asked(&self) -> Asked {
            self.asked.recv_timeout(SOON).unwrap()
        }

        fn asked_beside_sleep(&self) -> Asked {
            loop {
                let asked = self.asked();
                if asked != Asked::Sleep {
                    return asked;
                }
            }
        }

        fn is_quiet(&self) -> bool {
            self.asked.recv_timeout(A_WHILE).is_err()
        }

        fn said(&self) -> String {
            self.said.recv_timeout(SOON).unwrap()
        }

        fn ends(&mut self) -> Result<(), String> {
            let _ = self.stops.send(());
            self.bach.take().unwrap().join().unwrap();
            self.program.take().unwrap().join().unwrap()
        }
    }

    fn warns(title: &str, replaces: u32, urgency: u8) -> Asked {
        Asked::Warns {
            title: title.to_string(),
            replaces,
            urgency,
            stays: urgency == 2,
        }
    }

    const ONE_MINUTE: &str = "sleep-on-battery-after-minutes 1";

    #[test]
    fn an_unused_laptop_sleeps_on_battery_and_again_after_a_wake_up_that_nobody_used() {
        let mut laptop = Laptop::with(ONE_MINUTE, 80);
        assert_eq!(laptop.asked(), Asked::Sleep);
        assert_eq!(
            laptop.said(),
            "nobody uses the computer, so it goes to sleep"
        );
        laptop.slept.store(3_600, Ordering::Release);
        assert_eq!(laptop.asked(), Asked::Sleep);
        assert_eq!(laptop.ends(), Ok(()));
    }

    #[test]
    fn a_laptop_that_someone_uses_stays_awake() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        laptop.in_use.store(true, Ordering::Release);
        laptop.saves(ONE_MINUTE);
        assert!(laptop.is_quiet());
        laptop.in_use.store(false, Ordering::Release);
        assert_eq!(laptop.asked(), Asked::Sleep);
    }

    #[test]
    fn someone_who_comes_back_while_logind_thinks_keeps_the_laptop_awake() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        laptop.while_logind_thinks(|| laptop.uses());
        assert!(laptop.is_quiet());
    }

    #[test]
    fn a_charger_that_comes_while_logind_thinks_keeps_the_laptop_awake() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        laptop.while_logind_thinks(|| laptop.charger(true));
        assert!(laptop.is_quiet());
    }

    #[test]
    fn another_console_that_comes_while_logind_thinks_keeps_the_laptop_awake() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        laptop.while_logind_thinks(|| laptop.standing.lock().unwrap().active = false);
        assert!(laptop.is_quiet());
    }

    #[test]
    fn on_the_charger_nothing_sleeps_until_the_file_says_so() {
        let laptop = Laptop::with(ONE_MINUTE, 80);
        laptop.charger(true);
        while laptop.asked.recv_timeout(A_WHILE).is_ok() {}
        assert!(laptop.is_quiet());
        laptop.saves("sleep-on-charger-after-minutes 1");
        assert_eq!(laptop.asked(), Asked::Sleep);
    }

    #[test]
    fn a_program_that_asked_logind_for_no_sleep_is_waited_for() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        let word = str::to_string;
        laptop.standing.lock().unwrap().inhibitors = vec![(
            word("sleep"),
            word("pacman"),
            word("updating"),
            word("block"),
            1000,
            42,
        )];
        laptop.saves(ONE_MINUTE);
        assert_eq!(laptop.said(), "pacman keeps it awake: updating");
        assert!(laptop.is_quiet());
        assert!(laptop.said.try_recv().is_err());
        laptop.standing.lock().unwrap().active = false;
        laptop.standing.lock().unwrap().inhibitors.clear();
        assert_eq!(
            laptop.said(),
            "another session is in front, so the computer stays awake"
        );
        laptop.standing.lock().unwrap().active = true;
        assert_eq!(laptop.asked(), Asked::Sleep);
    }

    #[test]
    fn an_empty_battery_warns_three_times_and_then_the_laptop_sleeps_whoever_keeps_it_awake() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 15);
        laptop.standing.lock().unwrap().active = false;
        assert_eq!(laptop.asked(), warns("Battery at 15%", 0, 1));
        laptop.battery(5);
        assert_eq!(laptop.asked(), warns("Battery at 5%", 7, 2));
        assert!(laptop.is_quiet());
        laptop.battery(3);
        let last = "Battery at 3%: going to sleep in one minute";
        assert_eq!(laptop.asked(), warns(last, 7, 2));
        assert_eq!(laptop.asked(), Asked::Sleep);
        laptop.slept.store(3_600, Ordering::Release);
        assert_eq!(laptop.asked_beside_sleep(), warns(last, 7, 2));
        laptop.charger(true);
        assert_eq!(laptop.asked_beside_sleep(), Asked::TakesBack(7));
        assert!(laptop.is_quiet());
    }

    #[test]
    fn a_warning_that_no_program_shows_is_said_once_and_tried_again() {
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        laptop.standing.lock().unwrap().shows = false;
        laptop.battery(10);
        assert!(laptop.said().starts_with("no program shows notifications"));
        assert!(laptop.is_quiet());
        assert!(laptop.said.try_recv().is_err());
        laptop.standing.lock().unwrap().shows = true;
        assert_eq!(laptop.asked(), warns("Battery at 10%", 0, 1));
    }

    #[test]
    fn the_profile_follows_the_charger_and_the_file() {
        let laptop = Laptop::with("profile-on-battery power-saver", 80);
        let takes = |profile: &str| {
            assert_eq!(laptop.asked(), Asked::Takes(profile.to_string()));
            assert_eq!(laptop.said(), format!("the power profile is now {profile}"));
        };
        takes("power-saver");
        laptop.charger(true);
        takes("balanced");
        laptop.saves("profile-on-charger performance");
        takes("performance");
        laptop.saves("profile-on-charger performance\nbattery-low 20");
        assert!(laptop.is_quiet());
        laptop.standing.lock().unwrap().offers = false;
        laptop.charger(false);
        let why = laptop.said();
        assert!(why.starts_with("the power profile stays as it is"), "{why}");
        assert!(laptop.is_quiet());
        assert!(laptop.said.try_recv().is_err());
        laptop.standing.lock().unwrap().offers = true;
        takes("balanced");
    }

    #[test]
    fn a_new_profile_goes_by_the_charger_as_it_is_now() {
        let laptop = Laptop::whole("profile-on-battery balanced", 80, true, SELDOM);
        assert_eq!(laptop.asked(), Asked::Takes("balanced".to_string()));
        laptop.charger(true);
        laptop.saves("profile-on-battery performance\nprofile-on-charger power-saver");
        assert_eq!(laptop.asked(), Asked::Takes("power-saver".to_string()));
    }

    #[test]
    fn the_screen_is_darker_on_battery_and_gets_its_brightness_back() {
        let laptop = Laptop::with("dim-on-battery-to 0", 80);
        laptop.lights();
        laptop.saves("dim-on-battery-to 70");
        assert_eq!(laptop.asked(), Asked::Lights(280));
        laptop.charger(true);
        assert_eq!(laptop.asked(), Asked::Lights(400));
        assert!(laptop.is_quiet());
    }

    #[test]
    fn the_charge_is_limited_when_the_file_says_so_and_only_where_upower_can() {
        let laptop = Laptop::with("charge-limit yes", 80);
        laptop.in_use.store(true, Ordering::Release);
        laptop.lights();
        let has = |devices: &[&'static str], limited| {
            let mut standing = laptop.standing.lock().unwrap();
            (standing.devices, standing.limited) = (devices.to_vec(), limited);
        };
        let says = |why: &str| {
            let said = laptop.said();
            let differs = format!("the charging limit is not as power.kdl says: {why}");
            assert!(said.starts_with(&differs), "{said}");
            assert!(laptop.is_quiet());
            assert!(laptop.said.try_recv().is_err(), "it is said once");
        };
        assert_eq!(laptop.asked(), Asked::Limits(true));
        laptop.saves("dim-on-battery-to 70");
        assert_eq!(laptop.asked(), Asked::Lights(280));
        laptop.saves("charge-limit yes");
        assert_eq!(laptop.asked(), Asked::Lights(400));
        assert!(laptop.is_quiet(), "it is limited already");
        has(&[BATTERY], None);
        laptop.saves("charge-limit no");
        assert!(laptop.is_quiet());
        assert!(laptop.said.try_recv().is_err(), "nothing limits it");
        laptop.saves("charge-limit yes");
        says("UPower cannot change it here");
        has(&[BATTERY, UNPLUGGED], None);
        says(GONE);
        has(&[BATTERY], Some(false));
        assert_eq!(laptop.asked(), Asked::Limits(true));
        laptop.saves("charge-limit no");
        assert_eq!(laptop.asked(), Asked::Limits(false));
        has(&[REFUSES, BATTERY], Some(false));
        laptop.saves("charge-limit yes");
        assert_eq!(laptop.asked(), Asked::Limits(true), "the other one refuses");
        says(GONE);
    }

    #[test]
    fn what_works_on_this_computer_is_told_line_by_line() {
        let me = rustix::process::getuid().as_raw();
        let laptop = Laptop::with("sleep-on-battery-after-minutes 0", 80);
        let folder = &laptop.folder;
        let told = |bus: &str, uid: u32| {
            let buses = Buses {
                system: Some(format!("unix:path={}", folder.0.join(bus).display())),
                session: None,
            };
            works::told(&folder.0, &folder.0.join("processes"), &buses, uid)
        };
        let nothing = "sleep yes\nbattery none\ncharger yes\nwatts none\nprofile none\nprofiles none\nbacklight none\nlimit no upower\nlimit-at none\nlid none\nbutton system\nruns no";
        for silent in [&["GetAll", "EnumerateDevices"][..], &["GetAll"]] {
            laptop.standing.lock().unwrap().silent = silent;
            let asked = Instant::now();
            assert_eq!(told("bus", me), nothing);
            let waited = asked.elapsed();
            assert!(waited < Duration::from_secs(3), "the doctor waits 3 s");
        }
        laptop.standing.lock().unwrap().silent = &[];
        laptop.standing.lock().unwrap().offers = false;
        assert_eq!(told("bus", me), nothing);
        laptop.standing.lock().unwrap().offers = true;
        laptop.lights();
        for (name, word) in [
            ("type", "Battery"),
            ("status", "Discharging"),
            ("capacity", "83"),
            ("power_now", "9400000"),
        ] {
            folder.put(&format!("power_supply/BAT0/{name}"), word);
        }
        folder.put("input/input3/capabilities/sw", "0\n");
        folder.put("input/input4/capabilities/sw", "1 21\n");
        folder.put("processes/40/cmdline", "gdb\0/usr/bin/bach-power\0");
        folder.put("processes/41/cmdline", "/usr/bin/bach-power\0works\0");
        laptop.standing.lock().unwrap().inhibitors = ["handle-lid-switch", "handle-power-key"]
            .map(|what| {
                let [what, who, why, mode] = [what, "Bach", "", "block"].map(str::to_string);
                (what, who, why, mode, me, 42)
            })
            .to_vec();
        let whole = "battery 83\ncharger no\nwatts 9\nprofile balanced\nprofiles power-saver balanced\nbacklight yes\nlimit off\nlimit-at 80\nlid bach\nbutton bach\nruns";
        assert_eq!(told("bus", me), format!("sleep yes\n{whole} no"));
        folder.put("processes/42/cmdline", "/usr/bin/bach-power\0");
        assert_eq!(told("bus", me), format!("sleep yes\n{whole} yes"));
        let decided_by = |who: &str| whole.replace("bach\n", &format!("{who}\n"));
        let without_a_bus = decided_by("unknown").replace("profile balanced", "profile none");
        let without_a_bus = without_a_bus.replace("power-saver balanced", "none");
        let without_a_bus = without_a_bus.replace("off\nlimit-at 80", "no upower\nlimit-at none");
        assert_eq!(
            told("bus", me + 1),
            format!("sleep yes\n{} no", decided_by("system")),
            "somebody else"
        );
        assert_eq!(
            told("no-bus", me),
            format!("sleep no logind\n{without_a_bus} yes")
        );
        laptop.standing.lock().unwrap().limited = Some(true);
        for (devices, limit) in [
            ([MOUSE, BATTERY], "on\nlimit-at 80"),
            ([BATTERY, REFUSES], "off\nlimit-at none"),
            ([REFUSES, BATTERY], "off\nlimit-at none"),
            ([BATTERY, UNPLUGGED], "no upower\nlimit-at none"),
        ] {
            laptop.standing.lock().unwrap().devices = devices.to_vec();
            let whole = whole.replace("off\nlimit-at 80", limit);
            assert_eq!(told("bus", me), format!("sleep yes\n{whole} yes"));
        }
    }

    #[test]
    fn a_bach_in_a_window_puts_nothing_to_sleep() {
        let mut laptop = Laptop::whole(ONE_MINUTE, 3, false, OFTEN);
        let ended = laptop.program.take().unwrap().join().unwrap();
        let why = ended.unwrap_err();
        assert!(why.contains("not in a window"), "{why}");
        assert!(laptop.asked.try_recv().is_err());
    }
}
