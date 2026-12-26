use super::*;

pub(super) const TEXT: i64 = 0;
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Left {
    pub lit: Vec<String>,
    pub owners: usize,
    pub console: Option<i64>,
    pub files: Vec<String>,
    pub programs: Vec<String>,
}

pub(super) fn is_bach_s(name: &str) -> bool {
    let kept_until_logout = format!("bach-wm-{SOCKET}.default");
    (name.starts_with("wayland-") || name.starts_with("bach-")) && name != kept_until_logout
}

pub fn leftovers(left: &Left) -> Vec<String> {
    let mut problems = Vec::new();
    if !left.lit.is_empty() {
        problems.push(format!(
            "after bach ended, {} stayed lit",
            left.lit.join(", ")
        ));
    }
    if left.owners > 0 {
        problems.push(format!(
            "after bach ended, {} programs still held the graphics card",
            left.owners
        ));
    }
    if left.console.is_some_and(|mode| mode != TEXT) {
        problems.push("after bach ended, the console was not back in text mode".to_string());
    }
    if !left.files.is_empty() {
        problems.push(format!(
            "bach left its sockets behind: {}",
            left.files.join(", ")
        ));
    }
    if !left.programs.is_empty() {
        problems.push(format!(
            "after bach ended, parts of it still ran: {}",
            left.programs.join(", ")
        ));
    }
    problems
}

pub fn holders(clients: &str) -> usize {
    clients
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .count()
}

pub(super) fn left_now() -> Result<Left, String> {
    let (lit, owners) = if cards()?.is_empty() {
        (Vec::new(), 0)
    } else {
        (
            lit(&parse_state(&read_state()?))?,
            holders(&read_debug("clients")?),
        )
    };
    let mut files = Vec::new();
    for entry in fs::read_dir(RUNTIME).map_err(|e| format!("cannot list {RUNTIME}: {e}"))? {
        let name = entry
            .map_err(|e| format!("cannot list {RUNTIME}: {e}"))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if is_bach_s(&name) {
            files.push(name);
        }
    }
    files.sort();
    let console = if std::env::var_os(IN_MEMORY).is_some() {
        None
    } else {
        Some(console()?)
    };
    Ok(Left {
        lit,
        owners,
        console,
        files,
        programs: managed::parts_that_run()?,
    })
}

pub(super) fn left_behind() -> Vec<String> {
    left(|left| left)
}

pub(super) fn left_by_a_crash() -> Vec<String> {
    left(|left| Left {
        lit: Vec::new(),
        ..left
    })
}

pub(super) fn left(of_which: impl Fn(Left) -> Left) -> Vec<String> {
    let started = Instant::now();
    loop {
        let found = match left_now() {
            Ok(left) => leftovers(&of_which(left)),
            Err(problem) => vec![problem],
        };
        if found.is_empty() || started.elapsed() >= LET_GO_WITHIN {
            return found;
        }
        sleep(POLL);
    }
}

pub fn piled_up(held: &[(String, usize)], screens: &str, now: usize) -> Option<usize> {
    held.iter()
        .find(|(known, _)| known == screens)
        .and_then(|(_, before)| now.checked_sub(*before))
        .filter(|more| *more > 0)
}

pub(super) fn nothing_piles_up(
    held: &mut Vec<(String, usize)>,
    sockets: &mut [bool],
    step: &Step,
) -> Result<(), String> {
    for (index, plugged) in step.changes {
        if let Some(socket) = sockets.get_mut(*index) {
            *socket = *plugged;
        }
    }
    if step.moves.contains(&Move::CardGone) || step.moves.contains(&Move::CardBack) {
        held.clear();
    }
    let Some(lit) = step.lit else {
        return Ok(());
    };
    let screens = format!("{lit:?} lit of {sockets:?}");
    let started = Instant::now();
    loop {
        let now = blobs()?;
        match piled_up(held, &screens, now) {
            None => {
                match held.iter_mut().find(|(known, _)| *known == screens) {
                    Some((_, before)) => *before = now,
                    None => held.push((screens, now)),
                }
                return Ok(());
            }
            Some(more) if started.elapsed() >= BLOBS_SETTLE => {
                return Err(format!(
                    "when {}: the graphics card holds {now} blobs, {more} more than when the same screens were lit before: {MODES_LEFT}",
                    step.what
                ));
            }
            Some(_) => sleep(POLL),
        }
    }
}
