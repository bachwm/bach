use std::os::unix::fs::symlink;

use super::*;

const LETTERS: &str = "402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe\n";
const OFF: [&str; 2] = ["inactive", "disabled"];
const SYSRQ: &str = "/proc/sys/kernel/sysrq";
const PAST: &str = "somebody in without a password, so whoever presses Ctrl+Alt+F";
const NO_KEYS: &str = "lock { console-keys no }";
const ONLY_THE_NETWORK: &str =
    "no key leads from the locked screen to a text console, so only a login over the network";
const PERHAPS_ONLY_THE_NETWORK: &str = "a login over the network, for example with `ssh`, may be the only way to rescue a lock that does not work, so have one ready";
const NOT_COUNTED: &str = "auth required pam_unix.so\n";
const SET_UP_FAILLOCK: &str = "set up `pam_faillock` for `login`";

impl Fake {
    fn sees_no_way_past(&self) {
        self.finds(LOCK, Verdict::Fine, NO_WAY_PAST, "");
    }

    fn could_not_see(&self, what: &str) {
        self.finds(LOCK, Verdict::NotChecked, what, "");
        self.says_nothing_of(NO_WAY_PAST);
    }

    fn keyboard(&self, file: &str, device: &str, name: &str, keys: &str) {
        self.put(file, "");
        self.put(&format!("{device}/name"), &format!("{name}\n"));
        self.put(&format!("{device}/capabilities/key"), keys);
    }

    fn event(&self, number: u32, name: &str, keys: &str) {
        let device = format!("/sys/class/input/event{number}/device");
        self.keyboard(&format!("/dev/input/event{number}"), &device, name, keys);
    }

    fn raw(&self, number: u32, name: &str, keys: &str) {
        let device = format!("/sys/class/hidraw/hidraw{number}/device/input/input{number}");
        self.keyboard(&format!("/dev/hidraw{number}"), &device, name, keys);
    }

    fn starts_there(&self, number: u32, id: &str, command: &str) {
        self.unit(id, ["inactive", "disabled"], command);
        self.unit_is_also(id, &format!("autovt@tty{number}.service"));
    }

    fn becomes_a_file(&self, folder: &str) {
        let path = self.root.join(folder.trim_start_matches('/'));
        let _ = fs::remove_dir_all(&path);
        self.put(folder, "");
    }
}

#[test]
fn a_keyboard_that_every_program_may_read_is_named() {
    let fake = Fake::locks_with_ours();
    let read = "every program you run can read what is typed on ";
    fake.event(4, "A mouse", "1f0000 0 0 0 0\n");
    fake.event(5, "A gamepad", "7cdb000000000000 0 0 0 0\n");
    fake.event(7, "A headset", "10000000\n");
    fake.event(6, "Kept to itself", LETTERS);
    fake.take("/dev/input/event6");
    symlink("/kept/from/you", fake.root.join("dev/input/event6")).unwrap();
    fake.put("/dev/hidraw0", "");
    fake.sees_no_way_past();
    fake.raw(2, "Split keyboard", LETTERS);
    let split = format!(
        "{read}Split keyboard, also your password at the lock, because your account may read /dev/hidraw2"
    );
    fake.finds(LOCK, Verdict::Warning, &split, "udev rule");
    fake.says_nothing_of(NO_WAY_PAST);
    for (number, name) in [
        (12, "Keys B"),
        (3, "Keys A"),
        (13, "Keys C"),
        (14, "Keys A"),
    ] {
        fake.event(number, name, LETTERS);
    }
    let others = format!(
        "{read}Keys A, Keys B, Keys C, also your password at the lock, because your account may read /dev/input/event12"
    );
    let group = "sudo gpasswd -d $USER input";
    fake.finds(LOCK, Verdict::Warning, &others, group);
    fake.finds(LOCK, Verdict::Warning, &split, "udev rule");
    fake.event(15, "Keys D", LETTERS);
    let more = format!("{read}Keys A, Keys B, Keys C and 1 more, also");
    fake.finds(LOCK, Verdict::Warning, &more, group);
    for other in ["A mouse", "A gamepad", "A headset", "Kept to itself"] {
        fake.says_nothing_of(other);
    }
    let without = Fake::that_locks_nothing();
    without.event(3, "Keys A", LETTERS);
    without.says_nothing_of("can read what is typed");
}

#[test]
fn a_keyboard_whose_keys_cannot_be_seen_is_not_taken_for_a_mouse() {
    let unknown = "whether programs of yours may read the keyboards: ";
    let fake = Fake::locks_with_ours();
    fake.event(3, "Keys A", LETTERS);
    for keys in ["", "\n", "no keys\n"] {
        fake.event(4, "Unclear", keys);
        fake.could_not_see(&format!(
            "{unknown}/sys/class/input/event4/device/capabilities/key does not say its keys"
        ));
        fake.finds(LOCK, Verdict::Warning, "typed on Keys A, also", "input");
    }
    fake.take("/dev/input/event3");
    fake.take("/sys/class/input/event4/device/capabilities/key");
    fake.could_not_see(unknown);
    fake.take("/dev/input/event4");
    fake.sees_no_way_past();
    fake.raw(1, "Keys B", LETTERS);
    let siblings = "/sys/class/hidraw/hidraw1/device/input";
    for other in ["input0", "input9"] {
        fake.put(&format!("{siblings}/{other}/capabilities/key"), "\n");
    }
    fake.finds(LOCK, Verdict::Warning, "typed on Keys B, also", "udev rule");
    fake.says_nothing_of(unknown);
    fake.put(&format!("{siblings}/input1/capabilities/key"), "0\n");
    fake.could_not_see(&format!(
        "{unknown}{siblings}/input9/capabilities/key does not say its keys"
    ));
    fake.becomes_a_file("/sys/class/hidraw/hidraw1/device/input");
    fake.could_not_see(&format!("{unknown}/sys/class/hidraw/hidraw1/device/input"));
    fake.take("/dev/hidraw1");
    fake.becomes_a_file("/dev/input");
    fake.could_not_see(&format!("{unknown}/dev/input cannot be read"));
}

