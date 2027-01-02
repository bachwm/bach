use super::*;

pub(super) const SHAPES: [&str; 2] = ["1 683x512 scale 1.5", "2 768x1024 turned right flipped"];
pub(super) const MIRRORED: &str = "2 at 0,0 1024x768, 1 mirrors 2 turned right";
pub(super) const OBEYED: &str = "3 at 0,0 1024x768, 2 at 1024,0 800x600";
pub(super) const REREAD: &str = "2 at 0,0 600x800 turned right";
pub(super) const MISTAKE_NAMED: &str = "/run/bach-vm-config/bach/config.kdl:2:17: ";
pub(super) const FELL_BACK: &str = "bach: using the last settings that worked";
pub(super) const BLACK_BOX_HEADER: &str = "bach-blackbox 1";
pub(super) const RECORDED: [(&str, &str); 7] = [
    (
        " power screens off: asked by bachctl",
        "the black box has no record of the screens being asked off",
    ),
    (
        " power screens on: asked by bachctl",
        "the black box has no record of the screens being asked on again",
    ),
    (
        " start bach --tty ",
        "the black box does not say that bach started",
    ),
    (
        " settings Settings { grace_period_ms: ",
        "the black box does not say which settings bach used",
    ),
    (
        " event CardReplaced ",
        "the black box has no record of the graphics card being replaced",
    ),
    (
        " remark the graphics card at ",
        "the black box has no record of what bach said",
    ),
    (
        " model Model ",
        "the black box has no checkpoint of the model",
    ),
];
pub(super) const LOADED: &str = "app pictures loaded for drawing: ";
pub(super) const PACED_BY_A_SCREEN: u128 = 20;
pub(super) const ADMINISTRATION: u64 = 1 << 21;
pub(super) const COMMANDED_RECORDED: [&str; 3] =
    ["bachctl: place 1 mode 800x600", NOT_KEPT, COMMAND_KEPT];
pub(super) const SHOWN_GRACE: &str = "grace-period-ms 6000 (from the settings)";
pub fn shown_as(shown: &str, wanted: &str) -> bool {
    let mut lines = shown.lines();
    lines.next() == Some("settings: from the settings file")
        && lines.next().is_some_and(|line| line == SHOWN_GRACE)
        && lines.any(|line| line.starts_with("place 1 \"") && line.contains(wanted))
}

pub fn commands_misrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for wanted in COMMANDED_RECORDED {
        let whole = format!("command {wanted}");
        if !recording
            .lines()
            .any(|line| recorded(line) == Some(whole.as_str()))
        {
            problems.push(format!(
                "the black box does not record the command {wanted:?}"
            ));
        }
    }
    if recording.contains("port:") {
        problems.push("the black box records the name of a monitor".to_string());
    }
    problems
}

pub fn unrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if recording.lines().next() != Some(BLACK_BOX_HEADER) {
        problems.push(format!(
            "the black box does not start with {BLACK_BOX_HEADER:?}"
        ));
    }
    for (wanted, missing) in RECORDED {
        if !recording.lines().any(|line| line.contains(wanted)) {
            problems.push(missing.to_string());
        }
    }
    problems
}

pub fn unsaid<'a>(status: &str, wanted: &[&'a str]) -> Vec<&'a str> {
    wanted
        .iter()
        .filter(|line| !status.contains(*line))
        .copied()
        .collect()
}

pub(super) fn listed_and_plugged(listed: &str) -> Vec<String> {
    listed
        .lines()
        .filter(|line| line.starts_with("monitor ") && !line.contains(": unplugged"))
        .filter_map(|line| line.split(' ').nth(1))
        .map(str::to_string)
        .collect()
}

pub(super) fn flip_shown_and_kept(listed: &str, monitor: &str, value: &str) -> bool {
    let first = format!("monitor {monitor} ");
    let mut lines = listed.lines().skip_while(|line| !line.starts_with(&first));
    let shows = lines
        .next()
        .is_some_and(|line| line.contains(&format!(", flipped {value}, ")));
    let kept = format!("  flipped \"{value}\" (kept)");
    shows
        && lines
            .take_while(|line| line.starts_with("  "))
            .any(|line| line == kept)
        && listed.lines().any(|line| line == "on trial: no")
}

pub(super) fn least_in(took: Duration) -> u128 {
    PACED_BY_A_SCREEN
        .saturating_mul(took.as_millis())
        .div_ceil(PACED_FOR.as_millis())
}

pub fn pictures_loaded(status: &str) -> Result<u64, String> {
    status
        .lines()
        .find_map(|line| line.trim_start().strip_prefix(LOADED))
        .and_then(|told| told.split(',').next()?.parse().ok())
        .ok_or_else(|| {
            format!("bachctl status did not say how many app pictures were loaded: {status:?}")
        })
}

pub fn pictures_drawn(status: &str) -> Vec<u64> {
    status
        .lines()
        .filter_map(|line| line.split_once(" app pictures"))
        .filter_map(|(line, _)| line.rsplit(' ').next())
        .filter_map(|count| count.parse::<u64>().ok())
        .collect()
}

