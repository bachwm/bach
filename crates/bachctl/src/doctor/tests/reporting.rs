use super::*;

const SECRET: &str = "Zanzibar";

fn told(fake: &Fake) -> String {
    let written = report::Written::on(&fake.machine(), || ());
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
    let saved = || report::Written::on(&fake.machine(), || ()).file.unwrap();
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

fn puts_the_counters(fake: &Fake, up: &str, spent: u32, busy: u32, card: &str) {
    let stat = |pid: u32, spent: u32| {
        let line = format!("{pid} (a ) b) S 1 1 1 0 -1 0 0 0 0 0 {spent} {spent} 7 7 20\n");
        fake.put(&format!("/proc/{pid}/stat"), &line);
    };
    stat(PID, spent);
    stat(730, 2 * spent);
    fake.put("/proc/uptime", up);
    fake.put(
        "/proc/stat",
        &format!("cpu  {busy} 0 0 900 0 0 0 0 5 5\ncpu0 1 0\ncpu1 1 0\nintr 1\n"),
    );
    for file in ["8", "9"] {
        fake.put(&format!("/proc/{PID}/fdinfo/{file}"), card);
    }
}

fn performance(fake: &Fake, changes: impl FnOnce()) -> String {
    let text = report::Written::on(&fake.machine(), changes).text;
    let (_, part) = text.split_once("== Performance\n").unwrap();
    part.split_once("\n\n").unwrap().0.to_string()
}

#[test]
fn a_report_says_what_bach_costs() {
    let fake = Fake::healthy();
    fake.process(730, &["bach-wm"], "/usr/bin/bach-wm");
    fake.process(731, &[SECRET], "/usr/bin/x");
    for (pid, above, name) in [
        (739, PID, "bach"),
        (740, 739, "bach-xwayland-satellite"),
        (741, 740, "Xwayland"),
        (742, 1, "Xwayland"),
    ] {
        fake.process(pid, &[name], "/usr/bin/x");
        fake.put(&format!("/proc/{pid}/environ"), "HOME=/h");
        fake.below(pid, above);
    }
    fake.put(
        &format!("/proc/{PID}/smaps_rollup"),
        "0-1 ---p 0 00:00 0 [rollup]\nRss: 4000 kB\nPrivate_Clean: 1000 kB\nPrivate_Dirty: 1000 kB\n",
    );
    fake.put("/proc/meminfo", "MemTotal: 9 kB\nMemAvailable: 5000 kB\n");
    let card = |spent: u64, cycles: u64, clock: u64| {
        format!(
            "drm-driver:\ti915
drm-client-id:\t4
drm-pdev:\t0000:00:02.0
drm-engine-render:\t{spent} ns
drm-cycles-render:\t{cycles}
drm-total-cycles-render:\t{clock}
drm-engine-video:\t{spent} ns
drm-engine-capacity-video:\t2
drm-cycles-ccs:\t{cycles}
drm-total-cycles-ccs:\t{clock}
drm-engine-capacity-ccs:\t4
drm-cycles-still:\t{cycles}
drm-total-cycles-still:\t7
drm-resident-system0:\t3 MiB
drm-memory-system0:\t3 MiB
drm-memory-gtt:\t1024 KiB
"
        )
    };
    puts_the_counters(&fake, "50.25 9.00", 10, 100, &card(5, 10, 100));
    let part = performance(&fake, || {
        let card = card(500_000_005, 20, 200);
        puts_the_counters(&fake, "52.25 9.50", 20, 400, &card);
    });
    assert_eq!(
        part,
        "time measured: 2.0 s
Bach: 10.0 % of one core, memory 2.0 MB of its own, 4.1 MB with what it shares
bach-wm: 20.0 % of one core, memory not known of its own, not known with what it shares
bach-xwayland-satellite: not known, memory not known of its own, not known with what it shares
Xwayland: not known, memory not known of its own, not known with what it shares
graphics card, used by Bach: i915 ccs 2.5 %, i915 render 25.0 %, i915 video 12.5 %
graphics memory, held by Bach: i915 gtt 1.0 MB, i915 system0 3.1 MB
whole computer: 100.0 % of all 2 cores, 5.1 MB of memory available
effects left out because frames came late: 0 times in the last hour of the log"
    );
}

#[test]
fn what_cannot_be_measured_is_not_known_and_nothing_is_waited_for_without_bach() {
    let mut fake = Fake::healthy();
    fake.take("/h/.local/state/bach/blackbox");
    assert_eq!(
        performance(&fake, || ()),
        "time measured: not known
Bach: not known, memory not known of its own, not known with what it shares
graphics card, used by Bach: not known, the driver does not tell it
graphics memory, held by Bach: not known, the driver does not tell it
whole computer: not known, not known of memory available
effects left out because frames came late: not known"
    );
    fake.status = None;
    let part = performance(&fake, || unreachable!("no Bach runs"));
    assert_eq!(part, "no running Bach was found, so nothing was measured");
}

#[test]
fn a_report_counts_how_often_effects_were_left_out_only_in_the_log_of_the_running_bach() {
    let mut fake = Fake::healthy();
    let says = |fake: &Fake, times: &str| {
        let part = performance(fake, || ());
        let line = format!("effects left out because frames came late: {times}");
        assert_eq!(part.lines().last(), Some(line.as_str()));
    };
    let late = |ms: u64| {
        let late = bach_status::CARD_IS_LATE;
        format!("1 {ms} remark {late}; x are left out #0\n")
    };
    let begun = format!("{}1 0 start x #0\n", late(1));
    fake.box_says(&begun);
    says(&fake, "0 times in the last hour of the log");
    let (old, new) = (late(5), late(7_000_000) + &late(7_100_000));
    fake.box_says(&format!("{begun}{old}{new}1 7200000 remark x #0\n"));
    says(&fake, "2 times in the last hour of the log");
    fake.now().black_box = None;
    says(&fake, "not known");
    fake.status = Some(Err("no answer".to_string()));
    says(&fake, "not known");
    let fake = Fake::healthy();
    fake.box_says(&begun);
    fake.take(&format!("/proc/{PID}/environ"));
    says(&fake, "not known");
}