#[test]
fn a_shell_beneath_bach_is_a_way_past_the_lock() {
    let mut fake = Fake::locks_with_ours();
    let open = "a shell that is still open beneath it (`zsh`, process 650)";
    fake.below(PID, 690);
    fake.process(690, &["/bin/sh", "/usr/bin/my-session"], "/bin/dash");
    fake.below(690, 650);
    fake.process(650, &["-zsh"], "/usr/bin/zsh");
    fake.below(650, 1);
    let instead = "with `exec` before it";
    fake.finds(LOCK, Verdict::Warning, open, instead);
    fake.says_nothing_of("kernel.sysrq");
    for allowed in ["0", "4", "16", "176", "438"] {
        fake.put(SYSRQ, &format!("{allowed}\n"));
        fake.finds(LOCK, Verdict::Warning, open, instead);
        fake.says_nothing_of("kernel.sysrq");
    }
    fake.put(SYSRQ, "\n");
    let unknown = "has that shell once Bach ends; whether keys end it on this computer is not known: /proc/sys/kernel/sysrq does not say it";
    fake.finds(LOCK, Verdict::Warning, unknown, instead);
    for allowed in ["1", "64", "502"] {
        fake.put(SYSRQ, &format!("{allowed}\n"));
        fake.finds(LOCK, Verdict::Problem, open, instead);
        let told = "has that shell once Bach ends, and the keys Alt+SysRq+E end it on this computer (kernel.sysrq)";
        fake.finds(LOCK, Verdict::Problem, told, "");
    }
    let (is_well, text) = fake.checked();
    assert!(!is_well, "{text}");
    let not = "Do not rely on the lock before the problem above is repaired.\n";
    assert!(text.ends_with(not), "{text}");
    for words in [
        &["zsh", "-lc", "my-session"][..],
        &["fish", "--command=my-session"],
        &["bash", "/usr/bin/my-session"],
        &["greetd", "--session-worker", "11"],
    ] {
        fake.process(650, words, "/usr/bin/x");
        fake.sees_no_way_past();
    }
    fake.process(650, &["/usr/bin/fish", "-l"], "/usr/bin/fish");
    fake.finds(LOCK, Verdict::Problem, "(`fish`, process 650)", "");
    fake.process(PID, &["bach"], "/usr/bin/bach");
    fake.sees_no_way_past();
    fake.process(PID, &["bach", "--tty"], "/usr/bin/bach");
    fake.status = None;
    fake.sees_no_way_past();
}

#[test]
fn what_started_bach_and_cannot_be_seen_is_not_checked() {
    let fake = Fake::locks_with_ours();
    let unknown = "whether a shell is still open beneath Bach: ";
    fake.below(PID, 690);
    fake.could_not_see(&format!("{unknown}process 690 cannot be seen"));
    fake.process(690, &["/bin/sh", "/usr/bin/my-session"], "/bin/dash");
    fake.could_not_see(&format!(
        "{unknown}/proc/690/status does not say what started it"
    ));
    fake.below(690, 689);
    fake.process(689, &["/bin/sh", "/usr/bin/around"], "/bin/dash");
    fake.below(689, 690);
    fake.could_not_see(&format!("{unknown}more than 32 programs"));
    fake.below(689, 0);
    fake.sees_no_way_past();
}

#[test]
fn a_console_that_asks_for_no_password_is_a_way_past_the_lock() {
    let mut fake = Fake::locks_with_ours();
    fake.units(OFF, "", &[1]);
    let first = "getty@tty1.service";
    let fix = "`systemctl cat getty@tty1.service` shows what starts there";
    let again = "text console 1, from which Bach starts, logs somebody in without a password, so whoever switches the computer off and on is past the lock, and whoever sits at the locked screen once Bach ends";
    for (allowed, keys) in [("64", "Alt+SysRq+E"), ("438", "Alt+SysRq+K")] {
        fake.put(SYSRQ, &format!("{allowed}\n"));
        let keys = format!("{again}, and the keys {keys} end it");
        fake.finds(LOCK, Verdict::Problem, &keys, fix);
    }
    fake.put(SYSRQ, "16\n");
    fake.finds(LOCK, Verdict::Warning, again, fix);
    let (is_well, text) = fake.checked();
    assert!(is_well, "{text}");
    let but = "lock, but mind the warning above.\n";
    assert!(text.ends_with(but), "{text}");
    for state in OFF.iter().take(1).chain(&["failed"]) {
        fake.unit_says(first, "ActiveState", state);
        fake.sees_no_way_past();
    }
    let unknown = format!(
        "text console 1 logs {PAST}1 at the locked screen is past the lock, unless that is the console of Bach itself, which is not known"
    );
    let bach = fake.status.take();
    fake.finds(LOCK, Verdict::Problem, &unknown, fix);
    fake.status = bach;
    fake.bach_knows_not("XDG_VTNR");
    fake.finds(LOCK, Verdict::Problem, &unknown, fix);
    fake.bach_knows("XDG_VTNR", "tty1");
    fake.finds(LOCK, Verdict::Problem, &unknown, fix);
    fake.bach_knows("XDG_VTNR", "1");
    fake.sees_no_way_past();
    fake.unit_says(first, "ActiveState", "activating");
    fake.finds(LOCK, Verdict::Warning, again, fix);
    fake.bach_knows("XDG_VTNR", "3");
    fake.says_nothing_of("which is not known");
    let one = format!("text console 1 logs {PAST}1 ");
    fake.finds(LOCK, Verdict::Problem, &one, first);
    fake.units(OFF, "", &[2, 3, 6]);
    let several = format!("the text consoles 2, 6 log {PAST}2 at the locked screen is past");
    fake.finds(LOCK, Verdict::Problem, &several, "getty@tty2.service");
    fake.says_nothing_of("text console 3");
    fake.unit_says("getty@tty3.service", "ActiveState", "active");
    let third = "text console 3, from which Bach starts, logs somebody in";
    fake.finds(LOCK, Verdict::Warning, third, "getty@tty3.service");
    fake.finds(LOCK, Verdict::Problem, &several, "getty@tty2.service");
    fake.units(OFF, "", &[]);
    fake.sees_no_way_past();
}

#[test]
fn a_console_counts_when_something_runs_there_or_systemd_starts_it() {
    let fake = Fake::locks_with_ours();
    fake.starts_consoles_up_to(2);
    fake.units(OFF, "", &[2]);
    let second = format!("text console 2 logs {PAST}2 ");
    fake.finds(LOCK, Verdict::Problem, &second, "getty@tty2.service");
    fake.units(OFF, "", &[2, 4, 5, 9]);
    fake.finds(LOCK, Verdict::Problem, &second, "getty@tty2.service");
    let ready = |consoles: &str| {
        format!(
            "what systemd keeps ready for {consoles} would log somebody in without a password; nothing runs there now, and whether systemd starts it when somebody goes there is not known: "
        )
    };
    let unsaid = "NAutoVTs is 2, and systemd does not tell ReserveVT";
    let several = ready("the text consoles 4, 5, 9") + unsaid;
    fake.finds(LOCK, Verdict::Warning, &several, "getty@tty4.service");
    fake.unit_says("getty@tty9.service", "ActiveState", "active");
    fake.unit_says("getty@tty4.service", "ActiveState", "active");
    let running = format!("the text consoles 2, 4, 9 log {PAST}2 ");
    fake.finds(LOCK, Verdict::Problem, &running, "getty@tty2.service");
    let fifth = ready("text console 5") + unsaid;
    fake.finds(LOCK, Verdict::Warning, &fifth, "getty@tty5.service");
    fake.units(OFF, "", &[9]);
    let perhaps = ready("text console 9");
    let last = format!("{perhaps}{unsaid}");
    fake.finds(LOCK, Verdict::Warning, &last, "getty@tty9.service");
    fake.starts_consoles_up_to(12);
    let ninth = format!("text console 9 logs {PAST}9 ");
    fake.finds(LOCK, Verdict::Problem, &ninth, "getty@tty9.service");
    for does in ["exit 1", "echo ReserveVT=6"] {
        fake.tool("loginctl", does);
        let nobody_says = format!("{perhaps}`loginctl");
        fake.finds(LOCK, Verdict::Warning, &nobody_says, "getty@tty9.service");
    }
}

