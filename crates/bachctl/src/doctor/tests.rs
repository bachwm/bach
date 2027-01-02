mod around_the_lock;
mod reporting;

use crate::look::Look;
use bach_status::{
    Awake, Chosen, Drawing, Holder, Holding, LastUse, LockProgram, LockState, LockStatus, LockedBy,
    Login, Mark, ModeSeen, MonitorStatus, NoLock, OnLogin, Overdue, Prepared, ScreenStatus,
    Showing, Source, Stages, Standing, Status, Touch, Unheard, WayBack, What, Why, WmState,
    WmStatus, X11State, X11Status,
};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::time::Duration;

use super::machine::{Bach, Machine, Seen, Variables};
use super::settings::program_of;
use super::*;

const LOGIN_SETTINGS: &str = "/etc/greetd/config.toml";
const OF_OUR_LOGIN: &str = "# Written by `bachctl login setup`.\n\n[default_session]\ncommand = \"/usr/local/lib/bach/bach-login-start\"\nuser = \"greeter\"\n";
const PID: u32 = 700;
const LOCK: &str = "Lock and idle";
const NO_WAY_PAST: &str = "no way past the lock was found";
const ASKED: &str =
    "Bach asked its password guard and its own lock whether the next lock would work";
const BY_ITSELF: &str = "Bach asked nobody whether the next lock would work; the lock program checks the password by itself, so Bach cannot ask it beforehand, and wrong passwords and fingers are its own business; if it keeps failing, the settings let no other lock take its place";
const PLAIN: &str = "lock { program \"my-lock\"; contract \"plain\" }";
const FALLBACK: &str = "lock { program \"my-lock\"; contract \"plain\"; fallback yes }";
const GUARDED: &str = "lock { program \"my-lock\"; contract \"guarded 1\" }";
const OWN: &str = "lock { }";
const NEVER: &str = "lock none";
const UNASKED: &str = "no line";
const HANGS: &str = "hangs";
const RULES_OF_LOGIN: &str = "/etc/pam.d/login";
const COUNTED: &str = "auth required pam_faillock.so preauth\nauth [success=1 default=bad] pam_unix.so\nauth [default=die] pam_faillock.so authfail\n";
const NO_LOCK: &str = "version 1\nwindow-manager \"bach-wm\"\nemergency-terminal \"kitty\"\n";
const PROGRAMS: [&str; 15] = [
    "bachctl",
    "rofi",
    "bach",
    "bach-wm",
    "kitty",
    "my-lock",
    "pipewire",
    "wireplumber",
    "slurp",
    "Xwayland",
    "bach-xwayland-satellite",
    "gsettings",
    "busctl",
    "systemctl",
    "qt6ct",
];
const OURS: &str = include_str!("../../../../share/xdg-desktop-portal/bach-portals.conf");
const CHOOSER: &str = include_str!("../../../../share/xdg-desktop-portal-wlr/Bach");
const AGENT: &str = "/usr/lib/mate-polkit/polkit-mate-authentication-agent-1";
const CHOOSER_AT: &str = "/h/.config/xdg-desktop-portal-wlr/Bach";

fn words_of(command: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut is_quoted = false;
    for letter in command.chars() {
        match letter {
            '\'' => is_quoted = !is_quoted,
            ' ' if !is_quoted => words.push(String::new()),
            letter => words.last_mut().unwrap().push(letter),
        }
    }
    words
}

fn started(command: &str) -> String {
    let mut words = words_of(command);
    words[0] = format!("/usr/bin/{}", words[0]);
    started_as(&words[0], &words)
}

fn as_busctl_writes(word: &str) -> String {
    let letters = word.bytes().map(|letter| match letter {
        b'"' | b'\'' | b'\\' => format!("\\{}", char::from(letter)),
        b'\t' => "\\t".to_string(),
        b' '..=b'~' => char::from(letter).to_string(),
        other => format!("\\{other:03o}"),
    });
    format!("\"{}\"", letters.collect::<String>())
}

fn started_as(program: &str, words: &[String]) -> String {
    let program = as_busctl_writes(program);
    let count = words.len();
    let words: Vec<String> = words.iter().map(|word| as_busctl_writes(word)).collect();
    let words = words.join(" ");
    format!("a(sasbttttuii) 1 {program} {count} {words} false 0 0 0 0 0 0 0")
}

fn named(program: &str) -> LockProgram {
    LockProgram::Named(program.to_string())
}

fn instead_of(program: &str) -> LockProgram {
    LockProgram::StandsInFor(program.to_string())
}

fn misfits(how: &str) -> Option<Prepared> {
    Some(Prepared::Misfits(how.to_string()))
}

fn asks(name: &str, process: i32) -> Holder {
    Holder {
        name: Some(name.to_string()),
        program: None,
        process: Some(process),
        why: Why::Asks,
    }
}

fn hears_instead(name: &str, process: i32) -> Unheard {
    Unheard::Another {
        name: Some(name.to_string()),
        process: Some(process),
    }
}

fn usual() -> Status {
    let mode = ModeSeen {
        width: 1920,
        height: 1080,
        refresh_mhz: 60_000,
    };
    Status {
        version: bach_version::line(),
        card: Some("/dev/dri/card1".to_string()),
        card_passed_over: None,
        other_cards: Vec::new(),
        drawing: Some(Drawing {
            chosen: Chosen::Gpu("Mesa Intel".to_string()),
            by_the_cpu: 0,
        }),
        session: "active".to_string(),
        settings: Standing {
            source: Source::File,
            ..Standing::default()
        },
        monitors: vec![MonitorStatus {
            connector: 1,
            other_card: None,
            showing: Showing::Lit(mode),
            best: None,
            failures: 0,
            why: None,
        }],
        wayland: Some(("wayland-2".to_string(), 3)),
        black_box: Some(("/h/.local/state/bach".to_string(), 0)),
        main_loop: Some((0, Duration::ZERO)),
        locker: Some(LockStatus {
            program: Some(named("my-lock")),
            left: 5,
            key: Some("Ctrl+Alt+Shift+l".to_string()),
            after: Some(Duration::from_secs(300)),
            ..LockStatus::default()
        }),
        wm: Some(WmStatus {
            state: WmState::InControl { for_ms: 9_000 },
            program: None,
            next: None,
            process: None,
            failures: 0,
            starter: true,
        }),
        x11: Some(X11Status {
            display: ":2".to_string(),
            program: "bach-xwayland-satellite".to_string(),
            state: X11State::Waiting,
            failures: 0,
        }),
        ..Status::default()
    }
}

struct Fake {
    root: PathBuf,
    status: Option<Result<Status, String>>,
    unclear: Option<String>,
    asked: Option<Result<String, String>>,
    block: String,
    environ: Vec<(&'static str, String)>,
    uid: u32,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Fake {
    fn new() -> Fake {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("bachctl-doctor-{}-{count}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Fake {
            root,
            status: Some(Ok(usual())),
            unclear: None,
            asked: Some(Ok(BY_ITSELF.to_string())),
            block: PLAIN.to_string(),
            environ: vec![
                ("HOME", "/h".to_string()),
                ("PATH", "/usr/bin".to_string()),
                ("XDG_RUNTIME_DIR", "/run/me".to_string()),
                ("XDG_VTNR", "1".to_string()),
                ("BACH_SOCKET", "/run/me/bach-wayland-2.sock".to_string()),
            ],
            uid: rustix::process::getuid().as_raw(),
        }
    }

    fn healthy() -> Fake {
        let fake = Fake::new();
        fake.put(
            "/etc/os-release",
            "NAME=x\nID=endeavouros\nID_LIKE=\"arch\"\n",
        );
        fake.saves(PLAIN);
        for name in PROGRAMS {
            fake.tool(name, "exit 0");
        }
        fake.works("sleep yes\\nbattery none\\nlid none\\nbutton system");
        let services = "/usr/share/dbus-1/services/org.freedesktop";
        fake.put(&format!("{services}.portal.Desktop.service"), "");
        fake.put(
            &format!("{services}.impl.portal.desktop.wlr.service"),
            "[D-BUS Service]\nExec=/usr/lib/wlr\n",
        );
        fake.put(
            "/usr/lib/wlr",
            "zwlr_screencopy_manager_v1 ext_image_copy_capture_manager_v1",
        );
        for name in ["wlr", "gtk"] {
            fake.put(
                &format!("/usr/share/xdg-desktop-portal/portals/{name}.portal"),
                "",
            );
        }
        fake.put("/h/.local/share/xdg-desktop-portal/bach-portals.conf", OURS);
        fake.put(CHOOSER_AT, CHOOSER);
        fake.put("/dev/dri/renderD128", "");
        fake.put("/usr/share/themes/adw-gtk3-dark/gtk-3.0/gtk.css", "");
        fake.put("/usr/share/icons/Papirus/index.theme", "");
        fake.put("/usr/share/icons/Bibata/cursors/arrow", "");
        fake.themes("prefer-dark", "adw-gtk3-dark");
        fake.busctl("echo 'v v u 1'");
        fake.passwd("me P 2026-12-01 0 99999 7 -1");
        fake.accounts(&["root:x:9999", &format!("me:x:{}", fake.uid)]);
        fake.starts_consoles_up_to(6);
        fake.put(RULES_OF_LOGIN, COUNTED);
        fake.systemd("wayland-2", "active", "");
        fake.put(LOGIN_SETTINGS, OF_OUR_LOGIN);
        fake.units(["inactive", "disabled"], "greetd", &[]);
        fake.box_says("1 0 start bach --tty #00000000\n2 60000 remark fine #00000000\n");
        fake.process(PID, &["bach", "--tty"], "/usr/bin/bach");
        fake.below(PID, 1);
        fake.process(701, &["/usr/bin/pipewire"], "/usr/bin/pipewire");
        fake.process(702, &["/usr/bin/wireplumber"], "/usr/bin/wireplumber");
        fake.put("/run/me/pulse/native", "");
        fake.put("/usr/share/polkit-1/actions/x.policy", "");
        fake.process(704, &[AGENT], AGENT);
        fake
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.root.join(path.trim_start_matches('/'));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn take(&self, path: &str) {
        fs::remove_file(self.root.join(path.trim_start_matches('/'))).unwrap();
    }

    fn tool(&self, name: &str, does: &str) {
        self.program(&format!("/usr/bin/{name}"), does);
    }

    fn works(&self, told: &str) {
        let answer = format!("[ \"$1\" = works ] && printf '{told}\\n'");
        self.tool("bach-power", &answer);
    }

    fn that_locks_nothing() -> Fake {
        let mut fake = Fake::healthy();
        fake.has(NEVER);
        fake.does_not_lock("`lock none` in config.kdl or safe mode switches that off");
        fake
    }

    fn does_not_lock(&mut self, why: &str) {
        let status = self.now();
        status.locker = None;
        status.does_not_lock = Some(NoLock::Because(why.to_string()));
    }

    fn now(&mut self) -> &mut Status {
        self.status.as_mut().unwrap().as_mut().unwrap()
    }

    fn locker(&mut self) -> &mut LockStatus {
        self.now().locker.as_mut().unwrap()
    }

    fn saves(&self, block: &str) {
        self.put("/h/.config/bach/config.kdl", &format!("{NO_LOCK}{block}\n"));
    }

    fn goes_by(&mut self, block: &str) {
        self.block = block.to_string();
    }

    fn has(&mut self, block: &str) {
        self.saves(block);
        self.goes_by(block);
    }

    fn locks(&mut self, minutes: u64, program: LockProgram) {
        self.stands(|lock| {
            lock.after = (minutes > 0).then(|| Duration::from_secs(60 * minutes));
            lock.program = Some(program);
        });
    }

    fn stands(&mut self, change: impl FnOnce(&mut LockStatus)) {
        self.status = Some(Ok(usual()));
        change(self.locker());
    }

    fn locks_with_ours() -> Fake {
        let mut fake = Fake::healthy();
        fake.has_our_lock();
        fake.has(OWN);
        fake.locks(5, LockProgram::Own);
        fake.asked = Some(Ok(ASKED.to_string()));
        fake
    }

    fn checked(&self) -> (bool, String) {
        let checked = lock_checked(&self.machine());
        (checked.is_well(), checked.text())
    }

    fn of_the_lock(&self) -> Vec<Finding> {
        let machine = self.machine();
        of_the_lock(&machine, &settings::read(&machine)).1
    }

    fn says_of_the_lock_itself(&self) -> Vec<(Verdict, String)> {
        let found = self.of_the_lock().into_iter();
        let found = found.map(|found| (found.verdict, found.says));
        found
            .filter(|(_, says)| !says.starts_with(NO_WAY_PAST))
            .collect()
    }

    fn after_the_next_login(&self) -> Vec<(Verdict, String)> {
        let label = self.status.as_ref().map_or("", |_| LATER);
        let found = self.says_of_the_lock_itself().into_iter();
        let later = found
            .filter_map(|(verdict, says)| Some((verdict, says.strip_prefix(label)?.to_string())));
        later.collect()
    }

    fn lock_group(&self) -> Vec<Finding> {
        let mut groups = self.report().groups.into_iter();
        let found = groups.find(|group| group.name == "Lock and idle");
        found.unwrap().findings
    }

    fn has_our_lock(&self) {
        self.put("/usr/lib/pam.d/bach-lock", "");
        for (program, _) in PROGRAMS_OF_OUR_LOCK {
            self.tool(program, "");
        }
    }

    fn program(&self, path: &str, does: &str) {
        let path = self.root.join(path.trim_start_matches('/'));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let written = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "printf '#!/bin/sh\\n%s\\n' \"$2\" > \"$1\" && chmod 755 \"$1\"",
                "sh",
            ])
            .arg(path)
            .arg(does)
            .status();
        assert!(written.unwrap().success());
    }

    fn themes(&self, scheme: &str, gtk: &str) {
        self.tool(
            "gsettings",
            &format!(
                "case $3 in color-scheme) echo \"'{scheme}'\";; gtk-theme) echo \"'{gtk}'\";; icon-theme) echo \"'Papirus'\";; cursor-theme) echo \"'Bibata'\";; esac"
            ),
        );
    }

    fn systemd(&self, display: &str, target: &str, failed: &str) {
        self.tool(
            "systemctl",
            &format!(
                "case $1 in show) cd \"${{0%/usr/bin/systemctl}}/units\" && shift 3 && cat \"$@\"; exit;; esac; case $2 in show-environment) echo WAYLAND_DISPLAY={display}; echo XDG_CURRENT_DESKTOP=Bach;; show) echo {target};; list-units) echo '{failed}';; esac"
            ),
        );
    }

    fn unit(&self, id: &str, state: [&str; 2], command: &str) {
        let [active, enabled] = state;
        self.put(
            &format!("/units/{id}"),
            &format!(
                "\nId={id}\nLoadState=loaded\nActiveState={active}\nUnitFileState={enabled}\n"
            ),
        );
        self.unit_starts(id, &started(command));
    }

    fn unit_starts(&self, id: &str, said: &str) {
        let id = id
            .replace('@', "_40")
            .replace('-', "_2d")
            .replace('.', "_2e");
        self.put(&format!("/started/{id}"), &format!("{said}\n"));
    }

    fn busctl(&self, does: &str) {
        let command = "org.freedesktop.systemd1.Service ExecStart";
        self.tool(
            "busctl",
            &format!(
                "case $1 in get-property) [ \"$2 $4 $5\" = 'org.freedesktop.systemd1 {command}' ] && case $3 in /org/freedesktop/systemd1/unit/*) read -r said < \"${{0%/usr/bin/busctl}}/started/${{3##*/}}\"; [ \"$said\" = {HANGS} ] && echo hung >> \"${{0%/usr/bin/busctl}}/hung\" && exec sleep 60; printf '%s\\n' \"$said\"; exit;; esac; exit 1;; esac; case \"$*\" in *AvailableSourceTypes) echo 'u 3'; exit;; *NameHasOwner*) echo 'b true'; exit;; esac; {does}"
            ),
        );
    }

    fn unit_is_also(&self, id: &str, name: &str) {
        let link = self.root.join("units").join(name);
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(id, link).unwrap();
    }

    fn units(&self, debug_shell: [&str; 2], login_screen: &str, by_itself: &[u32]) {
        self.unit("debug-shell.service", debug_shell, "sh");
        match login_screen {
            "" => self.put(
                "/units/its.service",
                "\nId=display-manager.service\nLoadState=not-found\nActiveState=inactive\n",
            ),
            command => self.unit("its.service", ["active", "enabled"], command),
        }
        self.unit_is_also("its.service", "display-manager.service");
        for number in 1..=12 {
            let command = match by_itself.contains(&number) {
                true => "agetty --autologin me --noclear - ${TERM}",
                false => "agetty --noreset --noclear - ${TERM}",
            };
            let active = if number == 1 { "active" } else { "inactive" };
            let id = format!("getty@tty{number}.service");
            self.unit(&id, [active, "enabled"], command);
            self.unit_is_also(&id, &format!("autovt@tty{number}.service"));
        }
    }

    fn unit_says(&self, id: &str, name: &str, value: &str) {
        let file = format!("/units/{id}");
        let told = fs::read_to_string(self.root.join(file.trim_start_matches('/'))).unwrap();
        let name = format!("{name}=");
        let said = told.lines().filter(|line| line.starts_with(&name));
        assert_eq!(said.count(), 1, "{id} says {name}");
        let lines = told.lines().filter_map(|line| {
            if !line.starts_with(&name) {
                return Some(format!("{line}\n"));
            }
            (!value.is_empty()).then(|| format!("{name}{value}\n"))
        });
        self.put(&file, &lines.collect::<String>());
    }

    fn console_starts(&self, number: u32, command: &str) {
        self.unit_starts(&format!("getty@tty{number}.service"), &started(command));
    }

    fn starts_consoles_up_to(&self, last: u32) {
        self.tool(
            "loginctl",
            &format!("[ \"$*\" = 'show-session --property=NAutoVTs' ] && echo NAutoVTs={last}"),
        );
    }

    fn accounts(&self, accounts: &[&str]) {
        let lines = accounts
            .iter()
            .map(|account| format!("{account}:100::/h:/bin/zsh\n"));
        self.put("/etc/passwd", &lines.collect::<String>());
    }

    fn passwd(&self, says: &str) {
        self.tool("passwd", &format!("[ \"$1\" = -S ] && echo '{says}'"));
    }

    fn below(&self, pid: u32, parent: u32) {
        let told = format!("Name:\tx\nPid:\t{pid}\nPPid:\t{parent}\nTracerPid:\t0\n");
        self.put(&format!("/proc/{pid}/status"), &told);
    }

    fn box_says(&self, text: &str) {
        self.put("/h/.local/state/bach/blackbox", text);
    }

    fn process(&self, pid: u32, words: &[&str], exe: &str) {
        self.put(&format!("/proc/{pid}/cmdline"), &words.join("\0"));
        let environ: Vec<String> = self
            .environ
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        self.put(&format!("/proc/{pid}/environ"), &environ.join("\0"));
        let link = self.root.join(format!("proc/{pid}/exe"));
        let _ = fs::remove_file(&link);
        symlink(exe, link).unwrap();
    }

    fn bach_knows(&mut self, name: &'static str, value: &str) {
        self.environ.push((name, value.to_string()));
        self.process(PID, &["bach", "--tty"], "/usr/bin/bach");
    }

    fn bach_knows_not(&mut self, name: &str) {
        self.environ.retain(|(known, _)| *known != name);
        self.process(PID, &["bach", "--tty"], "/usr/bin/bach");
    }

    fn report(&self) -> Report {
        examined(&self.machine())
    }

    fn machine(&self) -> Machine {
        let own: Variables = [
            ("HOME", "/h"),
            ("PATH", "/usr/bin"),
            ("XDG_RUNTIME_DIR", "/run/me"),
            ("XDG_VTNR", "1"),
        ]
        .into_iter()
        .map(|(name, value)| (name.into(), value.into()))
        .collect();
        let bach = match (&self.unclear, &self.status) {
            (Some(why), _) => Bach::Unclear(why.clone()),
            (None, Some(status)) => Bach::Runs(Box::new(Seen {
                pid: PID,
                socket: PathBuf::from("/run/me/bach-wayland-2.sock"),
                status: status.clone().map(|status| Status {
                    lock_line: Some(self.block.clone()),
                    ..status
                }),
                asked: self.asked.clone(),
            })),
            (None, None) => Bach::RunsNot,
        };
        Machine::new(self.root.clone(), own, self.uid, bach)
    }

    fn finds(&self, group: &str, verdict: Verdict, says: &str, fix: &str) {
        let report = self.report();
        let found = report
            .groups
            .iter()
            .filter(|one| one.name == group)
            .flat_map(|one| &one.findings)
            .any(|finding| {
                finding.verdict == verdict
                    && finding.says.contains(says)
                    && finding.fix.as_deref().unwrap_or_default().contains(fix)
            });
        assert!(
            found,
            "no {verdict:?} {says:?} with {fix:?} in:\n{}",
            report.text()
        );
    }

    fn says_nothing_of(&self, says: &str) {
        let text = self.report().text();
        assert!(!text.contains(says), "{says:?} is in:\n{text}");
    }
}

#[test]
fn a_healthy_machine_has_no_warning_and_no_problem() {
    let fake = Fake::healthy();
    let report = fake.report();
    let text = report.text();
    assert_eq!(report.count(Verdict::Problem), 0, "{text}");
    assert_eq!(report.count(Verdict::Warning), 0, "{text}");
    assert!(!report.has_problems());
    assert!(
        text.ends_with("0 problems, 0 warnings, 0 not checked\n"),
        "{text}"
    );
    assert_eq!(report.groups.len(), 10);
    assert!(report.groups.iter().all(|group| !group.findings.is_empty()));
}

#[test]
fn without_a_running_bach_the_rest_is_still_checked() {
    let mut fake = Fake::healthy();
    fake.status = None;
    let report = fake.report();
    assert!(!report.has_problems(), "{}", report.text());
    fake.finds("Bach itself", Verdict::NotChecked, "no Bach runs now", "");
    fake.finds("Session", Verdict::NotChecked, "no Bach runs", "");
    fake.finds("X11 apps", Verdict::NotChecked, "no Bach runs", "");
    fake.says_nothing_of("X11 can open");
    fake.finds("Graphics", Verdict::NotChecked, "no Bach runs", "");
    fake.finds(
        "Screen sharing",
        Verdict::Fine,
        "xdg-desktop-portal-wlr is installed",
        "",
    );
}

#[test]
fn an_empty_machine_is_looked_at_to_the_end() {
    let mut fake = Fake::new();
    fake.status = None;
    fs::create_dir_all(&fake.root).unwrap();
    let report = fake.report();
    assert!(report.has_problems());
    assert!(report.groups.iter().all(|group| !group.findings.is_empty()));
}

#[test]
fn mistakes_in_each_settings_file_are_told_with_their_place() {
    let fake = Fake::healthy();
    fake.put("/h/.config/bach/config.kdl", "version 1\nnonsense 3\n");
    fake.put("/h/.config/bach/wm.kdl", "version 1\ngapz 3\n");
    fake.put("/h/.config/bach/autoname.kdl", "version 1\nicons 3\n");
    fake.put("/h/.config/bach/power.kdl", "version 1\nbattery-low yes\n");
    fake.put("/h/.config/bach/theme.kdl", "version 1\nmode grey\n");
    for (name, checks) in [
        ("config.kdl", "bachctl config check"),
        ("wm.kdl", "bach-wm check"),
        ("autoname.kdl", "bach-wm-autoname check"),
        ("power.kdl", "bach-power check"),
        ("theme.kdl", "bach-theme check"),
    ] {
        fake.finds(
            "Settings files",
            Verdict::Problem,
            &format!("{name} cannot be used"),
            checks,
        );
        assert!(
            fake.report()
                .text()
                .contains(&format!("/h/.config/bach/{name}:2:"))
        );
    }
}

#[test]
fn the_theme_that_is_named_is_looked_at_too() {
    let fake = Fake::healthy();
    let aurora = include_str!("../../../../share/bach/themes/aurora.kdl");
    let finds = |verdict, text: &str| fake.finds("Settings files", verdict, text, "");
    fake.put("/h/.config/bach/themes/aurora.kdl", "version 1\n");
    finds(Verdict::Problem, "themes/aurora.kdl cannot be used");
    fake.put("/h/.config/bach/theme.kdl", "version 1\ntheme \"sand\"\n");
    finds(
        Verdict::Problem,
        "/usr/share/bach/themes/sand.kdl cannot be used",
    );
    fake.put("/usr/share/bach/themes/sand.kdl", aurora);
    finds(Verdict::Fine, "themes/sand.kdl has no mistakes");
    fake.put("/h/.config/bach/themes/sand.kdl", "version 1\n");
    finds(
        Verdict::Problem,
        "/h/.config/bach/themes/sand.kdl cannot be used",
    );
}

#[test]
fn what_only_bach_wm_itself_refuses_in_wm_kdl_counts_too() {
    let fake = Fake::healthy();
    fake.put("/h/.config/bach/wm.kdl", "version 1\n");
    fake.finds(
        "Settings files",
        Verdict::Fine,
        "wm.kdl has no mistakes",
        "",
    );
    fake.tool(
        "bach-wm",
        "test \"$1 $2\" = 'check /h/.config/bach/wm.kdl' && exit 1",
    );
    let refused = "`bach-wm check` refuses";
    fake.finds("Settings files", Verdict::Problem, refused, "");
    fake.tool("bach-wm", "exec sleep 60");
    fake.finds(
        "Settings files",
        Verdict::NotChecked,
        "whether `bach-wm` takes /h/.config/bach/wm.kdl: `bach-wm` did not answer",
        "",
    );
    fake.says_nothing_of(refused);
    fake.tool("bach-wm", "exit 1");
    fake.finds(
        "Settings files",
        Verdict::Problem,
        "`bach-wm check` refuses",
        "bach-wm check /h",
    );
}

#[test]
fn bach_wm_is_the_window_manager_that_bach_starts_without_a_line_or_a_file() {
    let fake = Fake::healthy();
    let file = "/h/.config/bach/config.kdl";
    let gone = "the window manager `bach-wm` is not installed";
    fake.put(
        "/h/.config/bach/wm.kdl",
        "version 1\nautostart \"swaync\"\n",
    );
    let takes_it_away = |fake: &Fake| fake.take("/usr/bin/bach-wm");
    fake.put(file, "version 1\n");
    fake.finds("Settings files", Verdict::Warning, "`swaync`", "");
    fake.says_nothing_of("not tiled");
    fake.take(file);
    fake.finds("Settings files", Verdict::Fine, "there is no /h/", "");
    fake.finds("Settings files", Verdict::Warning, "`swaync`", "");
    fake.says_nothing_of(gone);
    takes_it_away(&fake);
    fake.finds("Settings files", Verdict::Problem, gone, "install it");
    fake.put(file, "version 1\nwindow-manager none\n");
    fake.says_nothing_of(gone);
    fake.says_nothing_of("`swaync`");
}

#[test]
fn without_an_own_wm_kdl_the_default_one_is_looked_at() {
    let fake = Fake::healthy();
    let (own, default) = ("/h/.config/bach/wm.kdl", "/etc/xdg/bach/wm.kdl");
    fake.put(own, "version 1\n");
    fake.put(default, "version 1\nautostart \"swaync\"\n");
    fake.says_nothing_of("`swaync`");
    fake.take(own);
    fake.finds("Settings files", Verdict::Warning, "`swaync`", "");
    let fine = "/etc/xdg/bach/wm.kdl has no mistakes";
    fake.finds("Settings files", Verdict::Fine, fine, "");
    fake.put(default, "version 1\ngapz 3\n");
    let broken = "/etc/xdg/bach/wm.kdl cannot be used";
    let checks = "`bach-wm check /etc/xdg/bach/wm.kdl` checks it again";
    fake.finds("Settings files", Verdict::Problem, broken, checks);
}

#[test]
fn a_broken_wm_kdl_is_told_whatever_the_folder_is_called() {
    use std::os::unix::ffi::OsStringExt;
    let fake = Fake::new();
    let of = |name: &str, folder: &std::ffi::OsStr| {
        let file = fake.root.join(folder).join("bach/wm.kdl");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "version 1\ngapz 3\n").unwrap();
        let mut value = std::ffi::OsString::from("/");
        value.push(folder);
        let variables: Variables = [("HOME".into(), "/h".into()), (name.into(), value)].into();
        let machine = Machine::new(fake.root.clone(), variables, fake.uid, Bach::RunsNot);
        let findings = settings::findings(&machine, &settings::read(&machine));
        let is_it = |finding: &Finding| finding.says.ends_with("wm.kdl cannot be used");
        let found = findings.into_iter().find(is_it).unwrap();
        assert_eq!(found.verdict, Verdict::Problem);
        found.fix.unwrap()
    };
    let odd = std::ffi::OsString::from_vec(b"odd\xff".to_vec());
    assert!(of("XDG_CONFIG_HOME", &odd).contains("`bach-wm check` checks it again"));
    let fix = of("XDG_CONFIG_DIRS", "Konrad's own".as_ref());
    assert!(
        fix.contains(r"`bach-wm check '/Konrad'\''s own/bach/wm.kdl'` checks it again"),
        "{fix}"
    );
}

