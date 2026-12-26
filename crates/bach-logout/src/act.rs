use std::process::{Command, Stdio};

use serde_json::Value;

const NAMED_MOST: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Lock,
    LogOut,
    Sleep,
    Restart,
    ShutDown,
}

impl Act {
    pub const ALL: [Self; 5] = [
        Self::Lock,
        Self::LogOut,
        Self::Sleep,
        Self::Restart,
        Self::ShutDown,
    ];

    pub fn key(self) -> char {
        match self {
            Self::Lock => 'k',
            Self::LogOut => 'l',
            Self::Sleep => 'u',
            Self::Restart => 'r',
            Self::ShutDown => 's',
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::LogOut => "log-out",
            Self::Sleep => "sleep",
            Self::Restart => "restart",
            Self::ShutDown => "shut-down",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Lock => "lock-hint",
            Self::Sleep => "sleep-hint",
            Self::LogOut | Self::Restart | Self::ShutDown => "asks-hint",
        }
    }

    pub fn ends_everybody(self) -> bool {
        matches!(self, Self::Restart | Self::ShutDown)
    }

    pub fn runs(self) -> Result<(), String> {
        let command: &[&str] = match self {
            Self::Lock => &["bachctl", "lock"],
            Self::LogOut => &["bachctl", "logout"],
            Self::Sleep => &["systemctl", "suspend"],
            Self::Restart => &["systemctl", "reboot"],
            Self::ShutDown => &["systemctl", "poweroff"],
        };
        said(command).map(drop)
    }
}

fn said(command: &[&str]) -> Result<String, String> {
    let (program, words) = command.split_first().ok_or("there is no command")?;
    let ended = Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if ended.status.success() {
        return Ok(String::from_utf8_lossy(&ended.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&ended.stderr);
    let why = why.trim();
    Err(if why.is_empty() {
        format!("{program}: {}", ended.status)
    } else {
        why.to_owned()
    })
}

pub fn others() -> Vec<String> {
    let own = rustix::process::getuid().as_raw();
    said(&["loginctl", "list-sessions", "--json=short"])
        .map(|told| others_in(&told, own))
        .unwrap_or_default()
}

fn others_in(told: &str, own: u32) -> Vec<String> {
    let sessions = serde_json::from_str::<Value>(told).unwrap_or_default();
    let mut names: Vec<String> = Vec::new();
    for session in sessions.as_array().into_iter().flatten() {
        let word = |name: &str| session.get(name).and_then(Value::as_str);
        let is_a_person = word("class").is_none_or(|class| class.starts_with("user"));
        let is_own = session.get("uid").and_then(Value::as_u64) == Some(own.into());
        if let Some(name) = word("user").filter(|_| is_a_person && !is_own)
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    }
    names.truncate(NAMED_MOST);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_other_people_are_somebody_else() {
        let told = r#"[
            {"session":"1","uid":1000,"user":"me","class":"user"},
            {"session":"2","uid":1001,"user":"work","class":"user"},
            {"session":"3","uid":1001,"user":"work","class":"user"},
            {"session":"4","uid":968,"user":"greeter","class":"greeter"},
            {"session":"5","uid":1002,"user":"kid"}]"#;
        assert_eq!(others_in(told, 1000), ["work", "kid"]);
        assert!(others_in("nothing", 1000).is_empty());
    }

    #[test]
    fn a_command_that_fails_says_why() {
        let failed = said(&["sh", "-c", "echo not now >&2; exit 1"]);
        assert_eq!(failed, Err("not now".to_owned()));
        assert!(said(&["bach-there-is-no-such-program"]).is_err());
        assert_eq!(said(&["echo", "fine"]), Ok("fine\n".to_owned()));
    }
}
