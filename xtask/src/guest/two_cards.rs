use super::*;

const SHOWING: &str = "beside";
const RUN: u64 = 150;
const WITHIN: Duration = Duration::from_secs(25);
const PICTURES_READ: usize = 20;
const ALL_BLACK: &str = "0x4c4126bf";
const NOT_BLACK: &str = "the other card does not show the black picture of the lock program alone";
const LEFT_THERE: &str = "the other card still shows the session on another console";
const PRESSED_AGAIN: Duration = Duration::from_secs(1);
const CTRL: &str = "29";
const ALT: &str = "56";
const SHOWS: &str = "other graphics card: beside; shows on its monitors what the first one draws\n";
const CLOSED: &str = "other graphics card: beside; not used, no monitor detected on it\n";
const TAKEN_OVER: &str = "graphics card: /dev/dri/card1 (beside)\n";
const DRAWN_BESIDE: &str =
    "other graphics card: bach; shows on its monitors what the first one draws\n";

pub(super) fn two_cards(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    let home = active_vt()?;
    let mut problems = Vec::new();
    for by in ["gpu", "cpu"] {
        write_settings(AWAKE)?;
        plugs(DEVICE_NAME, true)?;
        plugs(SHOWING, true)?;
        let run = session_told(
            bach,
            &["--draw", by],
            &[],
            RUN,
            Ending::Signal("TERM"),
            NO_BUS,
            |_| lit_by_both(bach, home),
        );
        problems.extend(ended(run, "a stop signal"));
        problems.extend(lit_are(false, false).err());
        if first_problem && !problems.is_empty() {
            break;
        }
    }
    Ok(problems)
}

fn lit_by_both(bach: &Path, home: u32) -> Result<(), String> {
    both_show(bach, SHOWS, "bach started with two graphics cards")?;
    unplugged_and_back(bach)?;
    locked(bach)?;
    left_by_the_keys(bach, home.saturating_add(1))?;
    switch(home)?;
    both_show(bach, SHOWS, "the console came back")?;
    enabled(SHOWING, false)?;
    told(bach, "graphics card: /dev/dri/card0 (bach)\ndrawing: ")?;
    enabled(SHOWING, true)?;
    both_show(bach, SHOWS, "the card that only shows went and came back")?;
    enabled(DEVICE_NAME, false)?;
    told(bach, TAKEN_OVER)?;
    enabled(DEVICE_NAME, true)?;
    both_show(bach, DRAWN_BESIDE, "the card that drew went and came back")
}

fn left_by_the_keys(bach: &Path, to: u32) -> Result<(), String> {
    let function_key = (58 + to).to_string();
    let keys = [CTRL, ALT, function_key.as_str()];
    Keyboard::heard_by_pressing(&keys, PRESSED_AGAIN, || {
        active_vt().is_ok_and(|vt| vt == to)
    })?;
    told(bach, "session: switched away\n")?;
    within(|| match picture(SHOWING)? {
        shown if shown == ALL_BLACK => Ok(()),
        shown => Err(format!("{LEFT_THERE} ({shown})")),
    })
}

fn unplugged_and_back(bach: &Path) -> Result<(), String> {
    plugs(SHOWING, false)?;
    told(bach, CLOSED)?;
    lit_are(true, false).map_err(|why| format!("with one monitor unplugged {why}"))?;
    plugs(SHOWING, true)?;
    both_show(
        bach,
        SHOWS,
        "the monitor of the other card was plugged in again",
    )
}

fn locked(bach: &Path) -> Result<(), String> {
    let mut lock = Lock::start()?;
    lock.heard(locker::LOCKED, "with two graphics cards")?;
    let when = "the session was locked on two graphics cards";
    shows_lock(bach, LOCK_HELD, locker::PICTURES, when)?;
    black_beside(when)?;
    plugs(SHOWING, false)?;
    lit_are(true, false)?;
    plugs(SHOWING, true)?;
    let when = "a monitor of the other card was plugged in at the lock";
    lit_are(true, true).map_err(|why| format!("{when}: {why}"))?;
    shows_lock(bach, LOCK_HELD, locker::PICTURES, when)?;
    black_beside(when)?;
    lock.kill()?;
    let when = "the lock program was killed on two graphics cards";
    shows_lock(bach, LOCK_GONE, 0, when)?;
    let mut again = Lock::start()?;
    again.heard(locker::LOCKED, "when it took over the lock")?;
    again.unlock()?;
    both_show(bach, SHOWS, "the session was unlocked")
}