#[test]
fn wm_kdl_is_checked_by_the_bach_wm_that_bach_starts() {
    let fake = Fake::healthy();
    fake.put("/h/.config/bach/wm.kdl", "version 1\n");
    fake.put(
        "/h/.config/bach/config.kdl",
        "version 1\nwindow-manager \"/opt/bach-wm\"\n",
    );
    fake.finds(
        "Settings files",
        Verdict::NotChecked,
        "`/opt/bach-wm` is not installed",
        "",
    );
    fake.says_nothing_of("wm.kdl has no mistakes");
    fake.program("/opt/bach-wm", "exit 1");
    fake.finds(
        "Settings files",
        Verdict::Problem,
        "`/opt/bach-wm check` refuses",
        "/opt/bach-wm check /h",
    );
    fake.put(
        "/h/.config/bach/config.kdl",
        "version 1\nwindow-manager \"/opt/Bach Preview/bach-wm\"\n",
    );
    fake.program("/opt/Bach Preview/bach-wm", "exit 1");
    let refused = "`/opt/Bach Preview/bach-wm check` refuses";
    let fix = "run `'/opt/Bach Preview/bach-wm' check /h/.config/bach/wm.kdl`";
    fake.finds("Settings files", Verdict::Problem, refused, fix);
}

#[test]
fn bach_wm_beside_bach_counts_before_the_one_that_is_installed_unless_it_is_a_script() {
    let refused = "`bach-wm check` refuses";
    let gone = "the window manager `bach-wm` is not installed";
    let beside = "/opt/new/bach-wm";
    for runs in [false, true] {
        let mut fake = Fake::healthy();
        fake.put("/h/.config/bach/wm.kdl", "version 1\n");
        fake.put("/h/.config/bach/config.kdl", "version 1\n");
        fake.program("/opt/new/bach", "");
        if runs {
            fake.process(PID, &["bach", "--tty"], "/opt/new/bach");
        } else {
            fake.status = None;
            fake.take("/usr/bin/bach");
            symlink("../../opt/new/bach", fake.root.join("usr/bin/bach")).unwrap();
        }
        fake.tool("bach-wm", "exit 1");
        fake.program(beside, "exit 0");
        fake.finds("Settings files", Verdict::Problem, refused, "");
        fake.put(beside, "\x7fELF");
        let asked = "whether `/opt/new/bach-wm` takes /h/.config/bach/wm.kdl";
        fake.finds("Settings files", Verdict::NotChecked, asked, "");
        fake.says_nothing_of(refused);
        fake.take("/usr/bin/bach-wm");
        fake.finds("Settings files", Verdict::NotChecked, asked, "");
        fake.says_nothing_of(gone);
        fake.take(beside);
        fake.put(beside, "\x7fELF");
        fake.tool("bach-wm", "exit 1");
        fake.finds("Settings files", Verdict::Problem, gone, "install it");
        let unasked = "takes /h/.config/bach/wm.kdl: `bach-wm` is not installed";
        fake.finds("Settings files", Verdict::NotChecked, unasked, "");
        fake.says_nothing_of(refused);
        fake.take("/usr/bin/bach-wm");
        fake.program(beside, "exit 0");
        fake.finds("Settings files", Verdict::Problem, gone, "install it");
        fake.take(beside);
        fake.finds("Settings files", Verdict::Problem, gone, "install it");
    }
}

#[test]
fn a_window_manager_in_a_shell_command_that_is_not_installed_is_named() {
    let fake = Fake::healthy();
    let file = "/h/.config/bach/config.kdl";
    let line = "version 1\nwindow-manager \"sh\" \"-c\" \"exec my-wm\"\n";
    fake.tool("sh", "");
    fake.put(file, line);
    let gone = "the window manager `my-wm` is not installed";
    fake.finds("Settings files", Verdict::Problem, gone, "install it");
    fake.tool("my-wm", "");
    fake.says_nothing_of(gone);
}

#[test]
fn programs_that_the_settings_name_and_nobody_installed_are_told() {
    let fake = Fake::healthy();
    fake.put(
        "/h/.config/bach/wm.kdl",
        "version 1\nautostart \"swaync\"\nautostart \"sh\" \"-c\" \"exec waybar -c ~/x\"\nautostart \"kitty\"\nkeys {\n    bind \"Mod+x\" run \"wlogout\"\n    bind \"Mod+y\" run \"sh\" \"-c\" \"cd /tmp && ls\"\n}\n",
    );
    fake.finds(
        "Settings files",
        Verdict::Warning,
        "wm.kdl starts programs that are not installed: `swaync`, `waybar`",
        "autostart",
    );
    fake.finds(
        "Settings files",
        Verdict::Warning,
        "not installed: `wlogout`",
        "",
    );
    fake.take("/usr/bin/kitty");
    fake.finds(
        "Settings files",
        Verdict::Warning,
        "emergency terminal `kitty`",
        "",
    );
    fake.finds(
        "Settings files",
        Verdict::Problem,
        "no terminal can open",
        "",
    );
    fake.take("/usr/bin/bach-wm");
    fake.finds(
        "Settings files",
        Verdict::Problem,
        "window manager `bach-wm`",
        "",
    );
}

#[test]
fn only_programs_that_were_looked_for_are_called_installed() {
    let fake = Fake::healthy();
    let all = "the programs that wm.kdl starts are installed";
    fake.take("/usr/bin/my-lock");
    fake.finds(
        "Settings files",
        Verdict::Fine,
        "the window manager and the terminal are installed",
        "",
    );
    fake.put(
        "/h/.config/bach/wm.kdl",
        "version 1\nautostart \"sh\" \"-c\" \"$HOME/bin/start\"\n",
    );
    fake.finds(
        "Settings files",
        Verdict::NotChecked,
        "1 shell commands of wm.kdl",
        "",
    );
    fake.says_nothing_of(all);
    fake.put("/h/.config/bach/wm.kdl", "version 1\nautostart \"kitty\"\n");
    fake.finds("Settings files", Verdict::Fine, all, "");
}

#[test]
fn programs_are_looked_for_where_the_running_bach_looks() {
    let mut fake = Fake::healthy();
    fake.take("/usr/bin/my-lock");
    fake.program("/opt/x/my-lock", "");
    fake.finds(
        "Lock and idle",
        Verdict::Problem,
        "the lock program `my-lock` is not installed",
        "",
    );
    fake.bach_knows("PATH", "/opt/x:/usr/bin");
    fake.finds(
        "Lock and idle",
        Verdict::Fine,
        "Bach locks with `my-lock`, after 5 minutes",
        "",
    );
}

#[test]
fn the_program_of_a_command_is_found_behind_a_shell() {
    let home = std::path::Path::new("/h");
    let of = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
        program_of(&words, home)
    };
    let some = |name: &str| Some(name.to_string());
    assert_eq!(of(&["kitty", "-e", "x"]), some("kitty"));
    assert_eq!(
        of(&["sh", "-c", "exec ~/bin/keys.sh next"]),
        some("/h/bin/keys.sh")
    );
    assert_eq!(
        of(&["sh", "-c", "wpctl set && notify-send x"]),
        some("wpctl")
    );
    assert_eq!(of(&["sh", "script.sh"]), some("sh"));
    for unclear in [
        "cd /x && y",
        "A=1 y",
        "$HOME/y",
        "(y)",
        "exec",
        "./y",
        "~other/y",
        "",
    ] {
        assert_eq!(of(&["sh", "-c", unclear]), None, "{unclear}");
    }
}

#[test]
fn the_advice_for_config_kdl_is_what_bach_reads() {
    let mut fake = Fake::that_locks_nothing();
    fake.put(
        "/h/.config/bach/config.kdl",
        "version 1\nwindow-manager none\n",
    );
    fake.finds(
        "Settings files",
        Verdict::Warning,
        "`window-manager none`, so windows are not tiled",
        "take that line out",
    );
    fake.saves(NEVER);
    let nothing = "nothing locks the screen by itself: config.kdl says `lock none`";
    let fix = "take that line out, and Bach locks with its own lock screen";
    fake.finds("Lock and idle", Verdict::Warning, nothing, fix);
    fake.now().on_login = Some(OnLogin::Stays("gone".to_string()));
    let left = "lock: the login screen may still have an earlier picture: gone";
    fake.finds("Lock and idle", Verdict::Warning, left, "");
    fake.finds("Lock and idle", Verdict::Warning, nothing, fix);
}