#[test]
fn what_systemd_starts_in_place_of_the_usual_getty_is_looked_at_too() {
    let fake = Fake::locks_with_ours();
    let asks = "kmscon --vt=tty4 --login -- /sbin/agetty -o '-p -- \\u' --noclear -- -";
    let lets_in = "kmscon --vt=tty4 --login -- /sbin/agetty -a me -";
    fake.units(OFF, "", &[2, 5]);
    for number in 1..=12 {
        fake.starts_there(number, &format!("kmsconvt@tty{number}.service"), asks);
    }
    fake.sees_no_way_past();
    fake.unit_says("getty@tty2.service", "ActiveState", "active");
    let second = format!("text console 2 logs {PAST}2 ");
    fake.finds(LOCK, Verdict::Problem, &second, "cat getty@tty2.service`");
    fake.starts_there(2, "kmsconvt@tty2.service", lets_in);
    fake.starts_there(4, "kmsconvt@tty4.service", lets_in);
    let both = format!("the text consoles 2, 4 log {PAST}2 ");
    fake.finds(LOCK, Verdict::Problem, &both, "cat getty@tty2.service`");
    let beside = "what systemd keeps ready for text console 2 would log somebody in";
    fake.finds(LOCK, Verdict::Warning, beside, "cat kmsconvt@tty2.service`");
    fake.units(OFF, "", &[]);
    fake.starts_there(4, "kmsconvt@tty4.service", lets_in);
    let fourth = format!("text console 4 logs {PAST}4 ");
    fake.finds(
        LOCK,
        Verdict::Problem,
        &fourth,
        "cat kmsconvt@tty4.service`",
    );
    fake.starts_there(4, "kmsconvt@tty4.service", "kmscon");
    let unknown = "whether text console 4 lets somebody in without a password: ";
    let not_known = format!("{unknown}bachctl does not know `kmscon`");
    fake.could_not_see(&not_known);
    fake.unit_starts("getty@tty4.service", "");
    fake.says_nothing_of("`busctl` did not");
    fake.unit_says("getty@tty4.service", "ActiveState", "active");
    fake.could_not_see(&format!("{unknown}`busctl` did not"));
    fake.could_not_see(&not_known);
    fake.starts_there(4, "kmsconvt@tty4.service", lets_in);
    let beside = "keeps ready for text console 4 would log somebody in without a password; another program runs there now";
    fake.finds(LOCK, Verdict::Warning, beside, "kmsconvt@tty4.service");
    fake.could_not_see(&format!("{unknown}`busctl` did not"));
}

#[test]
fn a_console_in_use_gets_another_program_only_where_logind_keeps_it_ready() {
    let mut fake = Fake::locks_with_ours();
    let unknown = "kmscon --login -- hello";
    let own = "kmscon --login -- /sbin/agetty -a me -";
    fake.units(OFF, "", &[]);
    for number in [1, 4, 8] {
        fake.starts_there(number, &format!("kmsconvt@tty{number}.service"), own);
    }
    for number in [4, 8] {
        let id = format!("getty@tty{number}.service");
        fake.unit_says(&id, "ActiveState", "active");
    }
    let beside = |consoles: &str| {
        format!(
            "what systemd keeps ready for {consoles} would log somebody in without a password; another program runs there now, and beside that one systemd starts it only on the console that ReserveVT names in logind.conf, which it does not tell"
        )
    };
    let id = "cat kmsconvt@tty4.service`";
    let both = beside("the text consoles 4, 8");
    fake.finds(LOCK, Verdict::Warning, &both, id);
    fake.says_nothing_of(PAST);
    fake.bach_knows("XDG_VTNR", "8");
    let first = beside("the text consoles 1, 4");
    fake.finds(LOCK, Verdict::Warning, &first, "cat kmsconvt@tty1.service`");
    fake.bach_knows("XDG_VTNR", "1");
    fake.unit_says("getty@tty4.service", "ActiveState", "inactive");
    let fourth = format!("text console 4 logs {PAST}4 ");
    fake.finds(LOCK, Verdict::Problem, &fourth, id);
    let eighth = beside("text console 8");
    fake.finds(LOCK, Verdict::Warning, &eighth, "kmsconvt@tty8.service");
    fake.unit_starts("kmsconvt@tty8.service", &started(unknown));
    fake.could_not_see(
        "whether text console 8 lets somebody in without a password: bachctl does not know `hello`",
    );
    fake.finds(LOCK, Verdict::Problem, &fourth, id);
}

#[test]
fn what_runs_counts_also_when_its_file_is_masked() {
    let fake = Fake::locks_with_ours();
    let masked = |id: &str, active: &str| {
        fake.unit_says(id, "LoadState", "masked");
        fake.unit_says(id, "ActiveState", active);
        fake.unit_starts(id, "a(sasbttttuii) 0");
    };
    let unsaid = "`busctl` did not name the one program it starts";
    for (id, what) in [
        ("getty@tty3.service", "text console 3"),
        ("its.service", "the login screen"),
    ] {
        fake.units(OFF, "greetd", &[3]);
        masked(id, "active");
        fake.could_not_see(&format!(
            "whether {what} lets somebody in without a password: {unsaid}"
        ));
        fake.units(OFF, "greetd", &[]);
        masked(id, "inactive");
        fake.sees_no_way_past();
    }
    masked("debug-shell.service", "active");
    let shell = "systemd's debug shell is switched on";
    fake.finds(LOCK, Verdict::Problem, shell, "sudo systemctl disable");
}