pub fn remembers_both(layouts: &[u8]) -> bool {
    layouts
        .split(|byte| *byte == b'\n')
        .any(|line| line == b"set 2")
}

pub fn holds(kept: &[u8], saved: &[u8]) -> bool {
    kept.splitn(3, |byte| *byte == b'\n').nth(2) == Some(saved)
}

pub fn not_reread(printed: &str, first: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let said = |wanted: &str| {
        printed
            .lines()
            .any(|line| line.trim_end().ends_with(wanted))
    };
    if desktop_told(printed) != Some(REREAD) {
        problems.push(
            "bach did not end with the screens as the settings file it read again asks, or a broken save changed them"
                .to_string(),
        );
    }
    if !printed.contains(LIT_TWICE) {
        problems.push(
            "bach did not change the mode of the lit screen in place: it lit a screen anew"
                .to_string(),
        );
    }
    if !said("settings read again from /run/bach-vm-config/bach/config.kdl") {
        problems.push("bach did not say that it read its settings file again".to_string());
    }
    let off = format!("place 1 is the monitor \"port:{first}\": switched off by the settings");
    if !said(&off) {
        problems.push(
            "bach did not say which monitor the settings it read again switch off".to_string(),
        );
    }
    let mistake = printed
        .lines()
        .any(|line| line.contains("/run/bach-vm-config/bach/config.kdl:2:"));
    if !mistake || !said("the settings file was not taken; Bach goes on with the settings it has") {
        problems.push(
            "bach did not say where the mistake in the saved settings file is and that it goes on with the settings it has"
                .to_string(),
        );
    }
    problems
}

pub fn not_reread_as_asked(printed: &str) -> Vec<String> {
    let wanted =
        "bach: settings read again as bachctl asked, from /run/bach-vm-config/bach/config.kdl";
    if printed.lines().any(|line| line.contains(wanted)) {
        return Vec::new();
    }
    vec![NOT_READ_AS_ASKED.to_string()]
}

pub fn rereading_misrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let holds = |wanted: &str| recording.lines().any(|line| line.contains(wanted));
    if !holds(READ_AGAIN_RECORDED) {
        problems.push("the black box does not say that the settings were read again".to_string());
    }
    if !holds(NOT_TAKEN) {
        problems.push(
            "the black box does not say that a broken settings file was left alone".to_string(),
        );
    }
    if holds("port:") {
        problems.push("the black box holds the name of a monitor".to_string());
    }
    problems
}

pub fn disobeyed(printed: &str, first: &str, third: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if desktop_told(printed) != Some(OBEYED) {
        problems.push(
            "bach did not give the screens the mode and the positions its settings file asks for, with the switched-off screen off the desktop"
                .to_string(),
        );
    }
    let off = format!("place 1 is the monitor \"port:{first}\": switched off by the settings");
    if !printed.lines().any(|line| line.trim_end().ends_with(&off)) {
        problems.push("bach did not say which monitor its settings switch off".to_string());
    }
    let other = format!(
        "the monitor \"port:{third}\" (place 3) has no mode of 1234x567; it gets 1024x768 at "
    );
    if !printed
        .lines()
        .any(|line| line.contains(&other) && line.trim_end().ends_with(" Hz, its own best mode"))
    {
        problems.push(
            "bach did not say that a monitor gets another mode than its settings ask for"
                .to_string(),
        );
    }
    problems
}

pub fn obeying_misrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let holds = |wanted: &str| recording.lines().any(|line| line.contains(wanted));
    if !holds(" look place 1 switched off #") {
        problems.push("the black box does not say which place is switched off".to_string());
    }
    if !holds(" mode place 3 wanted 1234x567 mhz None gets 1024x768 mhz ") {
        problems.push(
            "the black box does not say that a place got another mode than was wanted".to_string(),
        );
    }
    if holds("port:") {
        problems.push("the black box holds the name of a monitor".to_string());
    }
    problems
}

pub fn desktop_told(printed: &str) -> Option<&str> {
    let line = printed
        .lines()
        .rev()
        .find(|line| line.contains("; desktop: "))?;
    let (_, rest) = line.split_once("; desktop: ")?;
    let (desktop, _) = rest.split_once("; places given")?;
    Some(desktop)
}

pub fn unmirrored(printed: &str, second: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if desktop_told(printed) != Some(MIRRORED) {
        problems.push(
            "bach did not take the screen that mirrors off the desktop and say whom it mirrors"
                .to_string(),
        );
    }
    let said = |what: &str| {
        let line = format!("place 1 is the monitor \"port:{second}\": {what}");
        printed
            .lines()
            .position(|printed| printed.trim_end().ends_with(&line))
    };
    let alone = said("scale 1 (Bach's guess), turned right");
    let copies = said("mirrors place 2, turned right");
    if alone.is_none() {
        problems.push(
            "bach did not show the screen that is to mirror as an ordinary screen while it was alone"
                .to_string(),
        );
    }
    if copies.is_none() || copies < alone {
        problems.push(
            "bach did not say that the screen mirrors once the other screen was there".to_string(),
        );
    }
    problems
}