#[test]
fn what_bach_says_below_an_open_lock_is_a_warning() {
    let mut fake = Fake::healthy();
    let says = |trouble: &str| Some(Prepared::Fits(vec![trouble.to_string()]));
    let elsewhere = Login {
        session: "7".to_string(),
        console: Some(3),
    };
    let none = OnLogin::Lacks("the lock program gave none".to_string());
    let stays = OnLogin::Stays("the folder cannot be removed".to_string());
    let of_the_lock = |change: &dyn Fn(&mut LockStatus)| {
        let mut status = usual();
        change(status.locker.as_mut().unwrap());
        status
    };
    for (status, line) in [
        (
            of_the_lock(&|lock| lock.elsewhere = vec![elsewhere.clone()]),
            "lock: when Bach last looked, these logins of yours did not say that they are locked: console 3",
        ),
        (
            of_the_lock(&|lock| lock.prepared = says("no font")),
            "lock: `my-lock` says: no font",
        ),
        (
            of_the_lock(&|lock| lock.stands_in = says("no wallpaper")),
            "lock: Bach's own lock says: no wallpaper",
        ),
        (
            of_the_lock(&|lock| lock.stands_in = misfits("could not start: gone")),
            "lock: Bach's own lock could not stand in for `my-lock`, because it could not start: gone",
        ),
        (
            Status {
                on_login: Some(none.clone()),
                ..usual()
            },
            "lock: the login screen does not get its picture: the lock program gave none",
        ),
        (
            Status {
                on_login: Some(stays.clone()),
                ..usual()
            },
            "lock: the login screen may still have an earlier picture: the folder cannot be removed",
        ),
        (
            Status {
                monitors_on_login: Some(none),
                ..usual()
            },
            "lock: the login screen does not get the places of the monitors: the lock program gave none",
        ),
        (
            Status {
                monitors_on_login: Some(stays),
                ..usual()
            },
            "lock: the login screen may still have earlier places of the monitors: the folder cannot be removed",
        ),
    ] {
        fake.status = Some(Ok(status));
        fake.finds("Lock and idle", Verdict::Warning, line, "");
    }
}

#[test]
fn a_lock_program_that_would_fail_is_a_problem_only_when_nothing_stands_in() {
    let mut fake = Fake::healthy();
    fake.stands(|lock| lock.prepared = misfits("could not start: gone"));
    let fails =
        "locks it, but its lock program `my-lock` would fail, because it could not start: gone";
    fake.finds("Lock and idle", Verdict::Problem, fails, "");
    fake.locker().program = Some(instead_of("my-lock"));
    let stands_in = "locks it with Bach's own lock, because its lock program `my-lock` would fail: it could not start: gone";
    fake.finds("Lock and idle", Verdict::Warning, stands_in, "");
}

#[test]
fn a_lock_that_would_fail_or_be_stood_in_for_leads_and_is_not_called_the_one_bach_uses() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(GUARDED);
    let fits = &fake.lock_group()[0];
    assert_eq!(fits.verdict, Verdict::Fine);
    assert!(fits.says.starts_with("Bach locks with `my-lock`, "));
    let how = "did not say within 10 s what it speaks";
    let ways = "open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it";
    let ours = format!(
        "{ways} with Bach's own lock, because its lock program `my-lock` would fail: it {how}"
    );
    let fails = format!("{ways}, but its lock program `my-lock` would fail, because it {how}");
    let held = "locked by Bach's own lock, which stands in for `my-lock`, 5 restarts are left; its key is Ctrl+Alt+Shift+l";
    for (program, state, verdict, line) in [
        (
            named("my-lock"),
            LockState::Ready,
            Verdict::Problem,
            &fails[..],
        ),
        (
            instead_of("my-lock"),
            LockState::Held,
            Verdict::Warning,
            held,
        ),
        (
            instead_of("my-lock"),
            LockState::Ready,
            Verdict::Warning,
            &ours,
        ),
    ] {
        fake.stands(|lock| {
            lock.program = Some(program);
            lock.state = state;
            lock.prepared = misfits(how);
        });
        let first = &fake.lock_group()[0];
        assert_eq!(first.says, format!("lock: {line}"));
        assert_eq!(first.verdict, verdict);
        fake.says_nothing_of("Bach locks with");
    }
    let sure = "lock: no app can hold it off";
    fake.says_nothing_of(sure);
    fake.locker().no_app_holds = true;
    fake.finds("Lock and idle", Verdict::Fine, sure, "");
    fake.says_nothing_of("Bach locks with");
}

const ASLEEP: &str = "by itself only when the machine sleeps";
const OTHER: &str = "Bach goes by other settings for the lock than config.kdl has";
const LATER: &str = "after the next login: ";

#[test]
fn the_lock_that_bach_uses_is_named_with_its_time_whether_bach_runs_or_not() {
    let mut fake = Fake::healthy();
    let first = |fake: &Fake| fake.lock_group().remove(0);
    let quoted = PLAIN.replace("\"my-lock\"", "\"/opt/my bin/lock.sh\" \"-x\"");
    let never = PLAIN.replace("contract", "after-minutes 0; contract");
    let ticks = PLAIN.replace(
        "\"my-lock\"",
        r#""sh" "-c" "i=`hostname`; exec my-lock \"$i\"""#,
    );
    let told = r#"sh -c "i=\u{60}hostname\u{60}; exec my-lock \"$i\"""#;
    let told_and_when = format!("`{told}`, after 5 minutes without use");
    fake.tool("sh", "");
    fake.program("/opt/my bin/lock.sh", "");
    fake.has_our_lock();
    for (block, minutes, program, says, brief) in [
        (
            PLAIN,
            5,
            named("my-lock"),
            "`my-lock`, after 5 minutes without use",
            "my-lock, after 5 minutes without use",
        ),
        (
            &quoted,
            5,
            named("\"/opt/my bin/lock.sh\" -x"),
            "`\"/opt/my bin/lock.sh\" -x`, after 5 minutes without use",
            "lock.sh, after 5 minutes without use",
        ),
        (
            &ticks,
            5,
            named(told),
            &told_and_when,
            "sh, after 5 minutes without use",
        ),
        (
            &never,
            0,
            named("my-lock"),
            "`my-lock`, by itself only when the machine sleeps",
            "my-lock, by itself only when the machine sleeps",
        ),
        (
            OWN,
            5,
            LockProgram::Own,
            "its own lock screen, after 5 minutes without use",
            "Bach's own lock, after 5 minutes without use",
        ),
        (
            "lock { after-minutes 1; held-off-by nothing }",
            1,
            LockProgram::Own,
            "its own lock screen, after a minute without use, and no app can hold it off",
            "Bach's own lock, after a minute without use, and no app can hold it off",
        ),
    ] {
        fake.has(block);
        fake.locks(minutes, program);
        fake.locker().no_key = Some("no such key".to_string());
        fake.locker().no_app_holds = says.ends_with("hold it off");
        let runs = fake.status.clone();
        let silent = Some(Err("no answer in time".to_string()));
        for (status, label) in [(runs, ""), (silent, LATER), (None, "")] {
            fake.status = status;
            let found = first(&fake);
            assert_eq!(found.says, format!("{label}Bach locks with {says}"));
            assert_eq!(found.brief, Some(format!("{label}{brief}")));
            assert_eq!(found.verdict, Verdict::Fine);
            fake.says_nothing_of(OTHER);
        }
    }
    assert!(first(&fake).says.ends_with("no app can hold it off"));
    fake.saves(&never);
    assert!(first(&fake).says.ends_with(ASLEEP));
}

#[test]
fn the_lock_is_judged_by_the_block_that_bach_goes_by_and_not_by_the_one_in_the_file() {
    let mut fake = Fake::healthy();
    fake.tool("hyprlock", "");
    let hyprlock = |file: &str| {
        format!(
            "lock {{ program \"hyprlock\" \"-c\" \"{file}\"; contract \"plain\"; after-minutes 1 }}"
        )
    };
    let [old, new] = ["/h/old.conf", "/h/new.conf"].map(hyprlock);
    fake.goes_by(&old);
    fake.saves(&new);
    let locks = "Bach locks with `hyprlock -c /h/old.conf`, after a minute without use";
    fake.finds("Lock and idle", Verdict::Fine, locks, "");
    fake.finds("Lock and idle", Verdict::Warning, OTHER, "config reload");
    fake.says_nothing_of("new.conf");
    fake.goes_by(&new);
    let locks = "Bach locks with `hyprlock -c /h/new.conf`, after a minute without use";
    fake.finds("Lock and idle", Verdict::Fine, locks, "");
    fake.says_nothing_of(OTHER);
    fake.put("/h/.config/bach/config.kdl", "version 2\n");
    fake.finds("Lock and idle", Verdict::Fine, locks, "");
    let broken = "config.kdl cannot be used, so Bach goes by the settings for the lock that it had";
    let checks = "bachctl config check";
    fake.finds("Lock and idle", Verdict::Warning, broken, checks);
    fake.says_nothing_of(OTHER);
    assert!(fake.checked().0);
    fake.status = None;
    let unread = "the lock: config.kdl cannot be read";
    fake.finds("Lock and idle", Verdict::NotChecked, unread, "");
}

#[test]
fn a_file_with_another_lock_block_adds_one_warning_and_changes_nothing_else() {
    let never_again = FALLBACK.replace("yes", "yes; restarts 0");
    let blocks = [
        PLAIN,
        FALLBACK,
        &never_again,
        GUARDED,
        &GUARDED.replace("my-lock", "other-lock"),
        &GUARDED.replace("contract", "after-minutes 1; contract"),
        &GUARDED.replace("contract", "held-off-by nothing; contract"),
        &GUARDED.replace("contract", "key \"Super+l\"; contract"),
        OWN,
    ];
    let states: [Change; 4] = [
        |_| {},
        |lock| lock.prepared = misfits("speaks `guarded 2`"),
        |lock| lock.state = LockState::Held,
        |lock| lock.program = Some(instead_of("my-lock")),
    ];
    for state in states {
        for missing in ["my-lock", "other-lock"] {
            let mut fake = Fake::healthy();
            fake.has_our_lock();
            fake.tool("other-lock", "");
            fake.take(&format!("/usr/bin/{missing}"));
            fake.stands(state);
            for goes_by in blocks {
                fake.has(goes_by);
                let (same, is_well) = (fake.of_the_lock(), fake.checked().0);
                let is_other = |found: &Finding| found.says.starts_with(OTHER);
                assert!(!same.iter().any(is_other), "{goes_by}: {same:?}");
                for saved in blocks
                    .iter()
                    .chain(&[""])
                    .filter(|saved| **saved != goes_by)
                {
                    fake.saves(saved);
                    let (other, rest): (Vec<_>, Vec<_>) =
                        fake.of_the_lock().into_iter().partition(is_other);
                    assert_eq!(other.len(), 1, "{goes_by} and not {saved}");
                    assert_eq!(other[0].verdict, Verdict::Warning);
                    assert_eq!(rest, same, "{goes_by} and not {saved}");
                    assert_eq!(fake.checked().0, is_well, "{goes_by} and not {saved}");
                }
            }
        }
    }
}

#[test]
fn a_bach_that_does_not_say_its_lock_block_in_words_that_can_be_read_leaves_the_question_open() {
    let mut fake = Fake::healthy();
    let long = "too long to be shown here";
    fake.goes_by(long);
    let why = format!("bachctl cannot read the settings for the lock that Bach goes by: {long}");
    let the_lock = format!("the lock: {why}");
    fake.finds("Lock and idle", Verdict::NotChecked, &the_lock, "");
    fake.says_nothing_of("Bach locks with");
    fake.says_nothing_of(OTHER);
    let (is_well, text) = fake.checked();
    assert!(!is_well, "{text}");
    let ends = format!("It is not known whether the next lock would work: {why}\n");
    assert!(text.ends_with(&ends), "{text}");
}

#[test]
fn what_starts_another_lock_is_measured_by_the_lock_block_that_bach_goes_by() {
    let mut fake = Fake::that_locks_nothing();
    fake.has_our_lock();
    fake.says_nothing_of(OTHER);
    let nothing = "nothing locks the screen";
    fake.finds("Lock and idle", Verdict::Warning, nothing, "");
    fake.process(800, &["hypridle"], "/usr/bin/hypridle");
    let locks_nothing = fake.status.clone();
    fake.locks(1, LockProgram::Own);
    fake.goes_by("lock { after-minutes 1 }");
    let found = fake.lock_group();
    let runs = "Bach locks with its own lock screen, after a minute without use";
    assert_eq!(found[0].says, runs);
    let by_itself = "Bach locks by itself after a minute without use and before the machine sleeps";
    for says in [BESIDE, by_itself] {
        fake.finds("Lock and idle", Verdict::NotChecked, says, "");
    }
    fake.finds("Lock and idle", Verdict::Warning, OTHER, "config reload");
    fake.says_nothing_of(nothing);
    fake.says_nothing_of("whether hypridle locks the screen");
    fake.status = locks_nothing;
    fake.goes_by(NEVER);
    fake.saves(PLAIN);
    let says_none = "the settings that Bach runs with say `lock none`";
    let found = fake.lock_group();
    let left = format!(
        "whether hypridle locks the screen: {says_none}, and bachctl does not read the settings of hypridle"
    );
    assert_eq!(found[0].says, left);
    assert_eq!(
        (found[0].verdict, &found[0].fix),
        (Verdict::NotChecked, &None)
    );
    fake.finds("Lock and idle", Verdict::Warning, OTHER, "config reload");
    fake.says_nothing_of(BESIDE);
    fake.says_nothing_of("Bach locks with");
    fake.take("/proc/800/cmdline");
    let found = fake.lock_group();
    let nothing = format!("{nothing} by itself: {says_none}, and no idle tool runs");
    assert_eq!(found[0].says, nothing);
    assert_eq!((found[0].verdict, &found[0].fix), (Verdict::Warning, &None));
    assert!(found[1].says.starts_with(OTHER), "{}", found[1].says);
    assert_eq!(found.len(), 2);
    fake.put("/h/.config/bach/config.kdl", "version 2\n");
    fake.finds("Lock and idle", Verdict::Warning, &nothing, "");
    let broken = "config.kdl cannot be used, so Bach goes by the settings for the lock that it had";
    fake.finds(
        "Lock and idle",
        Verdict::Warning,
        broken,
        "bachctl config check",
    );
}

#[test]
fn a_bach_that_locks_nothing_and_speaks_of_a_lock_refuses_no_idle_tool() {
    let idles = ["swayidle", "-w", "timeout", "300", "swaylock"];
    let overdue = Overdue {
        what: What::Lock,
        after: Duration::from_secs(60),
        by: [asks("mpv", 9)].into(),
    };
    for (lock, says) in [
        (
            None,
            "2 minutes ago it was due, after a minute without use, and `mpv` (process 9) held it off",
        ),
        (
            Some(LockedBy::Bach),
            "locked by Bach; no lock program has taken it over yet",
        ),
        (Some(LockedBy::Program), "locked by its lock program"),
        (
            Some(LockedBy::Left),
            "locked; its lock program went away, the next one takes over",
        ),
    ] {
        let mut fake = Fake::that_locks_nothing();
        fake.process(800, &idles, "/usr/bin/swayidle");
        match lock {
            None => {
                fake.now().awake.overdue = Some((Duration::from_secs(130), overdue.clone()));
            }
            Some(_) => fake.now().lock = lock,
        }
        let left = "whether swayidle locks the screen";
        fake.finds("Lock and idle", Verdict::NotChecked, left, "");
        let line = format!("lock: {says}");
        fake.finds("Lock and idle", Verdict::Fine, &line, "");
        if lock.is_some() {
            assert_eq!(fake.lock_group()[0].says, line);
        }
        fake.says_nothing_of(BESIDE);
        fake.says_nothing_of(OTHER);
    }
}

#[test]
fn a_bach_that_locks_without_a_lock_line_is_judged_as_one_with_its_own_lock() {
    let mut fake = Fake::locks_with_ours();
    let with_a_block = fake.of_the_lock();
    fake.has("");
    fake.goes_by(UNASKED);
    for unasked in [false, true] {
        fake.locker().unasked = unasked;
        assert_eq!(fake.of_the_lock(), with_a_block, "{unasked}");
        assert!(fake.checked().0);
    }
    fake.take("/h/.config/bach/config.kdl");
    assert_eq!(fake.of_the_lock(), with_a_block, "with no file at all");
    fake.saves(OWN);
    fake.finds("Lock and idle", Verdict::Warning, OTHER, "config reload");

    fake.saves("");
    fake.process(800, &["hypridle"], "/usr/bin/hypridle");
    fake.finds("Lock and idle", Verdict::NotChecked, BESIDE, "");
    fake.locker().state = LockState::Held;
    assert_eq!(fake.lock_group()[0].verdict, Verdict::Fine);
    fake.says_nothing_of("nothing locks the screen");
}

#[test]
fn why_a_bach_without_a_lock_line_does_not_lock_is_told_with_what_mends_it() {
    let mut fake = Fake::locks_with_ours();
    fake.saves("");
    fake.goes_by(UNASKED);
    let not = "Bach does not lock by itself: ";
    let no_password = "this account has no password on this computer; a `lock` block in config.kdl locks all the same";
    let trouble = "Bach's password guard says: a module is missing";
    for why in [no_password, trouble] {
        fake.does_not_lock(why);
        let nothing = format!("nothing locks the screen by itself: {why}");
        let found = fake.of_the_lock();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].says, nothing);
        assert_eq!(found[0].verdict, Verdict::Warning);
        assert_eq!(found[0].fix.as_deref(), Some(lock::LOOKS_AGAIN));
        let (is_well, text) = fake.checked();
        assert!(!is_well, "{text}");
        assert!(text.ends_with(&format!("\n\n{not}{why}\n")), "{text}");
        fake.says_nothing_of("whether the next lock would work");
        fake.says_nothing_of(OTHER);
    }
    let late = "Bach's password guard could not be used when Bach started: no such file";
    fake.does_not_lock(late);
    let anew = "log out and in again";
    fake.finds("Lock and idle", Verdict::Warning, late, anew);
    fake.does_not_lock(trouble);
    fake.take("/usr/lib/pam.d/bach-lock");
    let file = "sudo install -Dm644 share/pam.d/bach-lock /etc/pam.d/bach-lock";
    fake.finds("Lock and idle", Verdict::Warning, trouble, file);
    fake.process(800, &["hypridle"], "/usr/bin/hypridle");
    let left =
        format!("locking is left to hypridle, if its settings say so, because {not}{trouble}");
    fake.finds("Lock and idle", Verdict::Warning, &left, file);
    fake.now().does_not_lock = Some(NoLock::NotDecided);
    let undecided = "it is still finding out whether your password could open its lock";
    fake.finds("Lock and idle", Verdict::NotChecked, undecided, "");
}

#[test]
fn a_bach_whose_settings_say_lock_none_leaves_locking_to_others() {
    let mut fake = Fake::that_locks_nothing();
    fake.has_our_lock();
    fake.asked = None;
    let nothing =
        "nothing locks the screen by itself: config.kdl says `lock none`, and no idle tool runs";
    let found = fake.of_the_lock();
    assert_eq!((found.len(), &found[0].says[..]), (1, nothing));
    assert_eq!(found[0].verdict, Verdict::Warning);
    assert!(
        found[0]
            .fix
            .as_ref()
            .unwrap()
            .starts_with("take that line out")
    );
    fake.process(800, &["swayidle"], "/usr/bin/swayidle");
    let left = "whether swayidle locks the screen: config.kdl says `lock none`, and bachctl does not read the settings of swayidle";
    let found = fake.of_the_lock();
    assert_eq!((found.len(), &found[0].says[..]), (1, left));
    assert_eq!(found[0].verdict, Verdict::NotChecked);
    fake.saves("");
    let left =
        "whether swayidle locks the screen: the settings that Bach runs with say `lock none`";
    fake.finds("Lock and idle", Verdict::NotChecked, left, "");
    fake.finds("Lock and idle", Verdict::Warning, OTHER, "config reload");
}

