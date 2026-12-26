use std::str::Bytes;

use super::machine::Machine;

const PROPERTIES: &str = "--property=Id,LoadState,ActiveState,UnitFileState";
const UNSAID: &str = "`systemctl show` did not say it";
const RESTS: [&str; 2] = ["inactive", "failed"];
const CANNOT_START: [&str; 2] = ["not-found", "masked"];
const SYSTEMD: &str = "org.freedesktop.systemd1";
const OF_A_SERVICE: &str = "org.freedesktop.systemd1.Service";
const UNIT_AT: &str = "/org/freedesktop/systemd1/unit/";

pub struct Unit {
    told: String,
}

pub struct Started {
    pub program: String,
    pub words: Vec<String>,
}

pub fn asked(machine: &Machine, names: &[String]) -> Result<Vec<Unit>, String> {
    if machine.program("systemctl").is_none() {
        return Err("there is no systemd here".to_string());
    }
    let mut words = vec!["show", "--no-pager", PROPERTIES];
    words.extend(names.iter().map(String::as_str));
    let (code, told) = machine.runs_to_its_end("systemctl", &words)?;
    let units = told.split("\n\n").filter(|unit| !unit.trim().is_empty());
    let units: Vec<Unit> = units
        .map(|told| Unit {
            told: told.to_string(),
        })
        .collect();
    let whole = code == Some(0) && units.len() == names.len();
    whole.then_some(units).ok_or_else(|| UNSAID.to_string())
}

fn on_the_bus(id: &str) -> String {
    let letters = id.bytes().enumerate().map(|(at, letter)| {
        if letter.is_ascii_alphabetic() || (at > 0 && letter.is_ascii_digit()) {
            char::from(letter).to_string()
        } else {
            format!("_{letter:02x}")
        }
    });
    letters.collect()
}

fn unescaped(bytes: &mut Bytes) -> Option<u8> {
    Some(match bytes.next()? {
        b'a' => 7,
        b'b' => 8,
        b't' => b'\t',
        b'n' => b'\n',
        b'v' => 11,
        b'f' => 12,
        b'r' => b'\r',
        first @ b'0'..=b'7' => {
            let digits = [first, bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 8).ok()?
        }
        itself => itself,
    })
}

struct Answer<'a>(&'a str);

impl Answer<'_> {
    fn number(&mut self) -> Option<usize> {
        let (number, rest) = self.0.trim_start().split_once(' ')?;
        self.0 = rest;
        number.parse().ok()
    }

    fn text(&mut self) -> Option<String> {
        let inside = self.0.trim_start().strip_prefix('"')?;
        let mut bytes = inside.bytes();
        let mut text = Vec::new();
        loop {
            match bytes.next()? {
                b'"' => break,
                b'\\' => text.push(unescaped(&mut bytes)?),
                byte => text.push(byte),
            }
        }
        self.0 = inside.get(inside.len() - bytes.len()..)?;
        Some(String::from_utf8_lossy(&text).into_owned())
    }

    fn command(&mut self) -> Option<Started> {
        self.number().filter(|commands| *commands == 1)?;
        let program = self.text()?;
        let count = self.number()?;
        let words = (0..count).map(|_| self.text());
        Some(Started {
            program,
            words: words.collect::<Option<_>>()?,
        })
    }
}

impl Unit {
    fn says(&self, name: &str) -> Result<&str, String> {
        let mut lines = self.told.lines();
        let said = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
        let said = said.map(str::trim).filter(|said| !said.is_empty());
        said.ok_or_else(|| format!("`systemctl show` did not say its {name}"))
    }

    pub fn id(&self) -> Result<&str, String> {
        self.says("Id")
    }

    pub fn is_there(&self) -> Result<bool, String> {
        let state = self.says("LoadState")?;
        if self.runs()? {
            return Ok(true);
        }
        match state {
            "loaded" => Ok(true),
            state if CANNOT_START.contains(&state) => Ok(false),
            state => Err(format!("systemd says `{state}` of its file")),
        }
    }

    pub fn runs(&self) -> Result<bool, String> {
        Ok(!RESTS.contains(&self.says("ActiveState")?))
    }

    pub fn is_enabled(&self) -> Result<bool, String> {
        Ok(self.says("UnitFileState")?.starts_with("enabled"))
    }

    pub fn starts(&self, machine: &Machine) -> Result<Started, String> {
        let unit = format!("{UNIT_AT}{}", on_the_bus(self.id()?));
        let asked = ["get-property", SYSTEMD, &unit, OF_A_SERVICE, "ExecStart"];
        let (code, told) = machine.runs_to_its_end("busctl", &asked)?;
        let told = told.split_once(' ').filter(|_| code == Some(0));
        let started = told.and_then(|(_, command)| Answer(command).command());
        started.ok_or_else(|| "`busctl` did not name the one program it starts".to_string())
    }
}
