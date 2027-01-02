use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use crate::crab::beside;

const WM: &str = "wm.kdl";
const WM_PROGRAM: &str = "bach-wm";
const TEMPLATES: [(&str, &str); 5] = [
    (
        "config.kdl",
        include_str!("../../../share/bach/templates/config.kdl"),
    ),
    (
        "lock.kdl",
        include_str!("../../../share/bach/templates/lock.kdl"),
    ),
    (
        "power.kdl",
        include_str!("../../../share/bach/templates/power.kdl"),
    ),
    (
        "theme.kdl",
        include_str!("../../../share/bach/templates/theme.kdl"),
    ),
    (
        "autoname.kdl",
        include_str!("../../../share/bach/templates/autoname.kdl"),
    ),
];
const HOW: &str = "A setting with /- in front is switched off: take the /- away to switch it on. The files in /usr/share/bach/templates explain every setting.";

pub fn begin() -> Result<String, String> {
    let folder = bach_file::of_settings(|name| std::env::var_os(name))
        .ok_or("neither XDG_CONFIG_HOME nor HOME names a folder")?
        .join("bach");
    let mut text = String::new();
    let told = |name: &str, is_new: bool| {
        let what = if is_new {
            "written"
        } else {
            "is there already and stays as it is"
        };
        format!("{}: {what}\n", folder.join(name).display())
    };
    for (name, template) in TEMPLATES {
        let path = folder.join(name);
        match bach_file::begins(&path, template.as_bytes()) {
            Ok(()) => text.push_str(&told(name, true)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                text.push_str(&told(name, false));
            }
            Err(error) => {
                let shown = path.display();
                return Err(format!("{shown}: cannot be written: {error}\n{text}"));
            }
        }
    }
    let is_new = folder.join(WM).symlink_metadata().is_err();
    if is_new {
        begin_the_windows().map_err(|why| format!("{why}\n{text}"))?;
    }
    text.push_str(&told(WM, is_new));
    Ok(format!("{text}\n{HOW}\n"))
}

fn begin_the_windows() -> Result<(), String> {
    let own = std::env::current_exe().ok();
    let program = beside(own.as_deref(), WM_PROGRAM);
    let told = Command::new(&program)
        .arg("own-settings")
        .output()
        .map_err(|error| format!("{WM}: cannot run {}: {error}", Path::display(&program)))?;
    if told.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&told.stdout).trim_end().to_owned())
}
