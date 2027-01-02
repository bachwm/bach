use super::*;

pub(super) const BLOBS_HELD: &str = "import errno, fcntl, os, struct, sys\ncard = os.open(sys.argv[1], os.O_RDWR | os.O_CLOEXEC)\nheld = 0\nfor blob in range(1, 4097):\n    try:\n        fcntl.ioctl(card, 0xC01064AC, struct.pack('IIQ', blob, 0, 0))\n        held += 1\n    except OSError as error:\n        if error.errno != errno.ENOENT:\n            raise\nprint(held)";
pub(super) const DEVICES: &str = "/dev/dri";
pub(super) const CLASS: &str = "/sys/class/drm";
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DrmState {
    pub crtcs: Vec<(String, bool)>,
    pub connectors: Vec<(String, Option<String>)>,
}

pub(super) enum Section {
    Crtc,
    Connector,
    Other,
}

pub fn parse_state(text: &str) -> DrmState {
    let mut state = DrmState::default();
    let mut section = Section::Other;
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            let name = line
                .split_once("]: ")
                .map(|(_, name)| name.trim().to_string());
            section = match name {
                Some(name) if line.starts_with("crtc[") => {
                    state.crtcs.push((name, false));
                    Section::Crtc
                }
                Some(name) if line.starts_with("connector[") => {
                    state.connectors.push((name, None));
                    Section::Connector
                }
                _ => Section::Other,
            };
            continue;
        }
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        match section {
            Section::Crtc if key == "active" => {
                if let Some(crtc) = state.crtcs.last_mut() {
                    crtc.1 = value == "1";
                }
            }
            Section::Connector if key == "crtc" => {
                if let Some(connector) = state.connectors.last_mut() {
                    connector.1 = (value != "(null)").then(|| value.to_string());
                }
            }
            _ => {}
        }
    }
    state
}

pub fn lit(state: &DrmState) -> Result<Vec<String>, String> {
    let mut used: Vec<&str> = Vec::new();
    let mut names = Vec::new();
    for (connector, crtc) in &state.connectors {
        let Some(crtc) = crtc else {
            continue;
        };
        if used.contains(&crtc.as_str()) {
            return Err(format!("{crtc} drives more than one connector"));
        }
        let active = state
            .crtcs
            .iter()
            .any(|(name, active)| name == crtc && *active);
        if !active {
            return Err(format!(
                "{connector} is routed to {crtc}, which is not running"
            ));
        }
        used.push(crtc);
        names.push(connector.clone());
    }
    names.sort();
    Ok(names)
}

pub fn verdict(lit: &[String], plugged: &[String], crtcs: usize) -> Result<(), String> {
    if let Some(stray) = lit.iter().find(|name| !plugged.contains(name)) {
        return Err(format!("{stray} is lit but not plugged in"));
    }
    let wanted = plugged.len().min(crtcs);
    if lit.len() == wanted {
        Ok(())
    } else {
        Err(format!("only {} of {wanted} screens were lit", lit.len()))
    }
}