#[test]
fn what_a_console_starts_tells_whether_it_asks_for_a_password() {
    let fake = Fake::locks_with_ours();
    let starts = |command: &str| {
        fake.units(OFF, "", &[]);
        fake.console_starts(3, command);
    };
    for asks in [
        "agetty -o '-- \\u' --noreset --noclear - ${TERM}",
        "agetty -o '-p -- \\u' --noclear - $TERM",
        "agetty -o '-p -- \\u' --noclear --autologin me - ${TERM}",
        "agetty -o '' --autologin me tty3",
        "agetty -o '-p -- \\u -f' tty3",
        "agetty -o '-f me' -o '-p -- \\u' tty3",
        "agetty --login-options='-- me' --skip-login --noclear - ${TERM}",
        "agetty -8 -Hafter -t60 -L=always -f /etc/issue tty3",
        "agetty -o -p --noclear -f /etc/issue tty3",
        "agetty -o -p -f /etc/issue tty3",
        "agetty -f /etc/issue -o -p -8 tty3",
        "agetty -o -- -f /etc/issue tty3",
        "agetty --login-program /bin/login --login-pause tty3",
        "agetty -l /bin/bash -l /bin/login tty3",
        "agetty -- -a me",
        "agetty --local-line -a me '--login-options=-- me' tty3",
        "kmscon --vt=tty3 --login -- /sbin/agetty -o '-p -- \\u' --noclear -- -",
        "kmscon --vt tty3 -l -- /bin/login -p",
        "agetty -o '-p -s/usr/bin/fish -- \\u' --noclear - ${TERM}",
        "agetty -o '-ps/usr/bin/fish -- \\u' --noclear - ${TERM}",
        "agetty -o '-p -s -f -- \\u' --noclear - ${TERM}",
        "agetty --login-options=--shell=/usr/bin/fish --noclear - ${TERM}",
        "agetty -o '--shell /usr/bin/fish' --noclear -f /etc/issue tty3",
        "agetty -o '--shell=/usr/bin/fish -p -- -f' tty3",
        "login",
        "login -p -- flora",
        "login -p -- flora -f",
        "login -s/usr/bin/fish",
        "login -s /usr/bin/fish",
        "login --shell=/usr/bin/fish flora",
        "login --shell /usr/bin/fish flora",
        "login --shell -f",
        "login -phfar.away flora",
        "login -h -f flora",
        "login -rfar.away",
        "login -dforty flora",
    ] {
        starts(asks);
        fake.sees_no_way_past();
    }
    let third = format!("text console 3 logs {PAST}3 at the locked screen is past the lock");
    for lets_in in [
        "agetty --autologin=me --noclear - ${TERM}",
        "agetty --auto me --noclear - ${TERM}",
        "agetty -a me tty3",
        "agetty -ame tty3",
        "agetty -Ja me tty3",
        "agetty -L -a me tty3",
        "agetty --local-line -a me tty3",
        "agetty -o '-p -f -- \\u' --noclear - ${TERM}",
        "agetty -o'-pf -- \\u' --noclear - ${TERM}",
        "agetty --login-options='-f me' --skip-login tty3",
        "agetty -o '-p -f me' --skip-login tty3",
        "agetty -o '-p there -f -- me' --noclear tty3",
        "agetty -o '-p -- \\u' -o '-p -f me' tty3",
        "agetty tty3 -o '-p -f'",
        "agetty -n -l /bin/bash tty3",
        "agetty -n tty3 -l /bin/bash -o '-i -l'",
        "agetty --skip-login --login-program=/bin/sh tty3",
        "kmscon --vt=tty3 --login -- /sbin/agetty -a me -",
        "kmscon -l --vt tty3 -- /bin/login -f me",
        "kmscon --login -- /usr/bin/fish",
        "agetty -o '-h there -f -- me' --noclear tty3",
        "agetty -o '-pfs /usr/bin/fish -- \\u' --noclear - ${TERM}",
        "agetty -o '-s /usr/bin/fish -pf -- \\u' --noclear - ${TERM}",
        "agetty -o '--shell=/usr/bin/fish -pf -- \\u' --noclear - ${TERM}",
        "agetty -o '--shell /usr/bin/fish -pf -- \\u' --noclear - ${TERM}",
        "agetty -o '-p --sh=/usr/bin/fish -f -- \\u' --noclear - ${TERM}",
        "login -f me",
        "login -p me -f",
        "login -f me -p",
        "login -pfh far.away me",
        "login -s/usr/bin/fish -f me",
        "login -h far.away -s /usr/bin/fish -pf me",
        "login --shell=/usr/bin/fish -f me",
        "login --shell /usr/bin/fish -f me",
        "bash --login",
        "zsh",
    ] {
        starts(lets_in);
        fake.finds(LOCK, Verdict::Problem, &third, "getty@tty3.service");
    }
    let unknown = "whether text console 3 lets somebody in without a password: ";
    for (command, program) in [
        ("cage foot", "cage"),
        ("agetty -l /usr/local/bin/hello tty3", "hello"),
        ("agetty -a me -l /usr/local/bin/hello tty3", "hello"),
        ("agetty -n -l /bin/sh -o '-c hello' tty3", "sh"),
        ("agetty -n -l /usr/bin/fish -o -chello tty3", "fish"),
        ("agetty -n -l /usr/bin/fish -o -ichello tty3", "fish"),
        ("bash -c hello", "bash"),
        ("kmscon", "kmscon"),
        ("kmscon --vt=tty3 -- /sbin/agetty tty3", "kmscon"),
        (
            "kmscon --vt=tty3 -- /sbin/agetty -l /bin/bash tty3",
            "kmscon",
        ),
        ("kmscon --login /sbin/agetty tty3", "kmscon"),
        ("kmscon --login --", "kmscon"),
        ("kmscon --login -- hello /sbin/agetty", "hello"),
        ("hello --as agetty", "hello"),
    ] {
        starts(command);
        fake.could_not_see(&format!(
            "{unknown}bachctl does not know `{program}`, which starts there"
        ));
    }
    for (command, word) in [
        ("agetty $OPTIONS tty3", "$OPTIONS"),
        ("agetty --local-line -a me ${OPTIONS} tty3", "${OPTIONS}"),
        ("login -f ${WHO}", "${WHO}"),
        ("agetty -n -l /bin/bash $OPTIONS tty3", "$OPTIONS"),
        ("agetty --${HOW} me tty3", "--${HOW}"),
        ("agetty -o '-p ${MORE} -- \\u' - $TERM", "-p ${MORE} -- \\u"),
        ("login ${WHO}", "${WHO}"),
    ] {
        starts(command);
        fake.could_not_see(&format!(
            "{unknown}what `{word}` stands for there is not known"
        ));
    }
    for command in ["agetty --autologin me -", "bash"] {
        starts("agetty -");
        fake.sees_no_way_past();
        let mut words = words_of(command);
        let program = format!("/usr/bin/{}", words[0]);
        words[0] = "-".to_string();
        fake.unit_starts("getty@tty3.service", &started_as(&program, &words));
        fake.finds(LOCK, Verdict::Problem, &third, "");
    }
}