#[test]
fn a_locked_session_is_told_in_bach_s_own_words_with_the_lock_that_comes_next() {
    let mut fake = Fake::healthy();
    fake.has(&PLAIN.replace("my-lock", "other-lock"));
    fake.tool("other-lock", "");
    fake.stands(|lock| {
        lock.state = LockState::Held;
        lock.process = Some(41);
        lock.next = Some(named("other-lock"));
        lock.key = None;
    });
    let held = "locked by its lock program `my-lock`, 5 restarts are left, process 41; the next lock starts `other-lock`";
    let first = &fake.lock_group()[0];
    assert_eq!(first.says, format!("lock: {held}"));
    assert_eq!(first.verdict, Verdict::Fine);
    assert_eq!(first.brief.as_deref(), Some("the session is locked"));
    fake.says_nothing_of("Bach locks with");
    fake.says_nothing_of(OTHER);
    fake.take("/usr/bin/other-lock");
    let gone = "the lock program `other-lock` is not installed";
    fake.finds("Lock and idle", Verdict::Problem, gone, "");
    assert_eq!(fake.lock_group()[0].says, format!("lock: {held}"));
}

#[test]
fn what_bach_says_of_itself_is_told_in_its_group() {
    let mut fake = Fake::healthy();
    fake.stands(|lock| lock.prepared = misfits("could not start: gone"));
    let status = fake.now();
    status.wm.as_mut().unwrap().state = WmState::GaveUp;
    status.x11.as_mut().unwrap().state = X11State::Resting { in_ms: 4_000 };
    status.monitors[0].showing = Showing::NoModes;
    status.drawing.as_mut().unwrap().chosen = Chosen::CpuInstead("no driver".to_string());
    status.black_box = Some(("/h/.local/state/bach".to_string(), 3));
    fake.finds(
        "Bach itself",
        Verdict::Problem,
        "window manager: given up",
        "",
    );
    for says in [
        "connector 1: dark; it offers no mode",
        "black box: /h/.local/state/bach; 3 entries dropped",
    ] {
        fake.finds("Bach itself", Verdict::Warning, says, "");
    }
    let x11 = "X11 apps: on :2; bach-xwayland-satellite can start again in 4 s";
    fake.finds("X11 apps", Verdict::Warning, x11, "");
    fake.finds("Lock and idle", Verdict::Problem, "lock: open", "");
    fake.finds("Graphics", Verdict::Warning, "the CPU; no driver", "");
    fake.status = Some(Err("no answer in time".to_string()));
    fake.finds(
        "Bach itself",
        Verdict::Problem,
        "does not say how it stands",
        "",
    );
    assert!(fake.report().text().contains("no answer in time"));
}

#[test]
fn the_words_of_the_lock_program_s_command_are_no_trouble_of_bach() {
    for words in ["degraded: of a person", "safe mode until noon"] {
        let mut fake = Fake::healthy();
        fake.has(&PLAIN.replace("\"my-lock\"", &format!("\"my-lock\" \"{words}\"")));
        fake.locks(5, named(&format!("my-lock \"{words}\"")));
        fake.now().awake.last_use = Some(LastUse {
            ago: Duration::from_secs(3),
            by: Some((Touch::Key, words.to_string())),
        });
        fake.finds("Bach itself", Verdict::Fine, "reports no trouble", "");
        let locks = format!("Bach locks with `my-lock \"{words}\"`");
        fake.finds("Lock and idle", Verdict::Fine, &locks, "");
        assert_eq!(fake.report().count(Verdict::Warning), 0, "{words}");
        let machine = fake.machine();
        let lines = machine.status().unwrap().lines();
        let with = lines.iter().filter(|line| line.shown().contains(words));
        assert_eq!(with.count(), 3);
        assert!(
            lines.iter().all(|line| colour_of(line).is_none()),
            "{words}"
        );
    }
    let mut fake = Fake::healthy();
    fake.stands(|lock| lock.prepared = misfits("could not start: gone"));
    let lines = fake.now().lines();
    assert_eq!(lines.iter().filter_map(colour_of).count(), 1);
}

#[test]
fn a_check_fails_when_neither_the_named_lock_nor_bach_s_own_is_ready_whatever_the_command_says() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.asked = Some(Ok(ASKED.to_string()));
    let how = "was not ready within 10 s";
    fake.has(GUARDED);
    fake.stands(|lock| {
        lock.prepared = misfits(how);
        lock.stands_in = misfits(how);
    });
    let fails = format!("its lock program `my-lock` would fail, because it {how}");
    fake.finds("Lock and idle", Verdict::Problem, &fails, "");
    let nor_ours = format!("Bach's own lock could not stand in for `my-lock`, because it {how}");
    fake.finds("Lock and idle", Verdict::Warning, &nor_ours, "");
    let (is_well, text) = fake.checked();
    assert!(!is_well, "{text}");
    fake.stands(|lock| {
        lock.program = Some(instead_of("my-lock"));
        lock.prepared = misfits(how);
    });
    let instead =
        format!("with Bach's own lock, because its lock program `my-lock` would fail: it {how}");
    fake.finds("Lock and idle", Verdict::Warning, &instead, "");
    let (is_well, text) = fake.checked();
    assert!(is_well, "{text}");
}

#[test]
fn a_bach_that_was_replaced_on_disk_is_told_from_the_installed_one() {
    let fake = Fake::healthy();
    fake.finds("Bach itself", Verdict::Fine, "is the installed one", "");
    fake.process(703, &["bach-wm"], "/usr/bin/bach-wm (deleted)");
    fake.finds(
        "Bach itself",
        Verdict::Warning,
        "bach-wm was updated",
        "start it again",
    );
    fake.process(703, &["bach-wm"], "/opt/bach-wm (deleted)");
    fake.finds(
        "Bach itself",
        Verdict::Warning,
        "bach-wm was updated",
        "bachctl wm restart",
    );
    fake.process(703, &["bach-wm"], "/usr/bin/bach-wm (deleted)");
    let settings = "/h/.config/bach/config.kdl";
    fake.put(settings, "version 1\nwindow-manager \"/usr/bin/bach-wm\"\n");
    fake.finds(
        "Bach itself",
        Verdict::Warning,
        "bach-wm was updated",
        "bachctl wm restart",
    );
    fake.put(settings, NO_LOCK);
    fake.process(
        703,
        &["bach-wm", "--lasts-with", "x"],
        "/usr/bin/bach-wm (deleted)",
    );
    fake.finds("Bach itself", Verdict::Fine, "is the installed one", "");
    fake.process(PID, &["bach", "--tty"], "/usr/bin/bach (deleted)");
    fake.finds(
        "Bach itself",
        Verdict::Warning,
        "Bach was updated",
        "start it again",
    );
}

#[test]
fn a_bach_of_another_build_is_named_beside_this_one() {
    let own = bach_version::line();
    let runs = "0.0.9 (commit abcdef0)";
    let mut fake = Fake::healthy();
    fake.now().version = runs.to_string();
    for is_hidden in [false, true] {
        if is_hidden {
            fs::remove_file(fake.root.join(format!("proc/{PID}/exe"))).unwrap();
        }
        fake.finds(
            "Bach itself",
            Verdict::Warning,
            "not from one build",
            "start it again",
        );
        let text = fake.report().text();
        assert!(text.contains(runs) && text.contains(&own), "{text}");
    }
}

#[test]
fn only_the_errors_of_the_last_run_count() {
    let fake = Fake::healthy();
    let old = "1 0 start x #0\n2 5 error old #0\n3 9 stall it stood still for 9 s #0\n";
    fake.box_says(&format!("{old}1 0 start x #0\n2 5 remark fine #0\n"));
    fake.finds(
        "Bach itself",
        Verdict::Fine,
        "no errors and no standstills since Bach started",
        "",
    );
    fake.box_says(&format!(
        "{old}1 0 start x #0\n2 5 error first #0\n3 60000 error latest one #0\n4 60001 stall it has not turned for 1.0 s #0\n5 240000 remark x #0\nhalf a li"
    ));
    fake.finds(
        "Bach itself",
        Verdict::Warning,
        "2 errors and 0 standstills",
        "",
    );
    assert!(
        fake.report()
            .text()
            .contains("the latest, 3 minutes before the last entry: latest one")
    );
}

#[test]
fn each_missing_part_of_screen_sharing_is_told_with_the_command_for_the_system() {
    let gone = |path: &str, verdict, says: &str, fix: &str| {
        let fake = Fake::healthy();
        fake.take(path);
        fake.finds("Screen sharing", verdict, says, fix);
    };
    let share = "/usr/share";
    gone(
        &format!("{share}/xdg-desktop-portal/portals/wlr.portal"),
        Verdict::Problem,
        "xdg-desktop-portal-wlr",
        "sudo pacman -S xdg-desktop-portal-wlr",
    );
    gone(
        &format!("{share}/xdg-desktop-portal/portals/gtk.portal"),
        Verdict::Warning,
        "xdg-desktop-portal-gtk",
        "sudo pacman -S xdg-desktop-portal-gtk",
    );
    gone(
        &format!("{share}/dbus-1/services/org.freedesktop.portal.Desktop.service"),
        Verdict::Problem,
        "portal is not installed",
        "sudo pacman -S xdg-desktop-portal",
    );
    gone(
        "/usr/bin/slurp",
        Verdict::Warning,
        "from a list in rofi and not with the mouse",
        "sudo pacman -S slurp",
    );
    gone(
        "/usr/bin/rofi",
        Verdict::Warning,
        "windows out of sight cannot be shared",
        "install one of rofi, wofi",
    );
    gone(
        "/usr/bin/bachctl",
        Verdict::Problem,
        "nothing can be shared",
        "xdg-desktop-portal-wlr/Bach",
    );
    gone(
        CHOOSER_AT,
        Verdict::Warning,
        "but not a window",
        "install -Dm644 share/xdg-desktop-portal-wlr/Bach /h/.config/xdg-desktop-portal-wlr/Bach",
    );
    gone(
        "/usr/lib/wlr",
        Verdict::Problem,
        "its program /usr/lib/wlr is not there",
        "sudo pacman -S xdg-desktop-portal-wlr",
    );
    gone(
        "/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.wlr.service",
        Verdict::NotChecked,
        "its service file does not tell",
        "",
    );
    gone(
        "/h/.local/share/xdg-desktop-portal/bach-portals.conf",
        Verdict::Problem,
        "is missing (bach-portals.conf)",
        "install -Dm644",
    );
    gone(
        "/proc/702/cmdline",
        Verdict::Problem,
        "without its session manager",
        "enable --now wireplumber",
    );
    let fake = Fake::healthy();
    fake.take("/usr/bin/slurp");
    fake.take(CHOOSER_AT);
    fake.put("/etc/os-release", "ID=ubuntu\nID_LIKE=debian\n");
    fake.finds(
        "Screen sharing",
        Verdict::Warning,
        "from a list in rofi",
        "sudo apt install slurp",
    );
    fake.put("/usr/lib/wlr", "zwlr_screencopy_manager_v1");
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "too old",
        "xdg-desktop-portal-wlr",
    );
    fake.put("/usr/lib/wlr", "something else");
    fake.finds(
        "Screen sharing",
        Verdict::NotChecked,
        "does not say how it captures",
        "",
    );
    fake.put(
        "/h/.config/xdg-desktop-portal-wlr/config",
        "[screencast]\noutput_name=DP-1\nchooser_type=none\n",
    );
    fake.finds(
        "Screen sharing",
        Verdict::NotChecked,
        "xdg-desktop-portal-wlr/config has its own way",
        "",
    );
    fake.says_nothing_of("rofi");
}

#[test]
fn a_picker_of_bachctl_is_known_wherever_it_was_built() {
    let fake = Fake::healthy();
    let with_the_mouse = |fake: &Fake| {
        fake.finds(
            "Screen sharing",
            Verdict::Fine,
            "a screen or a window to share with the mouse",
            "",
        );
    };
    with_the_mouse(&fake);
    let says = |command: &str| {
        let text = format!("# x\n[screencast]\nchooser_type=dmenu\nchooser_cmd={command}\n");
        fake.put(CHOOSER_AT, &text);
    };
    says("'/usr/bin/bachctl' choose");
    with_the_mouse(&fake);
    says(r"'/usr/bin/../ada'\''s/bachctl' choose");
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "/usr/bin/../ada's/bachctl, which",
        "",
    );
    says("'/src/my bach/bachctl' choose");
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "/src/my bach/bachctl, which is not there",
        "change one line in /h/.config/xdg-desktop-portal-wlr/Bach: chooser_cmd=bachctl choose",
    );
    let general = CHOOSER_AT.replace("Bach", "config");
    fake.take(CHOOSER_AT);
    fake.put(
        &general,
        "[screencast]\nmax_fps=30\nchooser_type=dmenu\nchooser_cmd=/old/bachctl choose\n",
    );
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "/old/bachctl, which is not there",
        "change one line in /h/.config/xdg-desktop-portal-wlr/config: chooser_cmd=",
    );
    fake.take(&general);
    fake.put(CHOOSER_AT, "[screencast]\nmax_fps=30\n");
    fake.finds(
        "Screen sharing",
        Verdict::Warning,
        "but not a window",
        "add under [screencast] in /h/.config/xdg-desktop-portal-wlr/Bach",
    );
    fake.take("/usr/bin/slurp");
    fake.take("/usr/bin/rofi");
    says("bachctl choose");
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "nothing lets you pick",
        "sudo pacman -S slurp",
    );
    for other in [
        "my-bachctl choose",
        "bachctl status",
        "choose",
        "rofi -dmenu",
    ] {
        says(other);
        fake.finds("Screen sharing", Verdict::NotChecked, "has its own way", "");
    }
}

#[test]
fn pipewire_that_does_not_run_is_fine_only_when_an_app_can_start_it() {
    let fake = Fake::healthy();
    fake.take("/proc/701/cmdline");
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "does not run",
        "enable --now pipewire.socket",
    );
    fake.put("/run/me/pipewire-0", "");
    fake.finds(
        "Screen sharing",
        Verdict::Fine,
        "starts when an app needs it",
        "",
    );
    fake.take("/usr/bin/pipewire");
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "PipeWire is not installed",
        "pacman -S pipewire",
    );
}

#[test]
fn a_portals_file_of_the_person_s_own_counts_before_bach_s() {
    let fake = Fake::healthy();
    fake.put(
        "/h/.config/xdg-desktop-portal/portals.conf",
        "[preferred]\ndefault=hyprland;gtk\n",
    );
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "/h/.config/xdg-desktop-portal/portals.conf does not have `wlr`",
        "/h/.config/xdg-desktop-portal/bach-portals.conf",
    );
    fake.put("/h/.config/xdg-desktop-portal/bach-portals.conf", OURS);
    fake.finds(
        "Screen sharing",
        Verdict::Fine,
        "/h/.config/xdg-desktop-portal/bach-portals.conf",
        "",
    );
    let shares = "[portal]\nInterfaces=org.freedesktop.impl.portal.ScreenCast;x\n";
    for (portals, verdict) in [
        ("kde;wlr;", Verdict::Problem),
        ("gtk;wlr", Verdict::Fine),
        ("gone;wlr", Verdict::Fine),
        ("wlr;kde", Verdict::Fine),
        ("none;wlr", Verdict::Problem),
        ("*;wlr", Verdict::NotChecked),
    ] {
        fake.put("/usr/share/xdg-desktop-portal/portals/kde.portal", shares);
        fake.put(
            "/h/.config/xdg-desktop-portal/bach-portals.conf",
            &format!("[preferred]\norg.freedesktop.impl.portal.ScreenCast={portals}\n"),
        );
        fake.finds(
            "Screen sharing",
            verdict,
            "/h/.config/xdg-desktop-portal/bach-portals.conf",
            "",
        );
    }
    let of = |text| sharing::serves(text, "x.ScreenCast");
    assert_eq!(of("[preferred]\ndefault=wlr\n"), Some("wlr".to_string()));
    assert_eq!(of("[other]\nx.ScreenCast=wlr\n"), None);
    assert_eq!(
        of("[preferred]\nx.ScreenCast = gnome\ndefault=wlr"),
        Some("gnome".to_string())
    );
}

#[test]
fn a_session_that_systemd_or_the_portals_give_to_another_desktop_is_told() {
    let mut fake = Fake::healthy();
    fake.systemd("wayland-1", "active", "");
    fake.finds(
        "Session",
        Verdict::Problem,
        "does not know about Bach",
        "bachctl wm restart",
    );
    fake.put("/run/me/wayland-1", "");
    fake.finds(
        "Session",
        Verdict::Problem,
        "another session (wayland-1)",
        "end that session",
    );
    fake.systemd(
        "wayland-2",
        "inactive",
        "xdg-desktop-portal-gtk.service loaded failed failed x",
    );
    fake.finds("Session", Verdict::Warning, "graphical-session.target", "");
    fake.finds(
        "Session",
        Verdict::Problem,
        "gave up on xdg-desktop-portal-gtk.service",
        "reset-failed",
    );
    fake.environ
        .push(("WAYLAND_DISPLAY", "wayland-1".to_string()));
    fake.process(704, &["/usr/lib/xdg-desktop-portal-gtk"], "/usr/lib/x");
    fake.finds(
        "Session",
        Verdict::Problem,
        "portals of another session still run: xdg-desktop-portal-gtk",
        "stop",
    );
    fake.environ.pop();
    fake.environ
        .push(("WAYLAND_DISPLAY", "wayland-2".to_string()));
    fake.process(704, &["/usr/lib/xdg-desktop-portal-gtk"], "/usr/lib/x");
    fake.finds("Session", Verdict::Fine, "belong to Bach", "");
}

#[test]
fn themes_that_disagree_or_are_not_there_are_told() {
    let mut fake = Fake::healthy();
    fake.put("/usr/share/themes/adw-gtk3/gtk-3.0/gtk.css", "");
    fake.themes("prefer-dark", "adw-gtk3");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "`adw-gtk3` is the light one",
        "gtk-theme 'adw-gtk3-dark'",
    );
    fake.put(
        "/h/.config/gtk-3.0/settings.ini",
        "[Settings]\ngtk-application-prefer-dark-theme=1\n",
    );
    fake.finds("Theme", Verdict::Fine, "`adw-gtk3` is installed", "");
    fake.themes("prefer-light", "adw-gtk3-dark");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "is the dark one",
        "gtk-theme 'adw-gtk3'",
    );
    fake.finds("Theme", Verdict::Warning, "such as Chrome, hear dark", "");
    fake.themes("prefer-dark", "Nord");
    fake.finds("Theme", Verdict::Warning, "`Nord` is not installed", "");
    fake.take("/usr/share/icons/Papirus/index.theme");
    fake.finds("Theme", Verdict::Warning, "icon theme `Papirus`", "");
    fake.bach_knows("XCURSOR_THEME", "Gone");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "cursor theme `Gone`, which is not installed",
        "",
    );
    fake.put("/h/.icons/Gone/cursors/arrow", "");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "`Gone` and apps use `Bibata`",
        "",
    );
}

