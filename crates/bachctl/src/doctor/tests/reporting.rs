use super::*;

const SECRET: &str = "Zanzibar";

fn told(fake: &Fake) -> String {
    let written = report::Written::on(&fake.machine());
    let path = written.file.unwrap();
    let path = path.strip_prefix("/").unwrap();
    assert_eq!(
        fs::read_to_string(fake.root.join(path)).unwrap(),
        written.text
    );
    written.text
}

fn full_of_names() -> Fake {
    let mut fake = Fake::healthy();
    let secret = || SECRET.to_string();
    fake.accounts(&["root:x:9999", &format!("{SECRET}:x:{}", fake.uid)]);
    fake.put("/proc/sys/kernel/hostname", "Zanzibars-laptop\n");
    fake.themes(SECRET, SECRET);
    fake.put(
        "/h/.config/bach/wm.kdl",
        &format!("version 1\nautostart \"{SECRET}\"\nterminal \"{SECRET}\"\n"),
    );
    fake.put("/h/.config/bach/power.kdl", &format!("{SECRET} 1\n"));
    fake.process(
        720,
        &["/opt/x", "--type=gpu-process", "--use-gl=disabled"],
        &format!("/opt/{SECRET}"),
    );
    fake.box_says(&format!(
        "1 0 start bach --tty 0.1.0 #00000000\n2 1250 remark {SECRET}: on Zanzibars-laptop #00000000\n3 61007 error /dev/dri/card1 is busy, and so is /mnt/{SECRET}/a: gone #00000000\n4 61008 model Model #00000000\n5 61009 wm window manager rounds: 1 manage #00000000\n"
    ));
    let status = fake.now();
    status.black_box = Some((format!("/home/{SECRET}"), 3));
    status.commanded.settings = vec![(Some(1), secret(), secret())];
    status.commanded.switches = Some(secret());
    status.lock_line = Some(secret());
    status.does_not_lock = Some(NoLock::Because(secret()));
    status.on_login = Some(OnLogin::Lacks(secret()));
    status.awake = Awake {
        held: Some((
            What::Lock,
            Holding {
                now: [asks(SECRET, 5)].into(),
                ..Holding::default()
            },
        )),
        unheard: Some(hears_instead(SECRET, 6)),
        last_use: Some(LastUse {
            ago: Duration::ZERO,
            by: Some((Touch::Key, secret())),
        }),
        ..Awake::default()
    };
    if let Some(wm) = &mut status.wm {
        (wm.program, wm.next) = (Some(secret()), Some(secret()));
    }
    if let Some(x11) = &mut status.x11 {
        x11.program = secret();
    }
    if let Some(locker) = &mut status.locker {
        locker.program = Some(named(SECRET));
        locker.prepared = misfits(SECRET);
        locker.misfits = vec![(named(SECRET), secret())];
    }
    fake
}

#[test]
fn a_report_has_what_developers_need_and_no_names() {
    let fake = full_of_names();
    let shown = fake.report().text();
    assert!(shown.matches(SECRET).count() > 5, "{shown}");
    let text = told(&fake);
    assert!(!text.contains(SECRET), "{text}");
    for part in [
        "wm.kdl starts programs that are not installed: {}",
        "these apps draw without the graphics card",
        "{file} cannot be used",
        "black box: left out; degraded: 3 entries dropped\n",
        "connector 1: lit at 1920x1080 at 60 Hz",
        "0.000 start bach --tty 0.1.0\n",
        "1.250 remark [user]: on [computer]\n",
        "61.007 error /dev/dri/card1 is busy, and so is [path]\n",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(
        !text.contains("61.008") && !text.contains("61.009"),
        "{text}"
    );
}

#[test]
fn neither_a_space_in_a_path_nor_a_cut_line_lets_a_name_through() {
    let fake = Fake::healthy();
    fake.accounts(&[&format!("{SECRET}:x:{}", fake.uid)]);
    let cut = |before: usize| format!("{}{SECRET}", "x ".repeat((LONGEST_LINE - before) / 2));
    let lines = format!(
        "1 0 remark the black box is kept in /mnt/Work Jane {SECRET}s/state/bach #0\n2 0 error {} #0\n3 0 error {} #0\n",
        cut("0.000 error Zanz".len()),
        cut("Zanz".len()),
    );
    fake.box_says(&lines);
    fake.put("/h/.local/state/bach/blackbox.old", &lines);
    let text = told(&fake);
    let kept = "0.000 remark the black box is kept in [path]\n";
    assert_eq!(text.matches(kept).count(), 2, "{text}");
    assert!(!text.contains("Jane") && !text.contains("Zan"), "{text}");
}

#[test]
fn a_user_that_the_computer_does_not_list_is_left_out_too() {
    let mut fake = Fake::healthy();
    fake.environ.push(("USER", SECRET.to_string()));
    fake.process(PID, &["bach", "--tty"], "/usr/bin/bach");
    fake.accounts(&["root:x:9999"]);
    fake.box_says(&format!("1 0 remark {SECRET}, {SECRET}s #0\n"));
    let text = told(&fake);
    let part = format!("0.000 remark [user], {SECRET}s\n");
    assert!(text.contains(&part), "{text}");
}

#[test]
fn a_report_describes_the_computer() {
    let fake = Fake::healthy();
    fake.put("/etc/os-release", "ID=x\nPRETTY_NAME=\"Some Linux 7\"\n");
    fake.put("/proc/sys/kernel/osrelease", "6.18.1\n");
    fake.put("/proc/cpuinfo", "processor\t: 0\nmodel name\t: A Chip\n");
    fake.put("/proc/meminfo", "MemTotal:   32 kB\n");
    fake.put(
        "/sys/class/drm/card1/device/uevent",
        "DRIVER=i915\nPCI_ID=8086:A7A0\n",
    );
    fake.put("/sys/class/drm/card1-eDP-1/status", "");
    let text = told(&fake);
    let part = "system: Some Linux 7\nkernel: 6.18.1\nprocessor: A Chip\nmemory: 32 kB\ngraphics card: i915, 8086:A7A0\n\n";
    assert!(text.contains(part), "{text}");
}

#[test]
fn the_log_before_the_newest_one_is_told_too_and_each_only_at_its_end() {
    let fake = Fake::healthy();
    let lines = (1..=300).map(|number| format!("{number} {number} remark no. {number} #0\n"));
    fake.put(
        "/h/.local/state/bach/blackbox.old",
        &lines.collect::<String>(),
    );
    let text = told(&fake);
    let (before, newest) = text.split_once("== Newest log").unwrap();
    assert!(before.contains("remark no. 300\n") && before.contains("remark no. 101\n"));
    assert!(!before.contains("remark no. 100\n"));
    assert!(newest.contains("60.000 remark fine\n"));
}

#[test]
fn a_report_lies_among_the_documents_and_replaces_no_other() {
    let fake = Fake::healthy();
    let saved = || report::Written::on(&fake.machine()).file.unwrap();
    fake.put("/h/Documents", "");
    assert_eq!(saved(), PathBuf::from("/h/bach-report.txt"));
    fake.take("/h/Documents");
    fake.put("/h/Documents/x", "");
    assert_eq!(saved(), PathBuf::from("/h/Documents/bach-report.txt"));
    assert_eq!(saved(), PathBuf::from("/h/Documents/bach-report-2.txt"));
    fake.put("/h/Mine too/x", "");
    fake.tool("xdg-user-dir", "[ $1 = DOCUMENTS ] && echo '/h/Mine too'");
    assert_eq!(saved(), PathBuf::from("/h/Mine too/bach-report.txt"));
}