#[test]
fn a_tool_that_hangs_is_given_up_on_and_what_was_found_before_stays() {
    let fake = Fake::locks_with_ours();
    fake.units(OFF, "", &[2]);
    for number in 3..=12 {
        fake.unit_starts(&format!("getty@tty{number}.service"), HANGS);
    }
    let text = fake.report().text();
    for says in [
        format!("text console 2 logs {PAST}2 "),
        "whether the text consoles 3, 4, 5, 6, 7, 8, 9, 10, 11, 12 let somebody in without a password: `busctl` did not answer in time".to_string(),
        "programs that systemd starts open in Bach".to_string(),
        "apps such as Chrome hear about dark or light: `busctl` did not answer in time".to_string(),
    ] {
        assert!(text.contains(&says), "{says:?} is not in:\n{text}");
    }
    let hung = fs::read_to_string(fake.root.join("hung")).unwrap();
    assert_eq!(hung.lines().count(), 2);
}

#[test]
fn a_word_that_belongs_to_another_option_of_agetty_logs_nobody_in() {
    let fake = Fake::locks_with_ours();
    let long = [
        "--chdir",
        "--chroot",
        "--delay",
        "--erase-chars",
        "--host",
        "--init-string",
        "--issue-file",
        "--kill-chars",
        "--nice",
        "--timeout",
    ];
    let short = ["-C", "-r", "-d", "-H", "-I", "-f", "-P", "-t"];
    let third = format!("text console 3 logs {PAST}3 at the locked screen is past the lock");
    for (options, attached) in [(&long[..], "=1"), (&short[..], "1")] {
        for option in options {
            fake.units(OFF, "", &[]);
            fake.console_starts(3, &format!("agetty {option} -ame tty3"));
            fake.sees_no_way_past();
            for with_its_own in [format!("{option}{attached}"), format!("{option} 1")] {
                fake.console_starts(3, &format!("agetty {with_its_own} -ame tty3"));
                fake.finds(LOCK, Verdict::Problem, &third, "getty@tty3.service");
            }
        }
    }
}

#[test]
fn the_debug_shell_of_systemd_is_a_way_past_the_lock() {
    let fake = Fake::locks_with_ours();
    let shell = "debug-shell.service";
    let on = "systemd's debug shell is switched on";
    let fix = "sudo systemctl disable --now debug-shell.service";
    for state in [
        ["active", "disabled"],
        ["inactive", "enabled"],
        ["inactive", "enabled-runtime"],
    ] {
        fake.units(state, "", &[]);
        fake.finds(LOCK, Verdict::Problem, on, fix);
    }
    for gone in ["masked", "not-found"] {
        fake.unit_says(shell, "LoadState", gone);
        fake.sees_no_way_past();
    }
}

#[test]
fn with_the_console_keys_off_a_console_counts_only_where_keys_of_the_kernel_lead_there() {
    let mut fake = Fake::locks_with_ours();
    fake.has(NO_KEYS);
    fake.units(OFF, "", &[3]);
    let lets_in = "text console 3 logs somebody in without a password, so whoever";
    let fix = "getty@tty3.service";
    let beside = "switches the computer off and on is past the lock";
    let passed_by = "`console-keys no` can be passed by on this computer: after";
    for allowed in ["0", "2", "16", "176", "442"] {
        fake.put(SYSRQ, &format!("{allowed}\n"));
        fake.finds(LOCK, Verdict::Warning, &format!("{lets_in} {beside}"), fix);
        fake.finds(LOCK, Verdict::Fine, ONLY_THE_NETWORK, "");
        fake.says_nothing_of(PERHAPS_ONLY_THE_NETWORK);
        fake.says_nothing_of(passed_by);
        assert!(fake.checked().0);
    }
    let [console, all] = ["Alt+SysRq+R", "Alt+SysRq+E"];
    for (allowed, keys, left) in [
        ("4", console, 0),
        ("5", console, 0),
        ("438", console, 434),
        ("64", all, 0),
        ("1", console, 442),
    ] {
        fake.put(SYSRQ, &format!("{allowed}\n"));
        let presses = format!("{lets_in} presses {keys} and then Ctrl+Alt+F3 at the locked screen");
        fake.finds(LOCK, Verdict::Problem, &presses, fix);
        let told = format!("{passed_by} {keys}, Ctrl+Alt+F1 to F12 lead");
        let less = format!(
            "echo kernel.sysrq={left} | sudo tee -a /etc/sysctl.d/zz-bach.conf && sudo sysctl kernel.sysrq={left},"
        );
        fake.finds(LOCK, Verdict::Warning, &told, &less);
        fake.says_nothing_of(ONLY_THE_NETWORK);
        fake.finds(LOCK, Verdict::Fine, PERHAPS_ONLY_THE_NETWORK, "");
        assert!(!fake.checked().0);
    }
    fake.put(SYSRQ, "16\n");
    fake.put("/proc/cmdline", "quiet sysrq_always_enabled rw\n");
    let out = "take `sysrq_always_enabled` out of the kernel's options";
    fake.finds(LOCK, Verdict::Warning, passed_by, out);
    fake.put("/proc/cmdline", "quiet rw\n");
    fake.says_nothing_of(passed_by);
    fake.put(SYSRQ, "\n");
    fake.finds(LOCK, Verdict::Warning, &format!("{lets_in} {beside}"), fix);
    fake.could_not_see(
        "whether keys of the kernel pass `console-keys no` by: /proc/sys/kernel/sysrq does not say it",
    );
    fake.says_nothing_of(ONLY_THE_NETWORK);
    fake.finds(LOCK, Verdict::Fine, PERHAPS_ONLY_THE_NETWORK, "");
}

#[test]
fn the_line_that_bach_goes_by_says_whether_the_console_keys_work_at_the_lock() {
    let mut fake = Fake::locks_with_ours();
    fake.sees_no_way_past();
    fake.says_nothing_of(ONLY_THE_NETWORK);
    fake.goes_by(NO_KEYS);
    fake.sees_no_way_past();
    fake.finds(LOCK, Verdict::Fine, ONLY_THE_NETWORK, "");
    fake.has("lock { console-keys yes }");
    fake.says_nothing_of(ONLY_THE_NETWORK);
    fake.goes_by("lock { a-word-of-tomorrow 1; console-keys no }");
    fake.says_nothing_of(ONLY_THE_NETWORK);
    fake.saves(NO_KEYS);
    fake.says_nothing_of(ONLY_THE_NETWORK);
    fake.status = None;
    fake.finds(LOCK, Verdict::Fine, ONLY_THE_NETWORK, "");
}