#[test]
fn why_nobody_knows_what_apps_hear_about_dark_or_light_is_told() {
    let fake = Fake::healthy();
    let hear = |why: &str| {
        let says = format!("what apps such as Chrome hear about dark or light: {why}");
        fake.finds("Theme", Verdict::NotChecked, &says, "");
    };
    fake.busctl("exit 1");
    hear("the portal did not say, perhaps because it does not run now");
    fake.busctl("echo v v s dark");
    hear("bachctl cannot read what the portal said");
    fake.take("/usr/bin/busctl");
    hear("`busctl` is not installed");
}

#[test]
fn a_theme_that_wm_kdl_sets_at_each_start_has_to_change_there_too() {
    let fake = Fake::healthy();
    fake.themes("prefer-dark", "adw-gtk3");
    let told = "wm.kdl sets `gtk-theme` anew";
    fake.says_nothing_of(told);
    let line = "autostart \"gsettings\" \"set\" \"org.gnome.desktop.interface\"";
    let of = |key: &str| format!("version 1\n{line} \"{key}\" \"adw-gtk3\"\n");
    fake.put("/h/.config/bach/wm.kdl", &of("icon-theme"));
    fake.says_nothing_of("anew at each start");
    fake.put("/h/.config/bach/wm.kdl", &of("gtk-theme"));
    let text = fake.report().text();
    assert!(text.contains(told), "{text}");
    assert!(text.contains("the package adw-gtk-theme"), "{text}");
}

#[test]
fn who_wants_neither_dark_nor_light_is_not_advised() {
    let mut fake = Fake::healthy();
    fake.busctl("echo 'v v u 0'");
    fake.themes("default", "adw-gtk3-dark");
    fake.put("/usr/share/themes/adw-gtk3/gtk-3.0/gtk.css", "");
    fake.finds("Theme", Verdict::Fine, "`adw-gtk3-dark` is installed", "");
    fake.bach_knows("QT_QPA_PLATFORMTHEME", "qt6ct");
    fake.finds("Theme", Verdict::Fine, "Qt apps follow qt6ct", "");
    fake.says_nothing_of("you want");
}

#[test]
fn qt_colours_are_compared_with_what_the_person_wants() {
    let mut fake = Fake::healthy();
    fake.finds("Theme", Verdict::Fine, "Qt apps follow `gtk3`", "");
    fake.bach_knows("QT_QPA_PLATFORMTHEME", "qt6ct");
    fake.finds(
        "Theme",
        Verdict::NotChecked,
        "whether qt6ct is dark or light",
        "",
    );
    fake.put(
        "/h/.config/qt6ct/qt6ct.conf",
        "[Appearance]\ncolor_scheme_path=/c.conf\ncustom_palette=true\n",
    );
    let colors = |window: &str| {
        let mut all = vec!["#ff808080"; 21];
        all[10] = window;
        format!("[ColorScheme]\nactive_colors={}\n", all.join(", "))
    };
    fake.put("/c.conf", &colors("#ff202020"));
    fake.finds("Theme", Verdict::Fine, "qt6ct is dark", "");
    fake.put("/c.conf", &colors("#ffefefef"));
    fake.finds(
        "Theme",
        Verdict::Warning,
        "colours of qt6ct are light",
        "dark colour scheme",
    );
    fake.tool("qt5ct", "");
    fake.says_nothing_of("qt5ct");
    fake.take("/usr/bin/qt6ct");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "follow qt6ct, which is not installed",
        "",
    );
    assert_eq!(theme::is_dark("#000000"), Some(true));
    assert_eq!(theme::is_dark("ffffff"), None);
}

const BESIDE: &str =
    "whether hypridle starts a lock beside Bach's: bachctl does not read its settings";

#[test]
fn a_lock_that_something_else_starts_beside_bach_s_own_is_told() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has("lock { after-minutes 1 }");
    fake.locks(1, LockProgram::Own);
    let ours = "Bach locks with its own lock screen, after a minute without use";
    fake.finds("Lock and idle", Verdict::Fine, ours, "");
    fake.says_nothing_of("beside");
    let bound = "version 1\nkeys {\n    bind \"Mod+x\" run \"gtklock\"\n}\n";
    fake.put("/h/.config/bach/wm.kdl", bound);
    let starts = "a line of wm.kdl starts gtklock itself, and Bach refuses that lock when";
    fake.finds("Lock and idle", Verdict::Warning, starts, "`bachctl lock`");
    fake.says_nothing_of(BESIDE);
    fake.take("/h/.config/bach/wm.kdl");
    fake.says_nothing_of("beside");
    fake.process(707, &["/usr/bin/hypridle"], "/usr/bin/hypridle");
    let by_itself = "Bach locks by itself after a minute without use and before the machine sleeps";
    for says in [BESIDE, by_itself] {
        fake.finds("Lock and idle", Verdict::NotChecked, says, "");
    }
    fake.finds("Lock and idle", Verdict::Fine, ours, "");
    fake.environ.retain(|(name, _)| *name != "BACH_SOCKET");
    fake.process(707, &["/usr/bin/hypridle"], "/usr/bin/hypridle");
    fake.says_nothing_of(BESIDE);
}

#[test]
fn hyprlock_as_bach_s_lock_program_is_named_as_such_with_what_makes_it_crash() {
    let mut fake = Fake::healthy();
    fake.says_nothing_of("hyprlock");
    fake.locks(5, named("hyprlock -c /h/lock.conf"));
    fake.has(&PLAIN.replace("\"my-lock\"", "\"hyprlock\" \"-c\" \"/h/lock.conf\""));
    fake.tool("hyprlock", "");
    let locks = "Bach locks with `hyprlock -c /h/lock.conf`, after 5 minutes without use";
    let crashes = "it can crash before it locks when `path = screenshot`";
    for status in [fake.status.clone(), None] {
        fake.status = status;
        fake.finds("Lock and idle", Verdict::Fine, locks, "");
        fake.finds("Lock and idle", Verdict::NotChecked, crashes, "");
    }
}

#[test]
fn who_holds_the_lock_off_is_told_and_is_no_fault() {
    let mut fake = Fake::healthy();
    let holds = "held off by `claude-desktop` (process 4711), which asks to keep the screens on";
    let before =
        "2 minutes ago it was due, after a minute without use, and `mpv` (process 9) held it off";
    let hidden = "`mpv` (process 9) would hold it off, but its window is not in sight";
    let holding = Holding {
        now: [asks("claude-desktop", 4711)].into(),
        out_of_sight: [asks("mpv", 9)].into(),
    };
    let overdue = Overdue {
        what: What::Lock,
        after: Duration::from_secs(60),
        by: [asks("mpv", 9)].into(),
    };
    fake.now().awake = Awake {
        held: Some((What::Lock, holding)),
        overdue: Some((Duration::from_secs(130), overdue)),
        ..Awake::default()
    };
    assert!(fake.now().text().contains(hidden));
    let report = fake.report();
    assert_eq!(report.count(Verdict::Warning), 0, "{}", report.text());
    for says in [holds, before] {
        fake.finds("Lock and idle", Verdict::Fine, says, "");
    }
    fake.says_nothing_of(hidden);
    let short = report.drawn(&look(400), false);
    assert!(short.contains(holds) && short.contains(before), "{short}");
}

#[test]
fn apps_that_bach_does_not_hear_over_d_bus_are_a_warning() {
    let apps = "apps that ask over D-Bus to keep the screens on are";
    let why = "cannot connect to the session bus: no such file";
    for (unheard, how, fix) in [
        (
            hears_instead("hypridle", 4711),
            "heard by `hypridle` (process 4711) and not by Bach",
            "take that program out of your session",
        ),
        (
            Unheard::NoBus(why.to_string()),
            "not heard: cannot connect to the session bus: no such file",
            "",
        ),
    ] {
        let mut fake = Fake::healthy();
        fake.now().awake.unheard = Some(unheard);
        let report = fake.report();
        assert_eq!(report.count(Verdict::Warning), 1, "{}", report.text());
        let says = format!("{apps} {how}");
        fake.finds("Lock and idle", Verdict::Warning, &says, fix);
    }
}

#[test]
fn it_is_a_warning_too_when_bach_neither_locks_nor_switches_the_screens_off_by_time() {
    let mut fake = Fake::that_locks_nothing();
    fake.saves("screens-off-after-minutes 0");
    fake.now().awake.unheard = Some(hears_instead("hypridle", 4711));
    let says = "apps that ask over D-Bus to keep the screens on are heard by `hypridle` (process 4711) and not by Bach";
    let fix = "take that program out of your session if Bach shall hear them";
    fake.finds("Lock and idle", Verdict::Warning, says, fix);
}

#[test]
fn an_idle_tool_counts_only_while_it_runs_or_when_bach_will_start_it() {
    let mut fake = Fake::that_locks_nothing();
    fake.tool("swayidle", "");
    let nothing = "nothing locks the screen by itself";
    let left = "whether swayidle locks the screen";
    let bound = "version 1\nkeys {\n    bind \"Mod+x\" run \"swayidle\"\n}\n";
    fake.put("/h/.config/bach/wm.kdl", bound);
    fake.finds("Lock and idle", Verdict::Warning, nothing, "");
    let started = "version 1\nautostart \"swayidle\"\n";
    fake.put("/h/.config/bach/wm.kdl", started);
    fake.finds("Lock and idle", Verdict::Warning, nothing, "");
    fake.process(707, &["swayidle"], "/usr/bin/swayidle");
    fake.finds("Lock and idle", Verdict::NotChecked, left, "");
    let own = fake.environ.pop().unwrap();
    for environ in [
        vec![],
        vec![("BACH_SOCKET", "/run/me/other.sock".to_string())],
    ] {
        let whole = fake.environ.clone();
        fake.environ.extend(environ);
        fake.process(707, &["swayidle"], "/usr/bin/swayidle");
        fake.environ = whole;
        fake.finds("Lock and idle", Verdict::Warning, nothing, "");
        fake.says_nothing_of(left);
    }
    fake.environ.push(own);
    fake.take("/proc/707/cmdline");
    fake.status = None;
    fake.finds("Lock and idle", Verdict::NotChecked, left, "");
    fake.take("/usr/bin/swayidle");
    fake.finds("Lock and idle", Verdict::Warning, nothing, "");
}

#[test]
fn what_comes_after_the_next_login_is_told_by_the_saved_files_and_not_by_what_runs() {
    let new = PLAIN.replace("my-lock", "new-lock");
    let gone = FALLBACK.replace("my-lock", "gone-lock");
    let starts = |command: &str| format!("version 1\nautostart {command}\n");
    let bound = "version 1\nkeys {\n    bind \"Mod+x\" run \"hypridle\"\n}\n".to_string();
    let idle = starts("\"hypridle\" \"-c\" \"/h/idle.conf\"");
    let behind = starts("\"sh\" \"-c\" \"exec hypridle -c ~/idle.conf\"");
    let not_there = starts("\"swayidle\" \"timeout\" \"300\" \"swaylock\"");
    let other_wm = "version 1\nwindow-manager \"other-wm\"\n";
    let left =
        "whether hypridle locks the screen: config.kdl says `lock none`, and bachctl does not";
    let nothing = "nothing locks the screen by itself: config.kdl says `lock none`, and no `autostart` line of wm.kdl starts an idle tool that is installed";
    let ours = "Bach locks with its own lock screen, after 5 minutes without use";
    let named = "Bach locks with `new-lock`, after 5 minutes without use";
    let missing = "the lock program `gone-lock` is not installed, so Bach's own lock takes its";
    let silent: Option<Result<Status, String>> = Some(Err("no answer in time".to_string()));
    let running: [&[&str]; 3] = [
        &[],
        &["hypridle", "-c", "/h/idle.conf"],
        &["swayidle", "timeout", "300", "swaylock"],
    ];
    for (block, wm, wanted) in [
        (NEVER, &idle, vec![left]),
        (NEVER, &behind, vec![left]),
        (NEVER, &bound, vec![nothing]),
        (NEVER, &not_there, vec![nothing]),
        (NEVER, &starts("\"kitty\""), vec![nothing]),
        ("", &idle, vec![ours, BESIDE]),
        ("", &behind, vec![ours, BESIDE]),
        ("", &starts("\"kitty\""), vec![ours]),
        (&new, &starts("\"kitty\""), vec![named]),
        (&new, &idle, vec![named, BESIDE]),
        (&gone, &starts("\"kitty\""), vec![missing]),
    ] {
        let mut fake = Fake::healthy();
        fake.has_our_lock();
        for name in ["new-lock", "hypridle"] {
            fake.tool(name, "");
        }
        fake.put("/h/.config/bach/wm.kdl", wm);
        fake.saves(block);
        let mut told = |status: &Option<Result<Status, String>>, runs: &[&str]| {
            fake.status = status.clone();
            fake.process(800, runs, "/usr/bin/x");
            fake.after_the_next_login()
        };
        let first = told(&None, &[]);
        assert_eq!(first.len(), wanted.len(), "{first:?}");
        for ((_, says), wanted) in first.iter().zip(&wanted) {
            assert!(says.starts_with(wanted), "{says}");
        }
        for runs in running {
            for status in [&silent, &None] {
                let found = told(status, runs);
                assert_eq!(found, first, "{block} {wm} {runs:?} {status:?}");
            }
        }
        fake.status = None;
        fake.put(
            "/h/.config/bach/config.kdl",
            &format!("{other_wm}{block}\n"),
        );
        let found = fake.says_of_the_lock_itself();
        let alone = if block == NEVER { nothing } else { wanted[0] };
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].1.starts_with(alone), "{}", found[0].1);
    }
}

#[test]
fn the_next_login_needs_what_lies_beside_the_installed_bach_and_not_beside_the_one_that_runs() {
    let gone = FALLBACK.replace("my-lock", "gone-lock");
    let programs = PROGRAMS_OF_OUR_LOCK.map(|(program, _)| program);
    for block in [OWN, GUARDED, &gone] {
        let both = [true, false].map(|installed| {
            let mut fake = Fake::healthy();
            fake.saves(block);
            fake.put("/usr/lib/pam.d/bach-lock", "");
            for program in programs.iter().filter(|_| installed) {
                fake.tool(program, "");
            }
            fake.status = None;
            let first = fake.after_the_next_login();
            fake.status = Some(Err("no answer in time".to_string()));
            for beside_the_one_that_runs in [false, true] {
                for program in programs.iter().filter(|_| beside_the_one_that_runs) {
                    fake.program(&format!("/opt/old/{program}"), "");
                }
                for from in ["/usr/bin", "/opt/old"] {
                    let bach = format!("{from}/bach");
                    fake.process(PID, &["bach", "--tty"], &bach);
                    let later = fake.after_the_next_login();
                    assert_eq!(later, first, "{block} {installed} {from}");
                }
            }
            first
        });
        assert_ne!(both[0], both[1], "{block}");
    }
}

#[test]
fn the_installed_bach_lies_where_its_link_leads() {
    for runs in [false, true] {
        for (folder, verdict) in [("/usr/bin", Verdict::Problem), ("/opt/new", Verdict::Fine)] {
            let mut fake = Fake::healthy();
            fake.saves(OWN);
            fake.put("/usr/lib/pam.d/bach-lock", "");
            fake.program("/opt/new/bach", "");
            fake.take("/usr/bin/bach");
            let link = fake.root.join("usr/bin/bach");
            symlink("../../opt/new/bach", link).unwrap();
            for (program, _) in PROGRAMS_OF_OUR_LOCK {
                fake.program(&format!("{folder}/{program}"), "");
            }
            fake.status = runs.then(|| Err("no answer in time".to_string()));
            let found = fake.after_the_next_login();
            assert!(found.iter().all(|(one, _)| *one == verdict), "{found:?}");
            let says = match verdict {
                Verdict::Fine => "Bach locks with its own lock screen",
                _ => "Bach's own lock screen is missing (/opt/new/bach-lock)",
            };
            let is_said = found.iter().any(|(_, one)| one.starts_with(says));
            assert!(is_said, "{found:?}");
        }
    }
}

#[test]
fn a_bach_whose_variables_are_hidden_is_not_judged_by_those_of_the_shell() {
    let mut fake = Fake::healthy();
    fake.now().x11.as_mut().unwrap().state = X11State::Resting { in_ms: 4_000 };
    fake.take(&format!("/proc/{PID}/environ"));
    fake.systemd(
        "wayland-9",
        "inactive",
        "pipewire.service loaded failed failed x",
    );
    for group in [
        "Settings files",
        "Bach itself",
        "Screen sharing",
        "Session",
        "Theme",
        "Lock and idle",
        "X11 apps",
    ] {
        fake.finds(
            group,
            Verdict::NotChecked,
            "variables of the running Bach cannot be read",
            "",
        );
    }
    fake.finds("X11 apps", Verdict::Warning, "can start again in 4 s", "");
    fake.finds("Graphics", Verdict::Fine, "Bach draws with", "");
    fake.finds("Session", Verdict::Fine, "no portal runs now", "");
    fake.says_nothing_of("has no mistakes");
    fake.says_nothing_of("systemd does not know");
    fake.says_nothing_of("gave up on");
}

#[test]
fn a_monitor_whose_pictures_come_over_too_slowly_is_named_with_the_line_that_helps() {
    let mut fake = Fake::healthy();
    let mut status = usual();
    status.screens = vec![ScreenStatus {
        connector: 93,
        other_card: Some("0000:01:00.0".to_string()),
        crtc: 41,
        width: 3840,
        height: 2160,
        place: None,
        frames: 900,
        pictures: 1,
        locked_frames: 0,
        shows_locked: false,
        bared_frames: 0,
        mark: Mark::None,
        stages: Some(Stages {
            drawn: 6_000,
            read: 900,
            waited: 0,
            carried: 11_500,
            heard: 0,
            stretches: 20,
            slow: 5,
            ahead: false,
        }),
        captured: false,
    }];
    fake.status = Some(Ok(status.clone()));
    fake.finds(
        "Graphics",
        Verdict::Warning,
        "connector 93 of 0000:01:00.0 can run at half speed",
        "drawing-card \"0000:01:00.0\"",
    );
    let mut ahead = status.clone();
    for screen in &mut ahead.screens {
        screen.stages = screen.stages.map(|stages| Stages {
            ahead: true,
            ..stages
        });
    }
    fake.status = Some(Ok(ahead));
    fake.finds(
        "Graphics",
        Verdict::Warning,
        "connector 93 of 0000:01:00.0 misses some refreshes",
        "drawing-card \"0000:01:00.0\"",
    );
    fake.says_nothing_of("half speed");
    for (slow, said) in [
        (4, "too slow in 4 of 20 stretches"),
        (0, "was not too slow"),
    ] {
        for screen in &mut status.screens {
            screen.stages = screen.stages.map(|stages| Stages { slow, ..stages });
        }
        fake.status = Some(Ok(status.clone()));
        fake.finds("Graphics", Verdict::Fine, said, "");
        fake.says_nothing_of("half speed");
    }
}

