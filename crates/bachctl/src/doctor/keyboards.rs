use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::Finding;
use super::machine::Machine;

const LETTERS: u64 = 0xFFFF_FFFE;
const SHOWN: usize = 3;
const MAY_READ: &str = "whether programs of yours may read the keyboards";

struct Kind {
    folder: &'static str,
    named: &'static str,
    of_the_device: fn(&Machine, &str) -> Result<Vec<PathBuf>, String>,
    fix: &'static str,
}

const KINDS: [Kind; 2] = [
    Kind {
        folder: "/dev/input",
        named: "event",
        of_the_device: |_, name| {
            Ok(vec![PathBuf::from(format!(
                "/sys/class/input/{name}/device"
            ))])
        },
        fix: "usually because your account is in the group `input`: sudo gpasswd -d $USER input, then log out and in again",
    },
    Kind {
        folder: "/dev",
        named: "hidraw",
        of_the_device: |machine, name| {
            let inputs = format!("/sys/class/hidraw/{name}/device/input");
            machine.lists(Path::new(&inputs))
        },
        fix: "take out the udev rule that opens it to you, often one for a program that sets up keyboards (grep -r hidraw /etc/udev/rules.d)",
    },
];

fn has_letters(machine: &Machine, device: &Path) -> Result<bool, String> {
    let file = device.join("capabilities/key");
    let told = machine.read(&file)?.unwrap_or_default();
    let told = String::from_utf8_lossy(&told);
    let lowest = told.split_whitespace().last();
    let keys = lowest.and_then(|keys| u64::from_str_radix(keys, 16).ok());
    let keys = keys.ok_or_else(|| format!("{} does not say its keys", file.display()))?;
    Ok(keys & LETTERS == LETTERS)
}

fn called(machine: &Machine, device: &Path) -> String {
    let name = machine.text(&device.join("name")).unwrap_or_default();
    match name.trim() {
        "" => "a keyboard without a name".to_string(),
        name => name.to_string(),
    }
}

impl Kind {
    fn keyboard(&self, machine: &Machine, name: &str) -> Result<Option<String>, String> {
        let mut unread = None;
        for device in (self.of_the_device)(machine, name)? {
            match has_letters(machine, &device) {
                Ok(true) => return Ok(Some(called(machine, &device))),
                Ok(false) => {}
                Err(why) => unread = Some(why),
            }
        }
        unread.map_or(Ok(None), Err)
    }

    fn look(&self, machine: &Machine, unclear: &mut Vec<String>) -> Vec<(String, PathBuf)> {
        let files = machine.lists(Path::new(self.folder));
        let files = files.unwrap_or_else(|why| {
            unclear.push(why);
            Vec::new()
        });
        let mut found = Vec::new();
        for file in files {
            let name = file.file_name().and_then(|name| name.to_str());
            let name = name.filter(|name| name.starts_with(self.named));
            let Some(name) = name.filter(|_| machine.may_read(&file)) else {
                continue;
            };
            match self.keyboard(machine, name) {
                Ok(Some(keyboard)) => found.push((keyboard, file)),
                Ok(None) => {}
                Err(why) => unclear.push(why),
            }
        }
        found
    }

    fn warning(&self, found: &[(String, PathBuf)]) -> Option<Finding> {
        let (_, file) = found.first()?;
        let names: BTreeSet<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        let more = match names.len().saturating_sub(SHOWN) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        let names: Vec<&str> = names.into_iter().take(SHOWN).collect();
        let finding = Finding::warning(format!(
            "every program you run can read what is typed on {}{more}, also your password at the lock, because your account may read {}",
            names.join(", "),
            file.display()
        ));
        Some(finding.fixed_by(self.fix))
    }
}

pub fn that_can_be_read(machine: &Machine) -> Vec<Finding> {
    let mut unclear = Vec::new();
    let mut findings: Vec<Finding> = KINDS
        .iter()
        .filter_map(|kind| kind.warning(&kind.look(machine, &mut unclear)))
        .collect();
    let unclear = unclear.first();
    findings.extend(unclear.map(|why| Finding::not_checked(format!("{MAY_READ}: {why}"))));
    findings
}