#[test]
fn while_nobody_knows_by_which_block_bach_goes_no_key_surely_leads_to_a_console_or_nowhere() {
    let mut fake = Fake::locks_with_ours();
    fake.has(NO_KEYS);
    fake.put(RULES_OF_LOGIN, NOT_COUNTED);
    fake.units(["active", "enabled"], "", &[]);
    let not_read = "lock { a-word-of-tomorrow 1; console-keys no }";
    let silent = "no answer in time".to_string();
    let answered = fake.status.clone();
    let states = [
        (Some(Err(silent.clone())), None, NO_KEYS, 2),
        (answered.clone(), Some(silent), NO_KEYS, 1),
        (answered, None, not_read, 2),
    ];
    for (status, unclear, block, first) in states {
        fake.status = status;
        fake.unclear = unclear;
        fake.goes_by(block);
        fake.could_not_see("whether Ctrl+Alt+F1 to F12 lead from the locked screen to the text consoles: the settings for the lock that Bach goes by are not known");
        fake.could_not_see(&format!("whether somebody at the locked screen can go on guessing your password at text console {first}, where nothing counts wrong ones: whether a key leads there is not known"));
        let shell = "asks for no password, perhaps also while the screen is locked";
        fake.finds(LOCK, Verdict::Problem, shell, "");
        fake.units(["active", "enabled"], "", &[3]);
        let open = "text console 3 logs somebody in without a password, so whoever switches the computer off and on is past the lock, and perhaps whoever sits at the locked screen";
        fake.finds(LOCK, Verdict::Warning, open, "");
        fake.units(["active", "enabled"], "", &[]);
        for sure in [
            "whoever presses Ctrl+Alt+F",
            "and only `console-keys no` keeps",
            "`console-keys no` can be passed by",
            ONLY_THE_NETWORK,
            PERHAPS_ONLY_THE_NETWORK,
        ] {
            fake.says_nothing_of(sure);
        }
    }
}

#[test]
fn the_debug_shell_stays_a_problem_with_the_console_keys_off() {
    let mut fake = Fake::locks_with_ours();
    fake.has(NO_KEYS);
    let shell = "usually Ctrl+Alt+F9, has a shell with every right and asks for no password,";
    let fix = "disable --now debug-shell.service";
    let only = format!(
        "{shell} and only `console-keys no` keeps whoever sits at the locked screen from it"
    );
    for state in [
        ["active", "enabled"],
        ["active", "disabled"],
        ["inactive", "enabled-runtime"],
    ] {
        fake.units(state, "", &[]);
        fake.finds(LOCK, Verdict::Problem, &only, fix);
    }
    fake.put(SYSRQ, "438\n");
    let also = format!("{shell} also while the screen is locked");
    fake.finds(LOCK, Verdict::Problem, &also, fix);
    fake.put(SYSRQ, "\n");
    let perhaps = format!("{shell} perhaps also while the screen is locked");
    fake.finds(LOCK, Verdict::Problem, &perhaps, fix);
}

#[test]
fn a_text_console_where_nothing_counts_wrong_passwords_lets_a_stranger_guess() {
    let mut fake = Fake::locks_with_ours();
    let guesses = "nothing counts wrong passwords at the text consoles, so whoever presses Ctrl+Alt+F2 at the locked screen can go on guessing yours there";
    let fix = "or write `console-keys no` into the `lock` block";
    let common = "/etc/pam.d/common-auth";
    fake.put(
        RULES_OF_LOGIN,
        "auth optional pam_faildelay.so\n@include common-auth\n",
    );
    fake.put(common, "auth [success=1 default=ignore] pam_unix.so\n");
    fake.finds(LOCK, Verdict::Warning, guesses, fix);
    fake.says_nothing_of(NO_WAY_PAST);
    for counts in [
        "auth required pam_faillock.so preauth\nauth [default=die] pam_faillock.so audit authfail\n",
        "auth required /lib/security/pam_tally2.so deny=3\n",
    ] {
        fake.put(common, counts);
        fake.sees_no_way_past();
    }
    for only_looks in [
        "account required pam_faillock.so\n",
        "auth required pam_faillock.so preauth\nauth required pam_unix.so\nauth required pam_faillock.so authsucc\n",
    ] {
        fake.put(common, only_looks);
        fake.finds(LOCK, Verdict::Warning, guesses, fix);
    }
    let can_guess = |number: u32, last: u32| {
        format!(
            "whether somebody at the locked screen can go on guessing your password at text console {number}, where nothing counts wrong ones: nothing runs there now, and whether systemd starts it when somebody goes there is not known: NAutoVTs is {last}"
        )
    };
    fake.starts_consoles_up_to(0);
    fake.could_not_see(&can_guess(2, 0));
    fake.units(OFF, "", &[2]);
    fake.starts_consoles_up_to(2);
    fake.finds(
        LOCK,
        Verdict::Problem,
        &format!("text console 2 logs {PAST}2 "),
        "",
    );
    fake.could_not_see(&can_guess(3, 2));
    fake.starts_consoles_up_to(6);
    fake.finds(
        LOCK,
        Verdict::Warning,
        "Ctrl+Alt+F3 at the locked screen can go on",
        fix,
    );
    fake.take(common);
    let unknown = "whether the text consoles count wrong passwords: ";
    fake.finds(
        LOCK,
        Verdict::NotChecked,
        &format!("{unknown}/etc/pam.d/login takes the rules of `common-auth`, which is not there"),
        "",
    );
    fake.take(RULES_OF_LOGIN);
    let none = format!("{unknown}login has no rules in /etc/pam.d");
    fake.finds(LOCK, Verdict::NotChecked, &none, "");
    fake.has(NO_KEYS);
    fake.says_nothing_of("count wrong passwords");
}

#[test]
fn a_console_where_a_stranger_can_guess_counts_wherever_a_key_leads_there() {
    let mut fake = Fake::locks_with_ours();
    fake.put(RULES_OF_LOGIN, NOT_COUNTED);
    let guesses = "nothing counts wrong passwords at the text consoles, so whoever presses ";
    let at = "at the locked screen can go on guessing yours there";
    fake.has(NO_KEYS);
    fake.says_nothing_of(guesses);
    fake.put(SYSRQ, "4\n");
    let presses = format!("{guesses}Alt+SysRq+R and then Ctrl+Alt+F2 {at}");
    fake.finds(LOCK, Verdict::Warning, &presses, SET_UP_FAILLOCK);
    fake.says_nothing_of("or write `console-keys no`");
    fake.put(RULES_OF_LOGIN, COUNTED);
    fake.says_nothing_of(guesses);
}