#[test]
fn a_guarded_lock_needs_bach_s_guard_and_its_service_file() {
    let mut fake = Fake::healthy();
    fake.has(GUARDED);
    fake.finds(
        "Lock and idle",
        Verdict::Problem,
        "/etc/pam.d/bach-lock",
        "sudo install",
    );
    fake.finds(
        "Lock and idle",
        Verdict::Problem,
        "guard is missing (/usr/bin/bach-guard), so a lock could not be opened",
        "-p bach-guard",
    );
    fake.finds(
        "Lock and idle",
        Verdict::Warning,
        "own lock screen is missing (/usr/bin/bach-lock), so nothing can stand in for `my-lock`",
        "-p bach-lock",
    );
    fake.has_our_lock();
    fake.finds(
        "Lock and idle",
        Verdict::Fine,
        "Bach locks with `my-lock`",
        "",
    );
    fake.has(&PLAIN.replace("my-lock", "swaylock"));
    fake.locks(5, named("swaylock"));
    fake.tool("swaylock", "");
    fake.finds(
        "Lock and idle",
        Verdict::Problem,
        "no /etc/pam.d/swaylock",
        "",
    );
}

const SERVICE: &str = "how Bach checks your password is missing";
const PROGRAMS_OF_OUR_LOCK: [(&str, &str); 2] = [
    ("bach-guard", "Bach's password guard"),
    ("bach-lock", "Bach's own lock screen"),
];
const LOG_IN_ANEW: &str = "log out and in again";

fn needs_the_files_of_our_lock(block: &str, with: LockProgram, verdict: Verdict, fine: &str) {
    let mut fake = Fake::healthy();
    fake.locks(5, with);
    fake.has(block);
    let from_source = "in Bach's source folder";
    fake.finds("Lock and idle", verdict, SERVICE, from_source);
    fake.put("/usr/lib/pam.d/bach-lock", "");
    fake.says_nothing_of(SERVICE);
    for (program, called) in PROGRAMS_OF_OUR_LOCK {
        let file = format!("/usr/bin/{program}");
        let missing = format!("{called} is missing ({file})");
        fake.finds("Lock and idle", verdict, &missing, from_source);
        fake.finds("Lock and idle", verdict, &missing, LOG_IN_ANEW);
        let runs = fake.status.take();
        fake.finds("Lock and idle", verdict, &missing, from_source);
        fake.says_nothing_of(LOG_IN_ANEW);
        fake.status = runs;
        fake.put(&file, "");
        fake.says_nothing_of(&missing);
        let dead = format!("{called} cannot be started ({file})");
        fake.finds("Lock and idle", verdict, &dead, from_source);
        fake.take(&file);
        fake.tool(program, "");
        fake.says_nothing_of(called);
    }
    fake.finds("Lock and idle", Verdict::Fine, fine, "");
}

#[test]
fn bach_s_own_lock_needs_its_two_programs_and_the_service_file() {
    let fine = "Bach locks with its own lock screen, after 5 minutes without use";
    needs_the_files_of_our_lock(OWN, LockProgram::Own, Verdict::Problem, fine);
}

#[test]
fn what_stands_in_for_a_plain_program_is_looked_at_only_when_the_settings_ask_for_it() {
    let fine = "Bach locks with `my-lock`";
    needs_the_files_of_our_lock(FALLBACK, named("my-lock"), Verdict::Warning, fine);
    let fake = Fake::healthy();
    fake.says_nothing_of(SERVICE);
    for (_, called) in PROGRAMS_OF_OUR_LOCK {
        fake.says_nothing_of(called);
    }
}

#[test]
fn a_lock_program_that_is_missing_is_a_problem_only_where_bach_s_own_lock_cannot_take_its_place() {
    let gone = "the lock program `my-lock` is not installed";
    let locked = format!("{gone}, so a locked session could not be opened");
    let instead = format!("{gone}, so Bach's own lock takes its place");
    for (block, may) in [(GUARDED, true), (FALLBACK, true), (PLAIN, false)] {
        let mut fake = Fake::healthy();
        fake.has(block);
        fake.take("/usr/bin/my-lock");
        fake.finds("Lock and idle", Verdict::Problem, &locked, "install it");
        fake.has_our_lock();
        if !may {
            fake.finds("Lock and idle", Verdict::Problem, &locked, "install it");
            continue;
        }
        fake.finds("Lock and idle", Verdict::Warning, &instead, "install it");
        fake.stands(|lock| {
            lock.program = Some(instead_of("my-lock"));
            lock.prepared = misfits("could not start: gone");
        });
        assert_eq!(fake.report().count(Verdict::Problem), 0);
        for one in [
            "/usr/bin/bach-lock",
            "/usr/bin/bach-guard",
            "/usr/lib/pam.d/bach-lock",
        ] {
            fake.take(one);
            fake.finds("Lock and idle", Verdict::Problem, &locked, "install it");
            fake.has_our_lock();
        }
        fake.stands(|lock| lock.stands_in = misfits(LATE_LOCK));
        fake.finds("Lock and idle", Verdict::Problem, &locked, "install it");
        fake.finds("Lock and idle", Verdict::Warning, LATE_LOCK, LOG_IN_ANEW);
        let refuses = "PAM cannot load `pam_unix.so`, so the right password may be refused";
        for guard in [
            misfits("could not start: gone"),
            misfits("cannot check a password: there is no service file 'bach-lock' for PAM"),
            misfits("was not ready within 10 s"),
            Some(Prepared::Fits(vec![refuses.to_string()])),
        ] {
            fake.stands(|lock| {
                lock.state = LockState::Waiting { in_ms: 4_000 };
                lock.program = Some(instead_of("my-lock"));
                lock.guard = guard;
            });
            fake.finds("Lock and idle", Verdict::Problem, &locked, "install it");
        }
    }
    let mut fake = Fake::healthy();
    fake.has(&FALLBACK.replace("yes", "yes; restarts 0"));
    fake.says_nothing_of("stand in");
    fake.finds(
        "Lock and idle",
        Verdict::Fine,
        "Bach locks with `my-lock`",
        "",
    );
    fake.has_our_lock();
    fake.take("/usr/bin/my-lock");
    fake.finds("Lock and idle", Verdict::Problem, &locked, "install it");
    fake.has(&FALLBACK.replace("yes", "yes; restarts 1"));
    fake.finds("Lock and idle", Verdict::Warning, &instead, "install it");
}

#[test]
fn a_lock_program_that_is_missing_needs_no_service_file_where_ours_takes_its_place() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(&FALLBACK.replace("my-lock", "swaylock"));
    fake.locks(5, named("swaylock"));
    let instead = "`swaylock` is not installed, so Bach's own lock takes";
    fake.finds("Lock and idle", Verdict::Warning, instead, "install it");
    assert_eq!(fake.report().count(Verdict::Problem), 0);
    fake.tool("swaylock", "");
    assert_eq!(fake.report().count(Verdict::Problem), 1);
}

#[test]
fn files_that_belong_beside_bach_are_not_called_fine_when_nobody_knows_where_bach_lies() {
    let unseen = "whether `bach-guard` and `bach-lock` are there";
    for block in [OWN, GUARDED, FALLBACK] {
        let mut stopped = Fake::healthy();
        stopped.status = None;
        stopped.take("/usr/bin/bach");
        let mut hidden = Fake::healthy();
        hidden.take(&format!("/proc/{PID}/exe"));
        if block == OWN {
            hidden.locks(5, LockProgram::Own);
        }
        for mut fake in [stopped, hidden] {
            fake.has(block);
            for name in ["bach-guard", "bach-lock"] {
                fake.tool(name, "");
            }
            fake.put("/usr/lib/pam.d/bach-lock", "");
            fake.finds("Lock and idle", Verdict::NotChecked, unseen, "");
            fake.says_nothing_of("Bach locks with");
            if block != OWN {
                fake.take("/usr/bin/my-lock");
                fake.finds(
                    "Lock and idle",
                    Verdict::Problem,
                    "`my-lock` is not installed, so a locked session could not",
                    "",
                );
            }
        }
    }
}

type Change = fn(&mut LockStatus);

const LATE_LOCK: &str = "could not start: `bach-lock` beside bach could not be used when Bach started: No such file or directory";

#[test]
fn a_lock_that_stands_in_is_a_warning_while_it_can_start() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(FALLBACK);
    let states: [(Change, &str); 3] = [
        (
            |lock| lock.state = LockState::Held,
            "locked by Bach's own lock, which stands in for `my-lock`, 5 restarts are left",
        ),
        (
            |lock| {
                lock.state = LockState::Waiting { in_ms: 4_000 };
                lock.misfits = vec![(named("my-lock"), "could not start: gone".to_string())];
            },
            "locked by Bach; its own lock starts in 4 s and stands in for `my-lock`, 5 restarts are left; `my-lock` did not fit: it could not start: gone",
        ),
        (
            |lock| {
                lock.state = LockState::Held;
                lock.by_hand = true;
                lock.misfits = vec![(named("my-lock"), "could not start: gone".to_string())];
            },
            "locked by the lock program of `bachctl lock take`; Bach's own lock follows it, 5 restarts are left; `my-lock` did not fit: it could not start: gone",
        ),
    ];
    for (state, says) in states {
        fake.stands(|lock| {
            lock.program = Some(instead_of("my-lock"));
            state(lock);
        });
        fake.finds("Lock and idle", Verdict::Warning, says, "");
        assert_eq!(fake.report().count(Verdict::Problem), 0);
        fake.locker().guard = misfits(LATE_GUARD);
        fake.finds("Lock and idle", Verdict::Warning, says, "");
        fake.finds("Lock and idle", Verdict::Problem, LATE_GUARD, LOG_IN_ANEW);
    }
}

const LATE_GUARD: &str = "could not start: `bach-guard` beside bach could not be used when Bach started: No such file or directory (os error 2)";

#[test]
fn what_keeps_the_guard_from_checking_a_password_is_a_problem_before_the_first_lock() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(OWN);
    fake.locks(5, LockProgram::Own);
    assert_eq!(fake.report().count(Verdict::Problem), 0);
    let refuses = "PAM cannot load `pam_unix.so`, so the right password may be refused";
    for (guard, how) in [
        (Some(Prepared::Fits(vec![refuses.to_string()])), refuses),
        (misfits("was not ready within 10 s"), "was not ready within"),
        (misfits("cannot check a password: gone"), "cannot check a"),
    ] {
        fake.locker().guard = guard;
        let again = "bachctl lock check";
        fake.finds("Lock and idle", Verdict::Problem, how, again);
        assert_eq!(fake.report().count(Verdict::Problem), 1);
    }
    fake.locker().guard = misfits(LATE_GUARD);
    fake.finds("Lock and idle", Verdict::Problem, LATE_GUARD, LOG_IN_ANEW);
}

#[test]
fn the_check_of_the_lock_shows_the_lock_alone_with_who_was_asked_and_what_that_means() {
    let mut fake = Fake::locks_with_ours();
    let fine = "Bach locks with its own lock screen, after 5 minutes without use";
    let whole = format!(
        "Lock and idle\n  ok           {fine}\n  ok           {NO_WAY_PAST}: programs of yours may not read the keyboards, and neither a text console nor the login screen lets anybody in without a password\n\n{ASKED}.\nNothing speaks against the next lock.\n"
    );
    assert_eq!(fake.checked(), (true, whole));

    fake.put(
        "/h/.config/bach/wm.kdl",
        "version 1\nkeys {\n    bind \"Mod+x\" run \"swaylock\"\n}\n",
    );
    let (is_well, text) = fake.checked();
    assert!(is_well, "{text}");
    let but = format!(
        "\n\n{ASKED}.\nNothing speaks against the next lock, but mind the warning above.\n"
    );
    assert!(text.ends_with(&but), "{text}");

    fake.take("/h/.config/bach/wm.kdl");
    fake.take(&format!("/proc/{PID}/environ"));
    let (is_well, text) = fake.checked();
    assert!(is_well, "{text}");
    let but = format!(
        "\n\n{ASKED}.\nNothing speaks against the next lock, but not everything could be checked.\n"
    );
    assert!(text.ends_with(&but), "{text}");
    fake.process(PID, &["bach", "--tty"], "/usr/bin/bach");

    fake.locker().guard = misfits("cannot check a password: no file");
    let (is_well, text) = fake.checked();
    assert!(!is_well, "{text}");
    let one =
        format!("\n\n{ASKED}.\nDo not rely on the lock before the problem above is repaired.\n");
    assert!(text.ends_with(&one), "{text}");
    fake.take("/usr/lib/pam.d/bach-lock");
    let (is_well, text) = fake.checked();
    assert!(!is_well, "{text}");
    let more = "\nDo not rely on the lock before the problems above are repaired.\n";
    assert!(text.ends_with(more), "{text}");
}

#[test]
fn a_check_of_the_lock_that_could_ask_nobody_fails_and_says_why() {
    let not_known = "It is not known whether the next lock would work: ";
    let ends = |fake: &Fake, why: &str| {
        let (is_well, text) = fake.checked();
        assert!(!is_well, "{text}");
        assert!(text.ends_with(&format!("\n\n{not_known}{why}\n")), "{text}");
        assert!(!text.contains("Nothing speaks"), "{text}");
        assert_eq!(text.matches("whether the next lock would work").count(), 1);
    };
    let mut fake = Fake::locks_with_ours();
    let locked = "the session is locked";
    fake.asked = Some(Err(locked.to_string()));
    ends(&fake, locked);
    let not_checked = format!("whether the next lock would work: {locked}");
    fake.finds("Lock and idle", Verdict::NotChecked, &not_checked, "");
    assert!(!fake.report().has_problems());

    fake.asked = Some(Ok(ASKED.to_string()));
    fake.says_nothing_of("whether the next lock would work");
    fake.status = Some(Err("no answer in time".to_string()));
    ends(&fake, "no answer in time");
    fake.status = None;
    ends(&fake, "no Bach runs");

    let mut fake = Fake::that_locks_nothing();
    fake.asked = None;
    ends(
        &fake,
        "by the settings that it runs with, Bach locks nothing by itself",
    );
    fake.says_nothing_of("whether the next lock would work");
    fake.take("/usr/bin/bach");
    fake.saves(&PLAIN.replace("my-lock", "gone"));
    fake.status = None;
    let (is_well, text) = fake.checked();
    assert!(!is_well, "{text}");
    let both = format!(
        "\n{not_known}no Bach runs\nDo not rely on the lock before the problem above is repaired.\n"
    );
    assert!(text.ends_with(&both), "{text}");
}

#[test]
fn what_bach_found_earlier_is_told_and_counts_for_nothing_when_it_could_not_be_asked_anew() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(GUARDED);
    let older = "the session is locked";
    let worst = |fake: &Fake| fake.lock_group().iter().map(|found| found.verdict).max();
    let found: [Change; 5] = [
        |lock| lock.guard = misfits("cannot check a password: no file"),
        |lock| lock.prepared = misfits("speaks `guarded 2`"),
        |lock| lock.program = Some(instead_of("my-lock")),
        |lock| lock.prepared = Some(Prepared::Fits(vec!["no font".to_string()])),
        |lock| lock.stands_in = misfits("was not ready within 10 s"),
    ];
    for (at, found) in found.into_iter().enumerate() {
        fake.stands(found);
        fake.asked = Some(Ok(ASKED.to_string()));
        assert!(worst(&fake) >= Some(Verdict::Warning), "{at}");
        fake.says_nothing_of("which may be repaired by now");
        fake.asked = Some(Err(older.to_string()));
        assert_eq!(worst(&fake), Some(Verdict::NotChecked), "{at}");
        let earlier = "what Bach found when it last asked, which may be repaired by now: lock: ";
        fake.finds("Lock and idle", Verdict::NotChecked, earlier, "");
        let (is_well, text) = fake.checked();
        assert!(!is_well, "{text}");
        let ends = format!("\n\nIt is not known whether the next lock would work: {older}\n");
        assert!(text.ends_with(&ends), "{text}");
    }
    let sure: [(Change, Verdict); 3] = [
        (|lock| lock.back = WayBack::NoStarter, Verdict::Problem),
        (|lock| lock.unheld = true, Verdict::Problem),
        (
            |lock| {
                lock.state = LockState::Held;
                lock.program = Some(instead_of("my-lock"));
            },
            Verdict::Warning,
        ),
    ];
    for (at, (now, verdict)) in sure.into_iter().enumerate() {
        fake.stands(now);
        assert_eq!(worst(&fake), Some(verdict), "{at}");
        fake.says_nothing_of("which may be repaired by now");
    }
}

#[test]
fn what_bach_found_earlier_does_not_keep_its_own_lock_from_taking_a_place() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(&GUARDED.replace("my-lock", "gone"));
    fake.stands(|lock| {
        lock.program = Some(named("gone"));
        lock.prepared = misfits("could not start: gone");
        lock.guard = misfits("cannot check a password: no file");
    });
    let missing = "the lock program `gone` is not installed, so ";
    let closed = format!("{missing}a locked session could not be opened");
    fake.finds("Lock and idle", Verdict::Problem, &closed, "install it");
    fake.asked = Some(Err("too late".to_string()));
    let ours =
        "`gone` is not installed, and whether Bach's own lock can take its place is not known";
    fake.finds("Lock and idle", Verdict::Warning, ours, "install it");
}

#[test]
fn what_bach_says_of_a_lock_that_is_on_counts_although_it_can_ask_nobody_anew() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    fake.has(GUARDED);
    fake.asked = Some(Err("the session is locked".to_string()));
    let how = "could not start: no such file";
    let states: [(Change, Verdict); 2] = [
        (
            |lock| lock.guard = misfits("could not start: no such file"),
            Verdict::Problem,
        ),
        (
            |lock| lock.stands_in = misfits("could not start: no such file"),
            Verdict::Warning,
        ),
    ];
    for (state, verdict) in states {
        fake.stands(|lock| {
            lock.state = LockState::Held;
            lock.by_hand = true;
            state(lock);
        });
        fake.finds("Lock and idle", verdict, how, "");
        fake.says_nothing_of("which may be repaired by now");
        fake.take("/usr/bin/my-lock");
        let closed = "so a locked session could not be opened";
        fake.finds("Lock and idle", Verdict::Problem, closed, "install it");
        fake.tool("my-lock", "");
    }
}

