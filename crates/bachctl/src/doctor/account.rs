use super::lock::{Lack, SERVICE};
use super::machine::Machine;
use super::pam;

const OF_THIS_COMPUTER: [&str; 4] = [
    "pam_unix.so",
    "pam_faillock.so",
    "pam_deny.so",
    "pam_permit.so",
];
const NEVER_SAY_YES: [&str; 4] = [
    "pam_env.so",
    "pam_faildelay.so",
    "pam_warn.so",
    "pam_echo.so",
];

fn asks_another(machine: &Machine) -> Result<Option<String>, String> {
    pam::first_rule(machine, SERVICE, |rule| {
        let module = rule.module;
        let known = OF_THIS_COMPUTER.contains(&module) || NEVER_SAY_YES.contains(&module);
        (!rule.is_optional && !known)
            .then(|| format!("{} also asks `{module}`", rule.file.display()))
    })
}

pub fn lack_of(machine: &Machine) -> Result<Option<Lack>, String> {
    let told = machine.asks("passwd", &["-S"])?;
    let words: Vec<&str> = told.split_whitespace().collect();
    let [_, state, since @ ..] = words.as_slice() else {
        return Err("`passwd -S` did not say it".to_string());
    };
    if *state == "NP" {
        return Ok(Some(Lack {
            what: "your account has no password, and Bach takes no empty one".to_string(),
            fix: "give it one: passwd".to_string(),
        }));
    }
    let (what, but, fix) = if since.is_empty() {
        if machine.account()?.is_some() {
            return Err(
                "this computer has the account, but `passwd -S` does not say how its password stands"
                    .to_string(),
            );
        }
        (
            "this computer keeps no password of your account, as with a company's login"
                .to_string(),
            format!(", and {SERVICE} in /etc/pam.d asks for no other"),
            "add the line of that login to /etc/pam.d/bach-lock, as /etc/pam.d/login has it",
        )
    } else if state.starts_with('L') {
        (
            format!("the password of your account is switched off (`passwd -S` says {state})"),
            String::new(),
            "give it a new one: sudo passwd $USER",
        )
    } else {
        return Ok(None);
    };
    match asks_another(machine) {
        Ok(None) => Ok(Some(Lack {
            what: format!("{what}{but}"),
            fix: fix.to_string(),
        })),
        Ok(Some(another)) => Err(format!(
            "{what}, but {another}, and bachctl cannot tell what that says"
        )),
        Err(why) => Err(format!("{what}, but {why}")),
    }
}