fn shows_lock(bach: &Path, held: &str, pictures: usize, when: &str) -> Result<(), String> {
    within(|| lock_shown(bach, held, 2, pictures, &[], when).map(drop))
}

fn black_beside(when: &str) -> Result<(), String> {
    within(|| match picture(SHOWING)? {
        shown if shown == ALL_BLACK => Ok(()),
        shown => Err(format!("{when}: {NOT_BLACK} ({shown})")),
    })
}

fn both_show(bach: &Path, says: &str, when: &str) -> Result<(), String> {
    let shown = lit_are(true, true)
        .and_then(|()| told(bach, says))
        .and_then(|()| {
            within(|| match (picture(DEVICE_NAME)?, picture(SHOWING)?) {
                (one, other) if one != other => Ok(()),
                _ => Err("both show the same, so one of them is not drawn".to_string()),
            })
        });
    shown.map_err(|why| format!("{when}: {why}"))?;
    say(&format!("vm-guest: {when}: both cards show their screen"));
    Ok(())
}

fn told(bach: &Path, wanted: &str) -> Result<(), String> {
    within(|| {
        let status = status(bach)?;
        if status.contains(wanted) {
            Ok(())
        } else {
            Err(format!("bachctl status does not say {wanted:?}:\n{status}"))
        }
    })
}

fn lit_are(one: bool, other: bool) -> Result<(), String> {
    within(|| {
        [(DEVICE_NAME, one), (SHOWING, other)]
            .into_iter()
            .try_for_each(|(card, wanted)| {
                let path = Path::new(DEBUGFS).join("dri").join(card).join("state");
                let state = fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                match lit(&parse_state(&state))?.len() {
                    shown if shown == usize::from(wanted) => Ok(()),
                    shown => Err(format!("the card {card} had {shown} lit screens")),
                }
            })
    })
}

fn within(reached: impl Fn() -> Result<(), String>) -> Result<(), String> {
    let until = Instant::now() + WITHIN;
    loop {
        match reached() {
            Err(why) if Instant::now() >= until => return Err(why),
            Err(_) => sleep(POLL),
            Ok(()) => return Ok(()),
        }
    }
}

fn picture(card: &str) -> Result<String, String> {
    let crc = Path::new(DEBUGFS).join(format!("dri/{card}/crtc-0/crc"));
    write(&crc.join("control"), "auto")?;
    let unread = |e: std::io::Error| format!("cannot read what {card} shows: {e}");
    let data = fs::File::open(crc.join("data")).map_err(unread)?;
    let mut last = String::new();
    for line in BufReader::new(data).lines().take(PICTURES_READ) {
        let line = line.map_err(unread)?;
        let now = line.split_whitespace().last().unwrap_or_default();
        if now == last {
            return Ok(last);
        }
        last = now.to_string();
    }
    Err(format!("what {card} shows did not come to rest"))
}

fn plugs(card: &str, plugged: bool) -> Result<(), String> {
    let status = device(card).join("connectors/connector0/status");
    write(&status, if plugged { "1" } else { "2" })
}

fn enabled(card: &str, there: bool) -> Result<(), String> {
    write(&device(card).join("enabled"), if there { "1" } else { "0" })
}

fn device(card: &str) -> PathBuf {
    Path::new(DEVICE).with_file_name(card)
}

pub(super) fn cards_with_one_screen() -> Result<(), String> {
    a_card(Path::new(DEVICE), 1, &[true])?;
    a_card(&device(SHOWING), 1, &[true])
}