#[test]
fn a_lock_program_that_nobody_could_look_at_leaves_the_question_open() {
    let ends = |fake: &Fake, well: bool, line: &str| {
        let (is_well, text) = fake.checked();
        assert_eq!(is_well, well, "{text}");
        assert!(text.ends_with(&format!("\n{line}\n")), "{text}");
    };
    let mut fake = Fake::healthy();
    ends(&fake, true, "Nothing speaks against the next lock.");
    fake.says_nothing_of("whether the next lock would work");
    fake.take(&format!("/proc/{PID}/environ"));
    let why = "its lock program checks the password by itself, so Bach cannot ask it, and nobody looked whether it is installed";
    let open = format!("hether the next lock would work: {why}");
    ends(&fake, false, &format!("It is not known w{open}"));
    let says = format!("w{open}");
    fake.finds("Lock and idle", Verdict::NotChecked, &says, "");
    fake.has(GUARDED);
    fake.asked = Some(Ok(ASKED.to_string()));
    let but = "Nothing speaks against the next lock, but not everything could be checked.";
    ends(&fake, true, but);
}

#[test]
fn every_bach_is_asked_about_the_next_lock_but_one_that_says_that_it_locks_nothing() {
    let asks = |goes_by: &str| {
        lock::may_lock(&Status {
            lock_line: Some(goes_by.to_string()),
            ..usual()
        })
    };
    for goes_by in [OWN, UNASKED, "too long to be shown here"] {
        assert!(asks(goes_by), "{goes_by}");
    }
    assert!(!asks(NEVER));
}

#[test]
fn the_check_of_the_lock_is_drawn_in_a_terminal_with_a_mark_for_its_result() {
    let mut fake = Fake::locks_with_ours();
    let look = |width, coloured| Look { width, coloured };
    let drawn = |fake: &Fake, look: &Look| lock_checked(&fake.machine()).drawn(look);
    let whole = format!(
        "\n✓ Lock and idle\n    ✓ Bach locks with its own lock screen, after 5 minutes without use\n    ✓ {NO_WAY_PAST}: programs of yours may not read the keyboards, and neither a text console nor the login screen lets anybody in without a password\n\n{ASKED}.\n✓ Nothing speaks against the next lock.\n"
    );
    assert_eq!(drawn(&fake, &look(200, false)), whole);
    let narrow = drawn(&fake, &look(5, false));
    assert_eq!(narrow, drawn(&fake, &look(40, false)));
    assert!(
        narrow.lines().all(|line| line.chars().count() <= 40),
        "{narrow}"
    );
    assert!(narrow.ends_with("\n✓ Nothing speaks against the next lock.\n"));
    fake.asked = Some(Err("the session is locked".to_string()));
    let text = drawn(&fake, &look(100, true));
    let mark = "\n\u{1b}[34m?\u{1b}[0m It is not known whether the next lock would work: the session is locked\n";
    assert!(text.ends_with(mark), "{text}");
}

#[test]
fn a_file_that_bach_took_no_notice_of_since_its_start_asks_for_a_new_login() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    let gone = vec![(LockProgram::Own, LATE_LOCK.to_string())];
    let states: [Change; 3] = [
        |lock| lock.state = LockState::Waiting { in_ms: 8_000 },
        |lock| {
            lock.state = LockState::Held;
            lock.by_hand = true;
        },
        |lock| {
            lock.state = LockState::GaveUp;
            lock.left = 0;
            lock.back = WayBack::Another;
        },
    ];
    for state in states {
        for block in [OWN, "lock { restarts 100 }"] {
            fake.has(block);
            fake.stands(|lock| {
                lock.program = Some(LockProgram::Own);
                lock.misfits = gone.clone();
                state(lock);
            });
            let own = format!("Bach's own lock did not fit: it {LATE_LOCK}");
            fake.finds("Lock and idle", Verdict::Problem, &own, LOG_IN_ANEW);
            fake.stands(|lock| {
                lock.program = Some(LockProgram::Own);
                lock.guard = misfits(LATE_GUARD);
                state(lock);
            });
            fake.finds("Lock and idle", Verdict::Problem, LATE_GUARD, LOG_IN_ANEW);
        }
    }
    fake.has(OWN);
    fake.stands(|lock| {
        lock.program = Some(LockProgram::Own);
        lock.prepared = misfits(LATE_LOCK);
    });
    fake.finds("Lock and idle", Verdict::Problem, LATE_LOCK, LOG_IN_ANEW);
}

#[test]
fn the_words_of_a_lock_program_change_neither_what_is_found_nor_the_advice() {
    let mut fake = Fake::healthy();
    fake.has_our_lock();
    let states: [fn(&str) -> Prepared; 2] = [
        |words| Prepared::Misfits(format!("could not start: {words}")),
        |words| Prepared::Fits(vec![words.to_string()]),
    ];
    for asked in [Ok(ASKED.to_string()), Err("too late".to_string())] {
        fake.asked = Some(asked);
        for state in states {
            let mut found = |words: &str| {
                fake.has(&GUARDED.replace("\"my-lock\"", &format!("\"my-lock\" \"{words}\"")));
                fake.stands(|lock| {
                    lock.program = Some(named(&format!("my-lock \"{words}\"")));
                    lock.prepared = Some(state(words));
                });
                let found = fake.of_the_lock().into_iter();
                let found: Vec<_> = found.map(|one| (one.verdict, one.fix)).collect();
                (found, fake.checked().0)
            };
            let usual = found("a person");
            assert!(!usual.0.is_empty());
            for words in ["could not be used when Bach started", "degraded: of it"] {
                assert_eq!(found(words), usual, "{words}");
            }
        }
    }
}

#[test]
fn apps_that_draw_without_the_graphics_card_are_named() {
    let fake = Fake::healthy();
    fake.process(
        705,
        &["/opt/chrome/chrome --type=gpu-process --use-angle=gl"],
        "/opt/chrome/chrome",
    );
    fake.finds(
        "Graphics",
        Verdict::Fine,
        "use the graphics card: chrome",
        "",
    );
    fake.process(
        706,
        &[
            "/usr/lib/electron39/electron",
            "--type=gpu-process",
            "--user-data-dir=/h/.config/Claude",
            "--use-gl=disabled",
        ],
        "/usr/lib/electron39/electron",
    );
    fake.finds(
        "Graphics",
        Verdict::Warning,
        "processor time: Claude",
        "hardware acceleration",
    );
    let title =
        "electron --type=gpu-process --user-data-dir=/h/.config/Old Notes --use-gl=disabled";
    fake.process(708, &[title], "/usr/lib/electron39/electron");
    let folder = "--user-data-dir=/h/.config/Visual Studio Code";
    let words = [
        "electron",
        "--type=gpu-process",
        folder,
        "--use-gl=disabled",
    ];
    fake.process(709, &words, "/usr/lib/electron39/electron");
    fake.finds(
        "Graphics",
        Verdict::Warning,
        "Claude, Old Notes, Visual Studio Code",
        "",
    );
    fake.take("/dev/dri/renderD128");
    fake.finds("Graphics", Verdict::Problem, "renderD", "");
}

#[test]
fn apps_of_another_user_are_named_as_such() {
    let mut fake = Fake::healthy();
    fake.uid = fake.uid.wrapping_add(1);
    fake.process(
        705,
        &["/usr/lib/chromium/chromium --type=gpu-process --use-angle=gl"],
        "/usr/lib/chromium/chromium",
    );
    fake.finds(
        "Graphics",
        Verdict::Fine,
        "use the graphics card: chromium (another user)",
        "",
    );
}

#[test]
fn an_app_that_hides_its_processes_is_not_said_to_be_absent() {
    let fake = Fake::healthy();
    fake.finds("Graphics", Verdict::Fine, "no Chrome or Electron app", "");
    let words = [
        "/proc/self/exe",
        "--type=utility",
        "--user-data-dir=/h/.config/Bitwarden",
    ];
    fake.process(705, &words, "/usr/lib/electron39/electron");
    fake.take("/proc/705/exe");
    fake.finds("Graphics", Verdict::NotChecked, "hide it: Bitwarden", "");
    fake.says_nothing_of("no Chrome or Electron app");
    let notes = |kind: &'static str, folder: &'static str| ["/proc/self/exe", kind, folder];
    let shown = notes("--type=gpu-process", "--user-data-dir=/h/work/Notes");
    fake.process(706, &shown, "/usr/lib/electron39/electron");
    let same = notes("--type=utility", "--user-data-dir=/h/work/Notes");
    fake.process(707, &same, "/x");
    fake.take("/proc/707/exe");
    let other = notes("--type=utility", "--user-data-dir=/h/own/Notes");
    fake.process(708, &other, "/x");
    fake.take("/proc/708/exe");
    let hidden = "hide it: /h/own/Notes, Bitwarden";
    fake.finds("Graphics", Verdict::NotChecked, hidden, "");
}

fn look(width: usize) -> Look {
    Look {
        width,
        coloured: false,
    }
}

#[test]
fn a_quiet_group_is_one_line_and_a_loud_one_tells_only_what_is_wrong() {
    let fake = Fake::healthy();
    fake.themes("prefer-dark", "adw-gtk3");
    fs::remove_dir_all(fake.root.join("usr/share/themes")).unwrap();
    let report = fake.report();
    let text = report.drawn(&look(80), false);
    let sharing = "✓ Screen sharing  PipeWire · the portal · its settings · it answers · picking\n                  with the mouse\n";
    assert!(text.contains(sharing), "{text}");
    assert!(text.contains("! Theme           "), "{text}");
    assert!(
        text.contains("    ! the GTK theme `adw-gtk3` is not installed"),
        "{text}"
    );
    assert!(!text.contains("you pick a screen"), "{text}");
    assert!(!text.contains('\u{1b}'));
    let all = report.drawn(&look(80), true);
    assert!(all.contains("    ✓ you pick a screen"), "{all}");
    for finding in report.groups.iter().flat_map(|group| &group.findings) {
        assert!(
            all.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains(&finding.says)
        );
    }
}

#[test]
fn lines_fit_the_terminal_and_a_fix_stays_whole() {
    let report = Report {
        groups: vec![Group {
            name: "Theme",
            findings: vec![
                Finding::fine("ok".repeat(3)).in_short("a word and another ".repeat(5)),
                Finding::problem("one word after the other ".repeat(9))
                    .with(vec!["more of the same ".repeat(9)])
                    .fixed_by("run this very long command ".repeat(9).trim()),
            ],
        }],
    };
    assert_eq!(
        report.drawn(&look(5), false),
        report.drawn(&look(40), false)
    );
    let text = report.drawn(&look(50), false);
    let fix = "run this very long command ".repeat(9);
    assert!(text.contains(&format!("fix: {}\n", fix.trim())), "{text}");
    let lines = text.lines().filter(|line| !line.contains("fix:"));
    for line in lines {
        assert!(line.chars().count() <= 50, "{line:?}");
    }
    let long = format!("lock {{ program \"{}\" }}", "/folder".repeat(99));
    let kinds = [
        Verdict::Fine,
        Verdict::NotChecked,
        Verdict::Warning,
        Verdict::Problem,
    ];
    let findings = |_| {
        let found = kinds.iter().map(|kind| Finding::of(*kind, "a word"));
        found
            .map(|finding| finding.fixed_by(long.as_str()))
            .collect()
    };
    let report = Report {
        groups: (0..9)
            .map(findings)
            .map(|findings| Group {
                name: "Theme",
                findings,
            })
            .collect(),
    };
    assert!(report.text().contains(&long));
    let coloured = Look {
        coloured: true,
        ..look(40)
    };
    for look in [look(40), coloured] {
        let mut text = report.drawn(&look, false);
        assert!(text.contains(&long), "{text}");
        for colour in ["0", "1", "2", "31", "32", "33", "34", "36"] {
            text = text.replace(&format!("\u{1b}[{colour}m"), "");
        }
        for line in text.lines().filter(|line| !line.contains("fix:")) {
            assert!(line.chars().count() <= 40, "{line:?}");
        }
        assert!(text.contains("9 not checked"), "{text}");
    }
}

#[test]
fn colours_stand_around_the_words_and_never_come_from_a_name() {
    let report = Report {
        groups: vec![Group {
            name: "Theme",
            findings: vec![Finding::problem("a \u{1b}[31mred name")],
        }],
    };
    let coloured = Look {
        coloured: true,
        ..look(80)
    };
    let text = report.drawn(&coloured, false);
    assert!(text.contains("\u{1b}[31m✗\u{1b}[0m"), "{text:?}");
    assert!(text.contains("a [31mred name"), "{text:?}");
    assert!(text.contains("\u{1b}[31m■\u{1b}[0m"), "{text:?}");
}

#[test]
fn only_a_terminal_that_can_show_marks_gets_them() {
    let looked = |set: &[(&str, &str)], columns| {
        let variable = |name: &str| {
            let found = set.iter().find(|(known, _)| *known == name);
            found.map(|(_, value)| std::ffi::OsString::from(value))
        };
        Look::on_a_terminal(columns, variable)
    };
    let kitty = [("TERM", "xterm-kitty"), ("LANG", "en_US.UTF-8")];
    let seen = looked(&kitty, Some(90)).unwrap();
    assert!(seen.coloured);
    assert_eq!(seen.width, 90);
    assert_eq!(looked(&kitty, None).unwrap().width, 80);
    assert_eq!(looked(&kitty, Some(0)).unwrap().width, 80);
    assert_eq!(looked(&kitty, Some(400)).unwrap().width, 100);
    assert_eq!(looked(&kitty, Some(5)).unwrap().width, 5);
    let plain = [kitty.as_slice(), &[("NO_COLOR", "1")]].concat();
    assert!(!looked(&plain, None).unwrap().coloured);
    assert_eq!(looked(&[("LANG", "C.utf8")], None), None);
    assert_eq!(looked(&[("TERM", "linux"), ("LANG", "C.utf8")], None), None);
    assert_eq!(looked(&[("TERM", "dumb"), ("LANG", "C.utf8")], None), None);
    assert_eq!(looked(&[("TERM", "xterm")], None), None);
    let latin = [kitty.as_slice(), &[("LC_ALL", "C")]].concat();
    assert_eq!(looked(&latin, None), None);
}

#[test]
fn x11_apps_need_both_programs_and_a_bach_that_offers_them() {
    let mut fake = Fake::healthy();
    fake.now().x11 = None;
    fake.finds("X11 apps", Verdict::Problem, "offers them nothing", "");
    fake.take("/usr/bin/bach-xwayland-satellite");
    fake.says_nothing_of("offers them nothing");
    fake.status = Some(Ok(usual()));
    fake.now().x11.as_mut().unwrap().state = X11State::Resting { in_ms: 4_000 };
    fake.finds("X11 apps", Verdict::Warning, "can start again in 4 s", "");
    fake.finds(
        "X11 apps",
        Verdict::Warning,
        "xwayland-satellite is not installed",
        "pacman -S xwayland-satellite",
    );
    fake.tool("xwayland-satellite", "");
    fake.finds(
        "X11 apps",
        Verdict::Warning,
        "lacks Bach's repairs",
        "cargo xtask satellite",
    );
    fake.take("/usr/bin/Xwayland");
    fake.finds(
        "X11 apps",
        Verdict::Warning,
        "Xwayland is not installed",
        "pacman -S xorg-xwayland",
    );
}