pub fn mirror_misrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let holds = |wanted: &str| recording.lines().any(|line| line.contains(wanted));
    if !holds(" look place 1 scale_120 120 turn Right guessed true #")
        || !holds(" look place 2 scale_120 120 turn Upright guessed true #")
        || !holds(" look place 1 mirrors 2 turn Right #")
    {
        problems.push("the black box does not say which place mirrors which".to_string());
    }
    if holds("port:") {
        problems.push("the black box holds the name of a monitor".to_string());
    }
    problems
}

pub fn shapes(printed: &str) -> Option<Vec<String>> {
    let line = printed
        .lines()
        .rev()
        .find(|line| line.contains("; desktop: "))?;
    let (_, rest) = line.split_once("; desktop: ")?;
    let (desktop, _) = rest.split_once("; places given")?;
    let mut shapes = Vec::new();
    for spot in desktop.split(", ") {
        let (place, rest) = spot.split_once(" at ")?;
        let (_, shape) = rest.split_once(' ')?;
        shapes.push(format!("{place} {shape}"));
    }
    shapes.sort();
    Some(shapes)
}

pub fn unshaped(printed: &str, first: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if shapes(printed).is_none_or(|shapes| shapes != SHAPES) || from_the_left(printed).is_none() {
        problems.push(
            "bach did not give the two screens the scale, the turn and the flip its settings file asks for"
                .to_string(),
        );
    }
    let named = format!(
        "place 1 is the monitor \"big\" (\"port:{first}\"): scale 1.5 (from the settings), not turned"
    );
    if !printed
        .lines()
        .any(|line| line.trim_end().ends_with(&named))
    {
        problems.push(
            "bach did not say what the monitor it scaled is called, by the name it is given and its own"
                .to_string(),
        );
    }
    problems
}

pub fn misrecorded(recording: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let holds = |wanted: &str| recording.lines().any(|line| line.contains(wanted));
    if !holds(" look place 1 scale_120 180 turn Upright guessed false #")
        || !holds(" look place 2 scale_120 120 turn Right flipped guessed true #")
    {
        problems.push(
            "the black box does not say which scale, turn and flip each place got".to_string(),
        );
    }
    if holds("port:") || holds("\"big\"") {
        problems.push("the black box holds the name of a monitor".to_string());
    }
    problems
}

pub fn from_the_left(printed: &str) -> Option<Vec<u64>> {
    let line = printed
        .lines()
        .rev()
        .find(|line| line.contains("; desktop: "))?;
    let (_, rest) = line.split_once("; desktop: ")?;
    let (desktop, _) = rest.split_once("; places given")?;
    let mut places = Vec::new();
    let mut edge = 0u64;
    for spot in desktop.split(", ") {
        let (place, rest) = spot.split_once(" at ")?;
        let (at, size) = rest.split_once(' ')?;
        let size = size.split(' ').next()?;
        let (x, y) = at.split_once(',')?;
        let (width, height) = size.split_once('x')?;
        let (x, y): (u64, u64) = (x.parse().ok()?, y.parse().ok()?);
        let (width, height): (u64, u64) = (width.parse().ok()?, height.parse().ok()?);
        if x != edge || y != 0 || width == 0 || height == 0 {
            return None;
        }
        edge = edge.checked_add(width)?;
        places.push(place.parse().ok()?);
    }
    Some(places)
}

pub fn unkept(record: &[u8], settings: &str, when: &str) -> Vec<String> {
    if holds(record, settings.as_bytes()) {
        Vec::new()
    } else {
        vec![format!("bach kept no copy of the settings it read {when}")]
    }
}

pub fn unrecovered(printed: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !printed.contains(MISTAKE_NAMED) {
        problems.push("bach did not say where the mistake in its settings file is".to_string());
    }
    if !printed.contains(FELL_BACK) {
        problems.push(
            "bach did not go back to the last settings that worked when its settings file had a mistake"
                .to_string(),
        );
    }
    problems
}

pub fn placed(printed: &str, wanted: &str) -> bool {
    printed
        .lines()
        .any(|line| line.trim_end().ends_with(wanted))
}

pub fn administers(status: &str) -> Option<bool> {
    let held = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rights| u64::from_str_radix(rights.trim(), 16).ok())
            .map(|rights| rights & ADMINISTRATION != 0)
    };
    Some(held("CapEff:")? || held("CapPrm:")?)
}

pub fn unclean(printed: &str, ending: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !printed.contains(&format!("stopped cleanly by {ending}")) {
        problems.push(format!("bach was not stopped by {ending}"));
    }
    for healthy in ["stalled screens: 0", "display errors: 0"] {
        if !printed.contains(healthy) {
            problems.push(format!("bach did not report {healthy}"));
        }
    }
    problems
}
