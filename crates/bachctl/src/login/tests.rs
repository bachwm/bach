use super::*;
use std::os::unix::fs::symlink;

const UNIT: &str = "[Service]\nExecStart=/usr/bin/x\n[Install]\nAlias=display-manager.service\n";
const UNITS: &str = "etc/systemd/system";

struct Made(Computer);

impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0.root);
    }
}

impl Made {
    fn new(name: &str) -> Made {
        let root =
            std::env::temp_dir().join(format!("bachctl-login-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let about = fs::metadata(&root).unwrap();
        let (user, group) = (about.uid(), about.gid());
        let made = Made(Computer {
            owner: user,
            person: None,
            folder: root.join("usr/bin"),
            root,
        });
        for name in [SCRIPT, GUARD, "bach", "bach-login"] {
            made.has(&format!("usr/bin/{name}"), "");
        }
        made.has("etc/pam.d/bach-login", "");
        made.has(
            "etc/passwd",
            &format!("root:x:0:0::/:/bin/sh\ngreeter:x:{user}:{group}::/:/bin/sh\n"),
        );
        made.has("etc/greetd/config.toml", "old = 1\n");
        made.has("usr/lib/systemd/system/greetd.service", UNIT);
        made.has("usr/lib/systemd/system/graphical.target", "[Unit]\n");
        made.has("usr/lib/systemd/system/multi-user.target", "[Unit]\n");
        made.has(&format!("{UNITS}/.keep"), "");
        made.starts_into(GRAPHICAL);
        made
    }

    fn has(&self, path: &str, text: &str) {
        let path = self.0.at(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let folders = path.ancestors().skip(1);
        for folder in folders.take_while(|folder| folder.starts_with(&self.0.root)) {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn allows(&self, path: &str, rights: u32) {
        fs::set_permissions(self.0.at(path), fs::Permissions::from_mode(rights)).unwrap();
    }

    fn starts_into(&self, target: &str) {
        self.0.systemctl(&["set-default", target]).unwrap();
    }

    fn has_the_login(&self, name: &str, unit: &str) {
        self.has(&format!("usr/lib/systemd/system/{name}"), unit);
        self.0.systemctl(&["enable", name]).unwrap();
    }

    fn reads(&self, path: &str) -> String {
        fs::read_to_string(self.0.at(path)).unwrap()
    }

    fn login(&self) -> String {
        let to = fs::read_link(self.0.at(MANAGER)).unwrap();
        to.file_name().unwrap().to_str().unwrap().to_string()
    }

    fn sets_up(&self, kind: Kind) -> Plan {
        let plan = self.0.scan(kind).unwrap();
        self.0.makes_ready(&plan).unwrap();
        self.0.installs(&plan).unwrap();
        self.0.switches(&plan).unwrap();
        plan
    }
}

#[test]
fn our_login_takes_the_place_of_the_old_one() {
    let made = Made::new("place");
    made.has_the_login("sddm.service", UNIT);
    let plan = made.sets_up(Kind::Gui);
    assert_eq!(plan.old.as_deref(), Some("sddm.service"));
    assert_eq!(made.login(), GREETD);
    assert_eq!(
        made.reads("etc/greetd/config.toml.before-bach"),
        "old = 1\n"
    );
    let script = made.0.folder.join(SCRIPT);
    let settings = made.reads("etc/greetd/config.toml");
    assert!(asks_for_a_password(&settings));
    assert!(settings.contains(&format!("command = \"{}\"\n", script.display())));
    assert!(settings.contains("user = \"greeter\"\n"));
}

#[test]
fn an_old_login_that_another_target_starts_too_is_turned_off_there() {
    let made = Made::new("other-target");
    made.has_the_login("ly.service", &format!("{UNIT}WantedBy=multi-user.target\n"));
    let wanted = made
        .0
        .at(&format!("{UNITS}/multi-user.target.wants/ly.service"));
    assert!(wanted.is_symlink());
    made.sets_up(Kind::Gui);
    assert!(!wanted.is_symlink());
    assert_eq!(made.login(), GREETD);
}

#[test]
fn a_change_between_our_two_logins_keeps_the_first_copy() {
    let made = Made::new("two");
    made.sets_up(Kind::Gui);
    let plan = made.sets_up(Kind::Tui);
    assert_eq!((plan.kept, plan.old), (None, None));
    assert!(
        made.reads("etc/greetd/config.toml")
            .contains("bach-login-start --text\"\n")
    );
    assert_eq!(
        made.reads("etc/greetd/config.toml.before-bach"),
        "old = 1\n"
    );
}

#[test]
fn a_computer_that_stops_at_text_starts_into_the_login_then() {
    let made = Made::new("text");
    made.starts_into("multi-user.target");
    let plan = made.sets_up(Kind::Tui);
    assert!(plan.stops_at_text);
    assert!(
        made.0
            .explains(&plan, true)
            .contains("and not into a text console")
    );
    assert!(!made.0.scan(Kind::Tui).unwrap().stops_at_text);
}

#[test]
fn the_file_that_greetd_reads_first_is_the_one_that_is_written() {
    let made = Made::new("first");
    made.has("etc/greetd/greetd.conf", "older = 1\n");
    made.sets_up(Kind::Gui);
    assert!(made.reads("etc/greetd/greetd.conf").contains(SCRIPT));
    assert_eq!(made.reads("etc/greetd/config.toml"), "old = 1\n");
}

#[test]
fn what_somebody_else_could_change_is_refused() {
    for path in [
        "usr/bin/bach-guard",
        "usr/bin",
        "etc/pam.d/bach-login",
        "etc/greetd",
        "etc/greetd/config.toml",
    ] {
        let made = Made::new("others");
        let at = made.0.at(path);
        fs::set_permissions(&at, fs::Permissions::from_mode(0o775)).unwrap();
        let why = made.0.scan(Kind::Tui).unwrap_err();
        assert!(why.contains("somebody other than root"), "{path}: {why}");
        assert!(why.contains(&at.display().to_string()), "{path}: {why}");
    }
}

#[test]
fn a_link_into_a_folder_that_others_can_change_is_refused() {
    let made = Made::new("link");
    made.has("home/anna/guard", "");
    let home = made.0.at("home/anna");
    fs::set_permissions(&home, fs::Permissions::from_mode(0o777)).unwrap();
    let guard = made.0.folder.join(GUARD);
    fs::remove_file(&guard).unwrap();
    symlink(home.join("guard"), &guard).unwrap();
    assert!(
        made.0
            .scan(Kind::Tui)
            .unwrap_err()
            .contains("home/anna can be")
    );
}

#[test]
fn what_is_missing_is_named() {
    let made = Made::new("missing");
    fs::remove_file(made.0.folder.join("bach-login")).unwrap();
    assert!(
        made.0
            .scan(Kind::Gui)
            .unwrap_err()
            .ends_with("usr/bin/bach-login is missing")
    );
    assert!(made.0.scan(Kind::Tui).is_ok());
    fs::remove_file(made.0.at("usr/lib/systemd/system/greetd.service")).unwrap();
    assert!(
        made.0
            .scan(Kind::Tui)
            .unwrap_err()
            .contains("not installed")
    );
}

#[test]
fn enter_and_yes_mean_yes_and_everything_else_means_no() {
    let says = |text: &str| is_a_yes(&mut text.as_bytes());
    assert!(["\n", "y\n", "Yes\n"].into_iter().all(says));
    assert!(!["", "n\n", "no\n", "what\n"].into_iter().any(says));
}

#[test]
fn what_will_happen_is_said_step_by_step() {
    let made = Made::new("says");
    made.has_the_login("sddm.service", UNIT);
    let plan = made.0.scan(Kind::Gui).unwrap();
    let text = made
        .0
        .explains(&plan, true)
        .replace(&format!("{}/", made.0.root.display()), "/");
    assert_eq!(
        text,
        format!(
            "\nThis makes Bach's login screen the login of this computer.\n\n\
             Here is what it will do:\n  \
             1. ask for your password and try it with Bach's login;\n     \
             if that fails, nothing is changed\n  \
             2. make /var/lib/bach-login, where it keeps who logged in last\n  \
             3. make /var/lib/bach-looks if it is missing,\n     \
             and let every account leave its look for the login screen there\n  \
             4. keep a copy of greetd's settings as\n     \
             /etc/greetd/config.toml.before-bach\n  \
             5. write new settings, so that greetd starts Bach's login screen\n  \
             6. turn on greetd.service\n  \
             7. turn off sddm.service\n\n{WARNING}\nProceed? [Y/n] "
        )
    );
    let as_root = made.0.explains(&plan, false);
    assert!(!as_root.contains("ask for your password"));
}

fn built(name: &str) -> Made {
    let mut made = Made::new(name);
    for name in [GUARD, "bach", "bach-login"] {
        made.has(&format!("home/anna/release/{name}"), name);
    }
    made.0.folder = made.0.at("home/anna/release");
    made.has("etc/pam.d/system-local-login", "");
    made
}

#[test]
fn a_build_is_copied_to_where_only_root_can_change_it() {
    let made = built("build");
    let plan = made.sets_up(Kind::Gui);
    let text = made.0.explains(&plan, true);
    assert!(text.contains("  1. copy the login's programs to "));
    for name in [GUARD, "bach", "bach-login"] {
        assert_eq!(made.reads(&format!("{INSTALLED}/{name}")), name);
    }
    assert_eq!(made.reads(&format!("{INSTALLED}/{SCRIPT}")), THE_SCRIPT);
    assert_eq!(made.reads(PAM_FILE), ARCH.pam);
    let script = made.0.at(INSTALLED).join(SCRIPT);
    assert_eq!(fs::metadata(&script).unwrap().mode() & 0o777, 0o755);
    let command = format!("command = \"{}\"\n", script.display());
    assert!(made.reads("etc/greetd/config.toml").contains(&command));
    let state = fs::metadata(made.0.at(STATE)).unwrap();
    assert_eq!(state.mode() & 0o777, 0o700);
    let rights = || fs::metadata(made.0.at(LOOKS)).unwrap().mode() & 0o7777;
    assert_eq!(rights(), 0o1733);

    made.allows(LOOKS, 0o755);
    assert!(made.sets_up(Kind::Gui).looks);
    assert_eq!(rights(), 0o1733);

    made.has("home/anna/release/bach", "newer");
    let again = made.sets_up(Kind::Gui);
    assert_eq!((again.state, again.looks, again.kept), (None, false, None));
    assert_eq!(made.reads(&format!("{INSTALLED}/bach")), "newer");
}

#[test]
fn a_folder_for_pictures_that_is_not_a_folder_of_root_stops_the_setup() {
    let made = built("looks");
    let looks = made.0.at(LOOKS);
    let refuses = || match made.0.scan(Kind::Gui) {
        Err(why) => assert!(why.contains("not a folder that belongs to root"), "{why}"),
        Ok(_) => panic!("it was taken"),
    };
    made.has(LOOKS, "a file");
    refuses();
    fs::remove_file(&looks).unwrap();
    symlink(made.0.at("etc"), &looks).unwrap();
    refuses();
    assert!(!made.0.scan(Kind::Tui).unwrap().looks);
    fs::remove_file(&looks).unwrap();
    assert!(made.0.scan(Kind::Gui).unwrap().looks);
}

#[test]
fn a_build_that_is_refused_leaves_the_one_before_as_it_was() {
    let made = built("refused");
    made.sets_up(Kind::Gui);
    made.has("home/anna/release/bach-guard", "newer");
    made.has(PAM_FILE, "older");
    made.has(&format!("{INSTALLED}/bach-guard.new"), "left behind");
    made.allows(INSTALLED, 0o750);
    let plan = made.0.scan(Kind::Gui).unwrap();
    made.0.makes_ready(&plan).unwrap();
    let rights = fs::metadata(made.0.at(INSTALLED)).unwrap().mode();
    assert_eq!(rights & 0o777, 0o750);
    let guard = format!("{INSTALLED}/{GUARD}");
    assert_eq!(made.reads(&format!("{guard}.new")), "newer");
    assert_eq!(made.reads(&format!("{PAM_FILE}.new")), ARCH.pam);
    made.0.forgets(&plan);
    assert_eq!(
        (made.reads(&guard), made.reads(PAM_FILE)),
        (GUARD.into(), "older".into())
    );
    for folder in [INSTALLED, "etc/pam.d"] {
        let mut names = fs::read_dir(made.0.at(folder)).unwrap();
        assert!(names.all(|name| name.unwrap().path().extension().is_none()));
    }
}

#[test]
fn a_build_that_others_can_change_is_not_copied() {
    let made = built("open-build");
    made.allows("home/anna/release/bach", 0o775);
    let why = made.0.scan(Kind::Gui).unwrap_err();
    assert!(why.contains("other than you"), "{why}");
    made.allows("home/anna/release/bach", 0o755);
    made.has("usr/local/lib/x", "");
    made.allows("usr/local/lib", 0o775);
    let why = made.0.scan(Kind::Gui).unwrap_err();
    assert!(why.contains("other than root"), "{why}");
}

#[test]
fn a_program_that_greetds_account_cannot_run_is_refused() {
    let made = Made::new("rights");
    for (path, rights) in [("usr/bin/bach-login-start", 0o644), ("usr/bin", 0o700)] {
        made.allows(path, rights);
        let why = made.0.scan(Kind::Gui).unwrap_err();
        assert!(why.contains("cannot run"), "{why}");
        made.allows(path, 0o755);
    }
    assert!(made.0.scan(Kind::Gui).is_ok());
}

#[test]
fn settings_that_only_speak_of_our_login_are_kept_and_debian_has_its_own_console() {
    let made = Made::new("speaks");
    made.has("etc/greetd/config.toml", "# or bach-login-start\nold = 1\n");
    made.has(DEBIAN.sign, "");
    assert!(made.sets_up(Kind::Gui).kept.is_some());
    assert!(made.reads("etc/greetd/config.toml").contains("vt = 7\n"));
}

#[test]
fn a_build_needs_a_system_whose_way_to_check_passwords_is_known() {
    let made = built("unknown");
    fs::remove_file(made.0.at("etc/pam.d/system-local-login")).unwrap();
    let why = made.0.scan(Kind::Gui).unwrap_err();
    assert!(why.contains("not known"), "{why}");
    for system in [DEBIAN, FEDORA] {
        made.has(system.sign, "");
        let plan = made.0.scan(Kind::Tui).unwrap();
        assert_eq!(plan.copies.unwrap().pam, system.pam);
        fs::remove_file(made.0.at(system.sign)).unwrap();
    }
}

#[test]
fn greetd_runs_under_the_account_that_each_distribution_gives_it() {
    let made = Made::new("account");
    for name in USERS {
        made.has(
            "etc/passwd",
            &format!("root:x:0:0::/:/bin/sh\n{name}:x:990:991::/:/bin/sh\n"),
        );
        assert_eq!(made.0.account().unwrap(), (name.to_string(), 990, 991));
    }
}