#[test]
fn where_it_is_not_known_whether_somebody_can_guess_at_a_console_the_check_says_so() {
    let mut fake = Fake::locks_with_ours();
    fake.put(RULES_OF_LOGIN, NOT_COUNTED);
    fake.tool("loginctl", "exit 1");
    let can_guess = "whether somebody at the locked screen can go on guessing your password at text console 2, where nothing counts wrong ones: nothing runs there now, and whether systemd starts it when somebody goes there is not known: ";
    fake.could_not_see(can_guess);
    let getty = "getty@tty5.service";
    fake.unit_says(getty, "ActiveState", "active");
    let fifth =
        "so whoever presses Ctrl+Alt+F5 at the locked screen can go on guessing yours there";
    fake.finds(LOCK, Verdict::Warning, fifth, SET_UP_FAILLOCK);
    fake.says_nothing_of(can_guess);
    let unless = "unless that is the console of Bach itself, which is not known";
    fake.says_nothing_of(unless);
    fake.bach_knows_not("XDG_VTNR");
    let first = fifth.replace("F5", "F1");
    fake.finds(LOCK, Verdict::Warning, &format!("{first}, {unless}"), "");
    fake.unit_says(getty, "ActiveState", "inactive");
    fake.put(RULES_OF_LOGIN, COUNTED);
    fake.sees_no_way_past();
}

#[test]
fn what_systemd_does_not_tell_is_not_checked_and_the_rest_is_told() {
    let fake = Fake::locks_with_ours();
    let all = "whether a text console or the login screen lets somebody in without a password: ";
    for told in ["", "echo Id=debug-shell.service; echo; echo Id=its.service"] {
        fake.tool("systemctl", told);
        fake.could_not_see(&format!("{all}`systemctl show` did not say it"));
    }
    fake.systemd("wayland-2", "active", "");
    let shell = "whether systemd's debug shell is switched on: ";
    let login = "whether the login screen lets somebody in without a password: ";
    let third = "whether text console 3 lets somebody in without a password: ";
    let every = "whether the text consoles 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12 let somebody in without a password: ";
    let unsaid = "`systemctl show` did not say its ";
    let getty = |number| format!("getty@tty{number}.service");
    let every_one = (1..=12).map(getty);
    for id in every_one.chain(["debug-shell.service", "its.service"].map(str::to_string)) {
        fake.put(&format!("/units/{id}"), &format!("\nId={id}\n"));
    }
    for what in [shell, login, every] {
        fake.could_not_see(&format!("{what}{unsaid}LoadState"));
    }
    let console = "getty@tty3.service";
    for (what, id, lacks) in [
        (shell, "debug-shell.service", "ActiveState"),
        (shell, "debug-shell.service", "UnitFileState"),
        (third, console, "ActiveState"),
    ] {
        fake.units(OFF, "greetd", &[2]);
        fake.unit_says(id, lacks, "");
        fake.could_not_see(&format!("{what}{unsaid}{lacks}"));
        let second = format!("text console 2 logs {PAST}2 ");
        fake.finds(LOCK, Verdict::Problem, &second, "");
    }
    let whole = started("agetty -a me");
    let cut_off = whole.split_once(" \"me\"").unwrap().0;
    let two = whole.replacen(") 1 ", ") 2 ", 1);
    assert_ne!(two, whole);
    for (what, id) in [(login, "its.service"), (third, console)] {
        for said in [
            "",
            "a(sasbttttuii) 0",
            &two,
            cut_off,
            &format!("{cut_off} \"me"),
        ] {
            fake.units(OFF, "greetd", &[]);
            fake.unit_starts(id, said);
            fake.could_not_see(&format!(
                "{what}`busctl` did not name the one program it starts"
            ));
        }
    }
    fake.units(OFF, "", &[]);
    fake.unit_says(console, "LoadState", "bad-setting");
    fake.could_not_see(&format!("{third}systemd says `bad-setting` of its file"));
    fake.unit_says(console, "LoadState", "masked");
    fake.sees_no_way_past();
    fake.tool("systemctl", "exit 1");
    fake.could_not_see(all);
    fake.take("/usr/bin/systemctl");
    fake.could_not_see(&format!("{all}there is no systemd here"));
    fake.systemd("wayland-2", "active", "");
    fake.units(OFF, "", &[]);
    fake.tool("busctl", "echo 'a(sasbttttuii) 1 \"x\" 0 '; exit 1");
    fake.could_not_see(&format!(
        "{every}`busctl` did not name the one program it starts"
    ));
    fake.take("/usr/bin/busctl");
    fake.could_not_see(&format!("{every}`busctl` is not installed"));
}

#[test]
fn only_a_login_that_bach_set_up_is_known_to_ask_for_a_password() {
    let fake = Fake::locks_with_ours();
    let not_known = |command: &str, program: &str| {
        fake.units(OFF, command, &[]);
        fake.could_not_see(&format!(
            "whether the login screen lets somebody in without a password: bachctl does not read the settings of `{program}`"
        ));
    };
    not_known("ly", "ly");
    not_known("/usr/bin/sddm", "sddm");
    fake.units(OFF, "greetd", &[]);
    fake.sees_no_way_past();
    fake.take(LOGIN_SETTINGS);
    not_known("greetd", "greetd");
    let drawn = "bach/bach-login-start\"";
    let text = OF_OUR_LOGIN.replace(drawn, "bach/bach-login-start --text\"");
    fake.put(LOGIN_SETTINGS, &text);
    fake.units(OFF, "greetd", &[]);
    fake.sees_no_way_past();
    fake.put(LOGIN_SETTINGS, OF_OUR_LOGIN);
    not_known("greetd --config /etc/greetd/other.toml", "greetd");
    for changed in [
        OF_OUR_LOGIN.replace("Written by", "From"),
        OF_OUR_LOGIN.replace("bach-login-start", "bach-other"),
        OF_OUR_LOGIN.replace(drawn, "tuigreet\" # was bach-login-start"),
        OF_OUR_LOGIN.replace(drawn, "tuigreet --cmd /x/bach-login-start\""),
        format!("{OF_OUR_LOGIN}[initial_session]\ncommand = \"bach --tty\"\nuser = \"me\"\n"),
    ] {
        fake.put(LOGIN_SETTINGS, &changed);
        not_known("greetd", "greetd");
    }
    fake.put(LOGIN_SETTINGS, OF_OUR_LOGIN);
    fake.put("/etc/greetd/greetd.conf", "[default_session]\n");
    not_known("greetd", "greetd");
}