#[test]
fn a_tool_that_hangs_or_floods_does_not_hold_the_doctor() {
    let fake = Fake::healthy();
    fake.tool("busctl", "exec yes");
    fake.finds("Theme", Verdict::NotChecked, "such as Chrome hear", "");
    fake.tool("gsettings", "exec sleep 60");
    let begun = std::time::Instant::now();
    fake.finds(
        "Theme",
        Verdict::NotChecked,
        "`gsettings` did not answer in time",
        "",
    );
    fake.tool("gsettings", "test $3 = color-scheme && echo \"'default'\"");
    for theme in ["GTK", "icon", "cursor"] {
        let says = format!("the {theme} theme: `gsettings");
        fake.finds("Theme", Verdict::NotChecked, &says, "");
    }
    fake.tool("systemctl", "exit 1");
    for says in ["which session", "graphical session runs", "failed to start"] {
        fake.finds("Session", Verdict::NotChecked, says, "");
    }
    fake.tool("gsettings", "exec sleep 60 >&-");
    fake.finds("Theme", Verdict::NotChecked, "failed", "");
    assert!(begun.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn nothing_in_a_name_can_change_the_terminal() {
    let fake = Fake::healthy();
    fake.process(
        706,
        &["x", "--type=gpu-process", "--use-gl=disabled"],
        "/x/\u{1b}[31mred",
    );
    let text = fake.report().text();
    assert!(text.contains("[31mred"), "{text}");
    assert!(!text.contains('\u{1b}'));
}

const STARTS_POWER: &str = "version 1\nautostart \"/usr/bin/bach-power\"\n";
const POWER: &str = "Power";
const HELPERS: &str = "Desktop helpers";

fn with_power(names: &str) -> Fake {
    let fake = Fake::healthy();
    fake.put("/h/.config/bach/wm.kdl", STARTS_POWER);
    fake.tool(
        "busctl",
        &format!(
            "case \"$*\" in *NameHasOwner*) echo 'b false';; *ListActivatableNames*) echo '{names}';; *) echo 'v v u 1';; esac"
        ),
    );
    fake
}

#[test]
fn a_session_without_a_program_that_shows_notifications_is_a_warning() {
    let says = "no program shows notifications";
    let fake = with_power("as 1 \"org.freedesktop.DBus\"");
    fake.finds(HELPERS, Verdict::Warning, says, "autostart \"mako\"");
    let fake = with_power("as 2 \"org.freedesktop.DBus\" \"org.freedesktop.Notifications\"");
    fake.finds(HELPERS, Verdict::Fine, "a program shows notifications", "");
    fake.tool("busctl", "echo 'b true'");
    fake.finds(HELPERS, Verdict::Fine, "a program shows notifications", "");
    fake.tool("busctl", "exit 1");
    let unclear = "whether a program shows notifications";
    fake.finds(HELPERS, Verdict::NotChecked, unclear, "");
}

#[test]
fn a_power_file_without_bach_power_is_a_warning() {
    let fake = Fake::healthy();
    fake.put("/h/.config/bach/power.kdl", "version 1\nbattery-low 20\n");
    let says = "power.kdl changes nothing";
    fake.finds(POWER, Verdict::Warning, says, "autostart \"bach-power\"");
    fake.process(703, &["bach-power"], "/usr/bin/bach-power");
    fake.says_nothing_of(says);
    let fake = with_power("as 0");
    fake.put("/h/.config/bach/power.kdl", "version 1\nbattery-low 20\n");
    fake.says_nothing_of(says);
    let ends = "wm.kdl starts bach-power, but it does not run";
    fake.finds(POWER, Verdict::Warning, ends, "in a terminal");
}

const OF_A_LAPTOP: &str = "sleep yes\\nbattery 83\\nlid bach\\nbutton bach";
const LID_AND_BUTTON: &str = "lid-closed-on-battery sleep\npower-button ask";

#[test]
fn what_works_of_sleep_battery_lid_and_power_button_is_told_one_by_one() {
    let fake = Fake::healthy();
    fake.finds(POWER, Verdict::Fine, "has no battery and no lid", "");
    fake.says_nothing_of("closing the lid");
    fake.works(OF_A_LAPTOP);
    fake.process(703, &["bach-power"], "/usr/bin/bach-power");
    fake.tool("bach-logout", "exit 0");
    for says in [
        "the computer can sleep",
        "the battery is at 83%",
        "the system decides what closing the lid does",
        "the power button opens the menu",
        "bach-power runs",
    ] {
        fake.finds(POWER, Verdict::Fine, says, "");
    }
    fake.works(&OF_A_LAPTOP.replace("button bach", "button system"));
    let theirs = "the system decides what the power button does";
    fake.finds(POWER, Verdict::Fine, theirs, "");
    fake.works(OF_A_LAPTOP);
    fake.saves(&format!("{PLAIN}\n{LID_AND_BUTTON}"));
    for says in [
        "closing the lid does what config.kdl says",
        "the power button does what config.kdl says",
    ] {
        fake.finds(POWER, Verdict::Fine, says, "");
    }
}

#[test]
fn why_a_computer_cannot_sleep_is_told_with_what_to_do() {
    let fake = Fake::healthy();
    for (why, says, fix) in [
        ("unsupported", "Linux finds no way", "BIOS"),
        ("forbidden", "the system's settings forbid it", "sleep.conf"),
        ("password", "an administrator's password", "loginctl"),
    ] {
        fake.works(&format!("sleep no {why}\\nbattery none\\nlid none"));
        fake.finds(POWER, Verdict::Warning, says, fix);
    }
    let unclear = "whether the computer can sleep";
    fake.works("sleep no logind\\nbattery none\\nlid unknown\\nbutton unknown");
    fake.finds(POWER, Verdict::NotChecked, unclear, "");
    fake.finds(POWER, Verdict::NotChecked, "who decides about the lid", "");
    fake.says_nothing_of("the system decides");
    fake.take("/usr/bin/bach-power");
    fake.finds(POWER, Verdict::NotChecked, unclear, "");
}

#[test]
fn a_lid_or_a_button_that_the_system_kept_is_a_problem() {
    let mut fake = Fake::healthy();
    fake.works("sleep yes\\nbattery 83\\nlid system\\nbutton system");
    fake.saves(&format!("{PLAIN}\n{LID_AND_BUTTON}"));
    for says in [
        "config.kdl says what closing the lid does, but the system",
        "config.kdl says what the power button does, but the system",
    ] {
        fake.finds(POWER, Verdict::Problem, says, "start it again");
    }
    fake.status = None;
    fake.finds(POWER, Verdict::NotChecked, "who decides about the lid", "");
    fake.take("/usr/bin/bach-power");
    let menu = "bach-logout, is not installed";
    fake.finds(POWER, Verdict::Problem, menu, "bach-logout");
    let by_itself = Fake::healthy();
    by_itself.says_nothing_of(menu);
    by_itself.works(OF_A_LAPTOP);
    by_itself.finds(POWER, Verdict::Problem, menu, "bach-logout");
}

#[test]
fn a_power_profile_that_nobody_can_switch_is_a_warning() {
    let fake = Fake::healthy();
    fake.works("sleep yes\\nbattery 83\\nprofile balanced\\nprofiles power-saver balanced");
    let fine = "the power profile is balanced";
    fake.finds(POWER, Verdict::Fine, fine, "");
    let sets = |fake: &Fake, on_battery: &str| {
        let text = format!("version 1\nprofile-on-battery {on_battery}\n");
        fake.put("/h/.config/bach/power.kdl", &text);
    };
    sets(&fake, "power-saver");
    fake.finds(POWER, Verdict::Fine, fine, "");
    sets(&fake, "performance");
    let lacks = "sets the power profile performance, which this computer does not have";
    fake.finds(POWER, Verdict::Warning, lacks, "power-saver balanced");
    fake.works("sleep yes\\nbattery 83\\nprofile none\\nprofiles none");
    let nobody = "power.kdl sets a power profile, but no program here can switch it";
    let installs = "power-profiles-daemon, or start it if it is installed";
    fake.finds(POWER, Verdict::Warning, nobody, installs);
    fake.take("/h/.config/bach/power.kdl");
    let offers = "no program here offers power profiles";
    fake.finds(POWER, Verdict::Fine, offers, "");
}

#[test]
fn a_screen_that_cannot_be_dimmed_is_a_warning_only_when_the_file_dims_it() {
    let fake = Fake::healthy();
    let says = "Linux finds no brightness to change here";
    fake.works("sleep yes\\nbattery 83\\nbacklight none");
    fake.says_nothing_of(says);
    let text = "version 1\ndim-on-battery-to 70\n";
    fake.put("/h/.config/bach/power.kdl", text);
    fake.finds(POWER, Verdict::Warning, says, "dim-on-battery-to");
    fake.works("sleep yes\\nbattery 83\\nbacklight yes");
    let says = "Linux finds a screen here that can be dimmed";
    fake.finds(POWER, Verdict::Fine, says, "");
}

#[test]
fn a_charge_that_is_not_limited_as_the_file_says_is_a_warning() {
    use Verdict::{Fine, Warning};
    let fake = Fake::healthy();
    let on = "the battery is charged only to 80%";
    let off = "can be charged only to 80%; `charge-limit yes`";
    let none = "UPower finds no way to do it here";
    let silent = "UPower does not answer, so Bach cannot see";
    let full = "but it is still charged fully";
    for (wants, limit, verdict, says, fix) in [
        ("", "on", Fine, on, ""),
        ("", "off", Fine, off, ""),
        ("", "none", Fine, none, ""),
        ("", "no upower", Fine, silent, ""),
        ("charge-limit yes", "on", Fine, on, ""),
        ("charge-limit yes", "off", Warning, full, "in a terminal"),
        (
            "charge-limit yes",
            "none",
            Warning,
            none,
            "`charge-limit` out",
        ),
        ("charge-limit yes", "no upower", Warning, silent, "upower"),
        (
            "charge-limit no",
            "on",
            Warning,
            "charged fully, but",
            "in a terminal",
        ),
        ("charge-limit no", "off", Fine, off, ""),
        ("charge-limit no", "none", Fine, none, ""),
        ("charge-limit no", "no upower", Warning, silent, "upower"),
        ("manage no\ncharge-limit yes", "off", Fine, off, ""),
    ] {
        fake.put(
            "/h/.config/bach/power.kdl",
            &format!("version 1\n{wants}\n"),
        );
        fake.works(&format!(
            "sleep yes\\nbattery 83\\nlimit {limit}\\nlimit-at 80"
        ));
        fake.finds(POWER, verdict, says, fix);
    }
    fake.works("sleep yes\\nbattery 83\\nlimit on\\nlimit-at none");
    fake.finds(POWER, Fine, "the battery is charged only in part", "");
    fake.works("sleep yes\\nbattery none\\nlimit no upower");
    fake.says_nothing_of(silent);
}

#[test]
fn a_laptop_that_nobody_watches_is_a_warning_unless_another_program_does() {
    let fake = Fake::healthy();
    fake.works(OF_A_LAPTOP);
    let says = "nothing warns you when the battery runs low";
    fake.finds(
        POWER,
        Verdict::Warning,
        says,
        "write `manage no` in power.kdl",
    );
    fake.put("/h/.config/bach/power.kdl", "version 1\nmanage no\n");
    fake.says_nothing_of(says);
    fake.finds(POWER, Verdict::Fine, "leaves the battery", "");
}

#[test]
fn an_installed_bach_is_mended_with_its_package_and_not_from_the_source() {
    let mut fake = Fake::healthy();
    fake.locks(5, LockProgram::Own);
    fake.has(OWN);
    fake.put("/usr/share/bach/templates/config.kdl", "");
    let file = "/h/.local/share/xdg-desktop-portal/bach-portals.conf";
    fake.take(file);
    fake.take(CHOOSER_AT);
    fake.take("/usr/bin/bach-xwayland-satellite");
    let missing = [
        ("Lock and idle", SERVICE),
        ("Lock and idle", "Bach's password guard is missing"),
        ("Screen sharing", "how to share screens in Bach is missing"),
        ("Screen sharing", "but not a window"),
        ("X11 apps", "xwayland-satellite is not installed"),
    ];
    let looks = |fake: &Fake, fix: &str| {
        for (group, says) in missing {
            let found = fake.report();
            let told = found
                .groups
                .iter()
                .filter(|one| one.name == group)
                .flat_map(|one| &one.findings)
                .find(|finding| finding.says.contains(says))
                .and_then(|finding| finding.fix.clone())
                .unwrap_or_else(|| panic!("no {says:?} in:\n{}", found.text()));
            assert!(told.starts_with(fix), "{says}: {told}");
        }
    };
    looks(&fake, "install Bach again");
    let runs = fake.status.take();
    looks(&fake, "install Bach again");
    fake.status = runs;
    fake.put(
        "/h/.config/xdg-desktop-portal/portals.conf",
        "[preferred]\ndefault=gtk\n",
    );
    fake.finds(
        "Screen sharing",
        Verdict::Problem,
        "does not have `wlr` share screens",
        "install -Dm644 /usr/share/xdg-desktop-portal/bach-portals.conf /h/.config/xdg-desktop-portal/bach-portals.conf",
    );
    fake.process(PID, &["bach", "--tty"], "/src/target/release/bach");
    fake.tool("xwayland-satellite", "");
    fake.finds(
        "X11 apps",
        Verdict::Warning,
        "lacks Bach's repairs",
        "in Bach's source folder: cargo xtask satellite",
    );
}

#[test]
fn a_wm_kdl_that_starts_no_bar_beside_bach_desktop_is_a_warning() {
    let says = "your own wm.kdl starts no bar";
    let own = "/h/.config/bach/wm.kdl";
    let bar = "/usr/share/bach/desktop/bar.jsonc";
    let fake = Fake::healthy();
    fake.put(own, "version 1\n");
    fake.says_nothing_of(says);
    fake.put(bar, "");
    let line = "autostart \"waybar\" \"--config\" \"/usr/share/bach/desktop/bar.jsonc\"";
    fake.finds("Settings files", Verdict::Warning, says, line);
    for starts in [
        "autostart \"waybar\"",
        "autostart-always \"/usr/bin/quickshell\"",
        "autostart \"sh\" \"-c\" \"sleep 1; exec waybar -c x\"",
        "autostart \"/h/.config/waybar/start.sh\"",
    ] {
        fake.put(own, &format!("version 1\n{starts}\n"));
        fake.says_nothing_of(says);
    }
    fake.put(own, "version 1\n");
    fake.process(709, &["waybar"], "/usr/bin/waybar");
    fake.says_nothing_of(says);

    let fake = Fake::healthy();
    fake.put(bar, "");
    fake.says_nothing_of(says);
    fake.put(own, "version 1\n");
    fake.put(
        "/h/.config/bach/config.kdl",
        "version 1\nwindow-manager \"river\"\n",
    );
    fake.says_nothing_of(says);
}

#[test]
fn the_portal_is_asked_whether_apps_can_share_now() {
    let mut fake = Fake::healthy();
    let sharing = "Screen sharing";
    let anew = "systemctl --user stop '*xdg-desktop-portal*.service'";
    let asked = "case \"$*\" in *'org.freedesktop.portal.ScreenCast AvailableSourceTypes')";
    fake.finds(sharing, Verdict::Fine, "screens and windows to share", "");
    for (does, verdict, says, fix) in [
        (
            "echo u 7",
            Verdict::Fine,
            "screens and windows to share",
            "",
        ),
        ("echo u 1", Verdict::Warning, "no single windows", anew),
        (
            "echo u 0",
            Verdict::Problem,
            "cannot share a screen now",
            anew,
        ),
        (
            "exit 1",
            Verdict::Problem,
            "cannot share a screen now",
            anew,
        ),
        ("echo s x", Verdict::NotChecked, "cannot read what", ""),
        ("exec sleep 60", Verdict::NotChecked, "in time", ""),
        ("kill -9 $$", Verdict::NotChecked, "was ended", ""),
    ] {
        fake.tool("busctl", &format!("{asked} {does};; esac"));
        fake.finds(sharing, verdict, says, fix);
    }
    fake.tool("busctl", "echo \"$*\" >> \"${0%/*}/heard\"");
    let was_asked = |fake: &Fake| {
        fake.report();
        let heard = fs::read_to_string(fake.root.join("usr/bin/heard")).unwrap_or_default();
        heard.contains("AvailableSourceTypes")
    };
    fake.systemd("wayland-1", "active", "");
    fake.finds(
        sharing,
        Verdict::NotChecked,
        "does not serve this session",
        "",
    );
    assert!(!was_asked(&fake));
    fake.tool(
        "systemctl",
        "echo WAYLAND_DISPLAY=wayland-2; echo XDG_CURRENT_DESKTOP=KDE",
    );
    assert!(!was_asked(&fake));
    fake.systemd("wayland-2", "active", "");
    let wlr = "/usr/share/xdg-desktop-portal/portals/wlr.portal";
    fake.take(wlr);
    assert!(!was_asked(&fake));
    fake.put(wlr, "");
    let service = "/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.wlr.service";
    fake.take(service);
    assert!(!was_asked(&fake));
    fake.put(service, "Exec=/usr/lib/wlr\n");
    let runs = fake.status.take();
    assert!(!was_asked(&fake));
    fake.status = runs;
    assert!(was_asked(&fake));
}

#[test]
fn a_session_without_a_program_that_asks_for_passwords_is_a_warning() {
    let mut fake = Fake::healthy();
    let says = "bachctl sees no program that asks for your password";
    fake.finds(HELPERS, Verdict::Fine, "asks for your password", "");
    fake.take("/proc/704/cmdline");
    fake.finds(HELPERS, Verdict::Warning, says, "mate-polkit");
    fake.process(704, &["/usr/lib/lxqt-policykit-agent"], "/x");
    fake.says_nothing_of(says);
    fake.take("/proc/704/cmdline");
    fs::remove_dir_all(fake.root.join("usr/share/polkit-1")).unwrap();
    fake.says_nothing_of(says);
    fake.put("/usr/share/polkit-1/x", "");
    fake.status = None;
    fake.says_nothing_of(says);
    fake.finds(HELPERS, Verdict::NotChecked, "password prompts", "");
}

#[test]
fn sound_without_what_most_apps_play_it_through_is_a_warning() {
    let fake = Fake::healthy();
    fake.finds(HELPERS, Verdict::Fine, "sound", "");
    fake.take("/run/me/pulse/native");
    let install = "sudo pacman -S pipewire-pulse";
    fake.finds(HELPERS, Verdict::Warning, "may have no sound", install);
    fake.tool("pipewire-pulse", "");
    let start = "enable --now pipewire-pulse.socket";
    fake.finds(HELPERS, Verdict::Warning, "does not run", start);
    fake.process(705, &["/usr/bin/pipewire-pulse"], "/usr/bin/pipewire-pulse");
    fake.finds(HELPERS, Verdict::Fine, "sound", "");
}

#[test]
fn a_bach_theme_that_nobody_tells_the_apps_is_a_warning() {
    let mut fake = Fake::healthy();
    fake.says_nothing_of("bach-theme");
    fake.put("/h/.config/bach/theme.kdl", "version 1\n");
    let line = "autostart \"bach-theme\"";
    let nobody = "nothing starts bach-theme";
    fake.finds("Theme", Verdict::Warning, nobody, line);
    fake.tool("bach-theme", "");
    let own = "/h/.config/bach/wm.kdl";
    fake.put(own, "version 1\nautostart \"bach-theme\" \"wallpaper\"\n");
    fake.process(711, &["bach-theme", "wallpaper"], "/usr/bin/bach-theme");
    fake.finds("Theme", Verdict::Warning, nobody, line);
    fake.put(own, "version 1\nautostart \"bach-theme\"\n");
    let run = "bach-wm msg run bach-theme";
    fake.finds("Theme", Verdict::Warning, "does not run now", run);
    let runs = fake.status.take();
    fake.says_nothing_of("does not run now");
    fake.status = runs;
    fake.process(712, &["bach-theme"], "/usr/bin/bach-theme");
    fake.finds("Theme", Verdict::Fine, "tells apps your Bach theme", "");
}

#[test]
fn apps_that_something_else_took_from_the_bach_theme_are_told() {
    let fake = Fake::healthy();
    let theme = "/h/.config/bach/theme.kdl";
    let differs = "something else changed";
    fake.put(theme, "version 1\nmode light\n");
    fake.says_nothing_of(differs);
    fake.process(712, &["bach-theme"], "/usr/bin/bach-theme");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "wants `prefer-light`",
        "color-scheme prefer-light",
    );
    let missing = "the GTK theme `adw-gtk3` is not installed";
    fake.finds("Theme", Verdict::Warning, missing, "adw-gtk-theme");
    fake.put("/usr/share/themes/adw-gtk3/gtk-3.0/gtk.css", "");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "wants `adw-gtk3`",
        "gtk-theme adw-gtk3",
    );
    fake.put("/run/me/bach-theme-mode", "dark");
    fake.says_nothing_of(differs);
    fake.take("/run/me/bach-theme-mode");
    fake.put(theme, "version 1\nmode light\nalways-dark \"apps\"\n");
    fake.says_nothing_of(differs);
    fake.take(theme);
    fake.says_nothing_of(differs);
    fake.put("/h/.config/bach/themes/own.kdl", "nonsense");
    fake.put(theme, "version 1\nmode light\ntheme \"own\"\n");
    fake.says_nothing_of(differs);
    fake.put(theme, "nonsense");
    fake.themes("prefer-light", "adw-gtk3");
    fake.says_nothing_of(differs);
    fake.put(theme, "version 1\n");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "wants `prefer-dark`",
        "color-scheme prefer-dark",
    );
}

#[test]
fn what_keeps_gtk_or_qt_apps_from_the_theme_is_told() {
    let mut fake = Fake::healthy();
    let plugins = "/usr/lib/qt6/plugins";
    let helper = format!("{plugins}/platformthemes/libqgtk3.so");
    fake.finds("Theme", Verdict::Fine, "Qt apps follow `gtk3`", "");
    fake.put(&helper, "");
    fake.finds("Theme", Verdict::Fine, "Qt apps follow `gtk3`", "");
    fake.take(&helper);
    let missing = "libqgtk3.so";
    fake.finds(
        "Theme",
        Verdict::Warning,
        missing,
        "sudo pacman -S qt6-base",
    );
    fake.put("/usr/lib64/qt6/plugins/platformthemes/libqgtk3.so", "");
    fake.says_nothing_of(missing);
    fake.take("/usr/lib64/qt6/plugins/platformthemes/libqgtk3.so");
    fake.bach_knows("QT_QPA_PLATFORMTHEME", "qt6ct");
    fake.says_nothing_of(missing);
    fake.bach_knows("GTK_THEME", "Arc:dark");
    fake.finds(
        "Theme",
        Verdict::Warning,
        "GTK_THEME is `Arc:dark`",
        "take it out",
    );
    fake.tool("gsettings", "exit 1");
    fake.finds("Theme", Verdict::Warning, "GTK_THEME is `Arc:dark`", "");
    fake.finds("Theme", Verdict::NotChecked, "the rest of the theme", "");
}