pub fn on_card(state: &DrmState, indexes: &[usize]) -> Result<Vec<String>, String> {
    let mut names = indexes
        .iter()
        .map(|index| {
            state
                .connectors
                .get(*index)
                .map(|(name, _)| name.clone())
                .ok_or_else(|| format!("the card has no connector {index}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    names.sort();
    Ok(names)
}

pub fn shows(state: &DrmState, wanted: &[String]) -> Result<(), String> {
    let shown = lit(state)?;
    if shown != wanted {
        return Err(format!("lit: {shown:?}, wanted: {wanted:?}"));
    }
    let running = state.crtcs.iter().filter(|(_, active)| *active).count();
    if running == wanted.len() {
        Ok(())
    } else {
        Err(format!(
            "{running} CRTCs are running for {} lit screens",
            wanted.len()
        ))
    }
}

pub(super) fn plug(changes: &[(usize, bool)]) -> Result<(), String> {
    changes.iter().try_for_each(|(index, plugged)| {
        write(
            &connector(*index).join("status"),
            if *plugged { "1" } else { "2" },
        )
    })
}

pub(super) fn blobs() -> Result<usize, String> {
    let card = cards()?
        .into_iter()
        .find(|name| !name.contains('-'))
        .ok_or("there is no graphics card whose blobs could be counted")?;
    let told = Command::new("python3")
        .args(["-c", BLOBS_HELD])
        .arg(Path::new(DEVICES).join(card))
        .output()
        .map_err(|e| format!("cannot start python3: {e}"))?;
    counted(
        told.status.success(),
        &String::from_utf8_lossy(&told.stdout),
        &String::from_utf8_lossy(&told.stderr),
    )
}

pub fn counted(finished: bool, printed: &str, complained: &str) -> Result<usize, String> {
    let uncounted = || {
        format!(
            "the blobs of the graphics card cannot be counted: {}",
            complained.trim().lines().last().unwrap_or_default()
        )
    };
    if !finished {
        return Err(uncounted());
    }
    printed.trim().parse().map_err(|_| uncounted())
}

pub(super) fn no_more_blobs(before: usize, when: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let now = blobs()?;
        match now.checked_sub(before).filter(|more| *more > 0) {
            None => return Ok(()),
            Some(more) if started.elapsed() >= BLOBS_SETTLE => {
                return Err(format!(
                    "when {when}: the graphics card holds {now} blobs, {more} more than before: {MODES_LEFT}"
                ));
            }
            Some(_) => sleep(POLL),
        }
    }
}

pub fn modes_running(state: &str) -> Vec<String> {
    let mut modes = Vec::new();
    let (mut crtc, mut active) = (false, false);
    for line in state.lines() {
        if !line.starts_with(char::is_whitespace) {
            crtc = line.starts_with("crtc[");
            active = false;
            continue;
        }
        let line = line.trim();
        if crtc && line == "active=1" {
            active = true;
        } else if crtc
            && active
            && let Some(rest) = line.strip_prefix("mode: \"")
            && let Some((name, _)) = rest.split_once('"')
        {
            modes.push(name.to_string());
        }
    }
    modes
}

pub(super) fn screens(crtcs: usize) -> Result<(), String> {
    a_card(Path::new(DEVICE), crtcs, &PLUGGED)
}

pub(super) fn a_card(device: &Path, crtcs: usize, plugged: &[bool]) -> Result<(), String> {
    make(device)?;
    for index in 0..crtcs {
        let crtc = device.join(format!("crtcs/crtc{index}"));
        let plane = device.join(format!("planes/plane{index}"));
        make(&crtc)?;
        make(&plane)?;
        write(&plane.join("type"), "1")?;
        link(
            &crtc,
            &plane.join("possible_crtcs").join(format!("crtc{index}")),
        )?;
    }
    for (index, plugged) in plugged.iter().enumerate() {
        let encoder = device.join(format!("encoders/encoder{index}"));
        make(&encoder)?;
        for crtc in 0..crtcs {
            link(
                &device.join(format!("crtcs/crtc{crtc}")),
                &encoder.join("possible_crtcs").join(format!("crtc{crtc}")),
            )?;
        }
        let connector = device.join(format!("connectors/connector{index}"));
        make(&connector)?;
        link(
            &encoder,
            &connector
                .join("possible_encoders")
                .join(format!("encoder{index}")),
        )?;
        write(&connector.join("status"), if *plugged { "1" } else { "2" })?;
    }
    write(&device.join("enabled"), "1")
}

pub(super) fn connector(index: usize) -> PathBuf {
    PathBuf::from(DEVICE).join(format!("connectors/connector{index}"))
}

pub(super) fn cards() -> Result<Vec<String>, String> {
    let listing = fs::read_dir(CLASS).map_err(|e| format!("cannot list {CLASS}: {e}"))?;
    let mut cards = Vec::new();
    for entry in listing {
        let name = entry
            .map_err(|e| format!("cannot list {CLASS}: {e}"))?
            .file_name()
            .into_string()
            .map_err(|name| format!("{CLASS} holds an unreadable name {name:?}"))?;
        if name.starts_with("card") {
            cards.push(name);
        }
    }
    Ok(cards)
}

pub(super) fn connected() -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for card in cards()? {
        let Some((_, name)) = card.split_once('-') else {
            continue;
        };
        let status = Path::new(CLASS).join(&card).join("status");
        write(&status, "detect")?;
        let now = fs::read_to_string(&status)
            .map_err(|e| format!("cannot read {}: {e}", status.display()))?;
        if now.trim() == "connected" {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

pub(super) fn read_state() -> Result<String, String> {
    read_debug("state")
}

pub(super) fn read_debug(name: &str) -> Result<String, String> {
    let dri = Path::new(DEBUGFS).join("dri");
    let entries = fs::read_dir(&dri).map_err(|e| format!("cannot list {}: {e}", dri.display()))?;
    for entry in entries.flatten() {
        if let Ok(text) = fs::read_to_string(entry.path().join(name)) {
            return Ok(text);
        }
    }
    Err(format!("no DRM device under {}", dri.display()))
}