#[test]
fn an_account_whose_password_opens_no_lock_is_told_before_the_first_one() {
    let mut fake = Fake::locks_with_ours();
    let service = "/usr/lib/pam.d/bach-lock";
    let ours = include_str!("../../../../../share/pam.d/bach-lock");
    fake.put(service, ours);
    let stuck = ", so a lock could not be opened";
    let empty = "your account has no password, and Bach takes no empty one";
    let closed = "the password of your account is switched off (`passwd -S` says L)";
    let elsewhere = "this computer keeps no password of your account";
    let locked = "me L 2026-12-01 0 99999 7 -1";
    let own = format!("me:x:{}", fake.uid);
    for (told, accounts, what, fix) in [
        ("me NP 2026-12-01 0 99999 7 -1", &own, empty, "passwd"),
        ("me NP", &own, empty, "passwd"),
        (locked, &own, closed, "sudo passwd $USER"),
        (
            "me L",
            &"other:x:9998".to_string(),
            elsewhere,
            "/etc/pam.d/login has it",
        ),
        (
            "me P",
            &"other:x:9998".to_string(),
            elsewhere,
            "/etc/pam.d/login has it",
        ),
    ] {
        fake.passwd(told);
        fake.accounts(&[accounts]);
        fake.finds(LOCK, Verdict::Problem, what, fix);
        fake.finds(LOCK, Verdict::Problem, stuck, fix);
    }
    fake.passwd(locked);
    fake.accounts(&[&own]);
    fake.has(PLAIN);
    fake.locks(5, named("my-lock"));
    fake.says_nothing_of("your account");
    fake.has(FALLBACK);
    let instead = format!("{closed}, so nothing can stand in for `my-lock`");
    fake.finds(LOCK, Verdict::Warning, &instead, "sudo passwd $USER");
}

#[test]
fn what_the_password_cannot_tell_is_not_checked() {
    let fake = Fake::locks_with_ours();
    let unknown = "whether your account has a password that opens the lock: ";
    let not_checked = |why: &str| {
        fake.finds(LOCK, Verdict::NotChecked, &format!("{unknown}{why}"), "");
        fake.says_nothing_of("so a lock could not be opened");
    };
    for told in ["me P", "me L"] {
        fake.passwd(told);
        not_checked("this computer has the account, but `passwd -S` does not say");
    }
    fake.take("/etc/passwd");
    not_checked("there is no /etc/passwd");
    fake.tool("passwd", "exit 1");
    not_checked("`passwd -S` failed");
    fake.tool("passwd", "");
    not_checked("`passwd -S` did not say it");
}

#[test]
fn only_another_check_of_the_password_leaves_the_account_open() {
    let fake = Fake::locks_with_ours();
    let service = "/usr/lib/pam.d/bach-lock";
    let ours = include_str!("../../../../../share/pam.d/bach-lock");
    let closed = "the password of your account is switched off (`passwd -S` says L)";
    fake.passwd("me L 2026-12-01 0 99999 7 -1");
    for more in [
        "",
        "session optional pam_limits.so\n",
        "account required pam_sss.so\n",
        "# auth sufficient pam_sss.so\n",
        "auth required pam_env.so # pam_sss.so\n",
        "auth [success=ok default=ignore] pam_faildelay.so delay=1\n",
        "-auth optional pam_gnome_keyring.so\n",
        "account include system-auth\n",
    ] {
        fake.put(service, &format!("{ours}{more}"));
        fake.finds(LOCK, Verdict::Problem, closed, "sudo passwd $USER");
    }
    for (more, another) in [
        ("auth sufficient pam_sss.so\n", "pam_sss.so"),
        (
            "-AUTH Sufficient /lib/security/pam_u2f.so cue\n",
            "pam_u2f.so",
        ),
        (
            "auth [success=done default=ignore] pam_sss.so\n",
            "pam_sss.so",
        ),
        ("auth \\\n  sufficient \\\n  pam_sss.so\n", "pam_sss.so"),
    ] {
        fake.put(service, &format!("{ours}{more}"));
        let says = format!(
            "opens the lock: {closed}, but {service} also asks `{another}`, and bachctl cannot tell what that says"
        );
        fake.finds(LOCK, Verdict::NotChecked, &says, "");
        fake.says_nothing_of("so a lock could not be opened");
    }
    fake.passwd("me P 2026-12-01 0 99999 7 -1");
    fake.says_nothing_of("opens the lock:");
}

#[test]
fn the_rules_that_the_locks_service_takes_from_other_files_count_like_its_own() {
    let fake = Fake::locks_with_ours();
    let service = "/etc/pam.d/bach-lock";
    let ours = include_str!("../../../../../share/pam.d/bach-lock");
    let closed = "the password of your account is switched off (`passwd -S` says L)";
    let not_checked = |why: &str| {
        let says = format!("opens the lock: {closed}, but {why}");
        fake.finds(LOCK, Verdict::NotChecked, &says, "");
        fake.says_nothing_of("so a lock could not be opened");
    };
    fake.passwd("me L 2026-12-01 0 99999 7 -1");
    fake.put("/usr/lib/pam.d/rules", ours);
    fake.put("/etc/pam.d/around", "@include rules\nauth include around\n");
    let takes = [
        "auth include rules\n",
        "auth substack rules\n",
        "@include rules\n",
        "auth include /usr/lib/pam.d/rules\n",
        "auth substack around\nauth include bach-lock\n",
        "account include nothing\n",
    ];
    for take in takes {
        fake.put(service, take);
        fake.finds(LOCK, Verdict::Problem, closed, "sudo passwd $USER");
    }
    fake.put(
        "/usr/lib/pam.d/rules",
        &format!("{ours}auth sufficient pam_sss.so\n"),
    );
    for take in takes.iter().take(5) {
        fake.put(service, take);
        not_checked("/usr/lib/pam.d/rules also asks `pam_sss.so`, and bachctl cannot tell what");
    }
    fake.put("/etc/pam.d/rules", ours);
    fake.put(service, "auth include rules\n");
    fake.finds(LOCK, Verdict::Problem, closed, "sudo passwd $USER");
    fake.put(service, "auth include system-auth\n");
    not_checked(&format!(
        "{service} takes the rules of `system-auth`, which is not there"
    ));
    fs::create_dir(fake.root.join("etc/pam.d/system-auth")).unwrap();
    not_checked("/etc/pam.d/system-auth is not a file");
    fake.put(service, "auth include 1\n");
    for number in 1..=31 {
        let next = format!("auth include {}\n", number + 1);
        fake.put(&format!("/etc/pam.d/{number}"), &next);
    }
    fake.put("/etc/pam.d/31", ours);
    fake.finds(LOCK, Verdict::Problem, closed, "sudo passwd $USER");
    fake.put("/etc/pam.d/31", "auth include 32\n");
    fake.put("/etc/pam.d/32", ours);
    not_checked("its rules stand in more than 32 files");
}
