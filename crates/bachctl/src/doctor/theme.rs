use std::path::{Path, PathBuf};

use super::Finding;
use super::machine::{Machine, last_part};
use super::settings::Files;

const INTERFACE: &str = "org.gnome.desktop.interface";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const BUILT_IN: [&str; 5] = [
    "Adwaita",
    "Adwaita-dark",
    "HighContrast",
    "HighContrastInverse",
    "Default",
];
const WINDOW_COLOR: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Dark,
    Light,
}

impl Look {
    fn word(self) -> &'static str {
        match self {
            Look::Dark => "dark",
            Look::Light => "light",
        }
    }
}

fn setting(machine: &Machine, key: &str) -> Result<String, String> {
    let told = machine.asks("gsettings", &["get", INTERFACE, key])?;
    Ok(told.trim().trim_matches('\'').to_string())
}

fn folders(machine: &Machine, dotted: &str, name: &str) -> Vec<PathBuf> {
    let mut folders = vec![machine.home().join(dotted)];
    folders.extend(
        machine
            .data_folders()
            .iter()
            .map(|folder| folder.join(name)),
    );
    folders
}

fn has_part(machine: &Machine, folders: &[PathBuf], theme: &str, part: &str) -> bool {
    folders
        .iter()
        .any(|folder| machine.is_there(&folder.join(theme).join(part)))
}

fn gtk_theme_there(machine: &Machine, theme: &str) -> bool {
    BUILT_IN.contains(&theme)
        || has_part(
            machine,
            &folders(machine, ".themes", "themes"),
            theme,
            "gtk-3.0",
        )
}

fn icons_there(machine: &Machine, theme: &str, part: &str) -> bool {
    has_part(machine, &folders(machine, ".icons", "icons"), theme, part)
}

pub fn value_in(text: &str, section: &str, name: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(begun) = line.strip_prefix('[') {
            inside = begun.strip_suffix(']') == Some(section);
        } else if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == name
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

fn gtk_prefers_dark(machine: &Machine) -> bool {
    let path = machine.config_home().join("gtk-3.0/settings.ini");
    machine
        .text(&path)
        .and_then(|text| value_in(&text, "Settings", "gtk-application-prefer-dark-theme"))
        .is_some_and(|value| ["1", "true"].contains(&value.to_ascii_lowercase().as_str()))
}

fn gtk(machine: &Machine, wanted: Option<Look>) -> Finding {
    let theme = match setting(machine, "gtk-theme") {
        Ok(theme) => theme,
        Err(why) => return Finding::not_checked(format!("the GTK theme: {why}")),
    };
    if !gtk_theme_there(machine, &theme) {
        let package = if theme.starts_with("adw-gtk3") {
            " (on Arch it is in the package adw-gtk-theme)"
        } else {
            ""
        };
        return Finding::warning(format!("the GTK theme `{theme}` is not installed")).fixed_by(
            format!(
                "install it{package}, or choose another: gsettings set {INTERFACE} gtk-theme NAME"
            ),
        );
    }
    let is_dark = theme.to_ascii_lowercase().ends_with("dark");
    let dark = format!("{theme}-dark");
    let light = theme.get(..theme.len().saturating_sub("-dark".len()));
    let other = match wanted {
        Some(Look::Dark) if !is_dark && !gtk_prefers_dark(machine) => Some(dark.as_str()),
        Some(Look::Light) if is_dark => light,
        _ => None,
    }
    .filter(|other| gtk_theme_there(machine, other));
    match other {
        Some(other) => Finding::warning(format!(
            "you want {}, but the GTK theme `{theme}` is the {} one, so GTK 3 apps look different from the rest",
            if is_dark { "light" } else { "dark" },
            if is_dark { "dark" } else { "light" },
        ))
        .fixed_by(format!("gsettings set {INTERFACE} gtk-theme '{other}'")),
        None => Finding::fine(format!("the GTK theme `{theme}` is installed and fits")).in_short(format!("GTK {theme}")),
    }
}

fn portal(machine: &Machine, scheme: &str) -> Finding {
    let asked = machine.runs_to_its_end(
        "busctl",
        &[
            "--user",
            "--auto-start=no",
            "--timeout=2",
            "call",
            PORTAL,
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "Read",
            "ss",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    );
    let told = match &asked {
        Ok((Some(0), said)) => {
            let number = said.split_whitespace().last();
            let number = number.and_then(|number| number.parse::<u32>().ok());
            number.ok_or("bachctl cannot read what the portal said")
        }
        Ok(_) => Err("the portal did not say, perhaps because it does not run now"),
        Err(why) => Err(why.as_str()),
    };
    let wanted = match scheme {
        "prefer-dark" => 1,
        "prefer-light" => 2,
        _ => 0,
    };
    match told {
        Err(why) => Finding::not_checked(format!(
            "what apps such as Chrome hear about dark or light: {why}"
        )),
        Ok(told) if told == wanted => {
            Finding::fine("apps that ask the portal hear the same, dark or light")
                .in_short("the portal agrees")
        }
        Ok(told) => {
            let hears = match told {
                1 => "dark",
                2 => "light",
                _ => "no wish",
            };
            Finding::warning(format!(
                "your setting is `{scheme}`, but apps that ask the portal, such as Chrome, hear {hears}"
            ))
            .fixed_by("systemctl --user stop '*xdg-desktop-portal*.service'; they start again when an app asks")
        }
    }
}

pub fn is_dark(color: &str) -> Option<bool> {
    let digits = color.trim().strip_prefix('#')?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [_, red, green, blue] = value.to_be_bytes().map(u32::from);
    let light = red
        .saturating_mul(299)
        .saturating_add(green.saturating_mul(587))
        .saturating_add(blue.saturating_mul(114));
    Some(light < 128_000)
}

fn qt_look(machine: &Machine, file: &Path) -> Option<Look> {
    let text = machine.text(file)?;
    if value_in(&text, "Appearance", "custom_palette")? != "true" {
        return None;
    }
    let scheme = value_in(&text, "Appearance", "color_scheme_path")?;
    let colors = machine.text(Path::new(&scheme))?;
    let colors = value_in(&colors, "ColorScheme", "active_colors")?;
    let dark = is_dark(colors.split(',').nth(WINDOW_COLOR)?)?;
    Some(if dark { Look::Dark } else { Look::Light })
}

fn qt(machine: &Machine, wanted: Option<Look>) -> Vec<Finding> {
    let platform = machine.word("QT_QPA_PLATFORMTHEME").unwrap_or("gtk3");
    let tools: Vec<&str> = ["qt5ct", "qt6ct"]
        .into_iter()
        .filter(|name| platform.split([';', ':']).any(|one| one == *name))
        .collect();
    if tools.is_empty() {
        return vec![Finding::fine(format!("Qt apps follow `{platform}`")).in_short("Qt")];
    }
    let there: Vec<&str> = ["qt5ct", "qt6ct"]
        .into_iter()
        .filter(|name| tools.contains(name) || *name == "qt6ct")
        .filter(|name| machine.program(name).is_some())
        .collect();
    if there.is_empty() {
        return vec![
            Finding::warning(format!(
                "Qt apps are told to follow {}, which is not installed",
                tools.join(" and ")
            ))
            .fixed_by("install it, or take QT_QPA_PLATFORMTHEME out"),
        ];
    }
    let Some(wanted) = wanted else {
        return vec![
            Finding::fine(format!("Qt apps follow {}", there.join(" and "))).in_short("Qt"),
        ];
    };
    there
        .into_iter()
        .map(|name| {
            let file = machine.config_home().join(format!("{name}/{name}.conf"));
            match qt_look(machine, &file) {
                None => Finding::not_checked(format!(
                    "whether {name} is dark or light: it names no colours of its own"
                )),
                Some(look) if look == wanted => {
                    Finding::fine(format!("{name} is {} like the rest", look.word())).in_short(name)
                }
                Some(look) => Finding::warning(format!(
                    "you want {}, but the colours of {name} are {}, so Qt apps look different from the rest",
                    wanted.word(),
                    look.word()
                ))
                .fixed_by(format!("start {name} and choose a {} colour scheme", wanted.word())),
            }
        })
        .collect()
}

fn named_theme(machine: &Machine, what: &str, theme: &str, part: &str, key: &str) -> Finding {
    if theme == "default" || icons_there(machine, theme, part) {
        Finding::fine(format!("the {what} theme `{theme}` is installed"))
            .in_short(format!("{what} {theme}"))
    } else {
        Finding::warning(format!("the {what} theme `{theme}` is not installed")).fixed_by(format!(
            "install it, or choose another: gsettings set {INTERFACE} {key} NAME"
        ))
    }
}

fn cursors(machine: &Machine, chosen: Option<&str>) -> Vec<Finding> {
    if machine.word("XCURSOR_PATH").is_some() {
        return vec![Finding::not_checked(
            "the cursor theme: XCURSOR_PATH names folders of its own",
        )];
    }
    let mut findings: Vec<Finding> = chosen
        .map(|theme| named_theme(machine, "cursor", theme, "cursors", "cursor-theme"))
        .into_iter()
        .collect();
    let of_bach = machine.word("XCURSOR_THEME");
    if let Some(theme) = of_bach.filter(|theme| !icons_there(machine, theme, "cursors")) {
        findings.push(
            Finding::warning(format!(
                "XCURSOR_THEME names the cursor theme `{theme}`, which is not installed"
            ))
            .fixed_by("install it, or name another one where XCURSOR_THEME is set"),
        );
    } else if let (Some(theme), Some(chosen)) = (of_bach, chosen)
        && theme != chosen
    {
        findings.push(
            Finding::warning(format!(
                "Bach's pointer uses the cursor theme `{theme}` and apps use `{chosen}`"
            ))
            .fixed_by(format!("gsettings set {INTERFACE} cursor-theme '{theme}'")),
        );
    }
    findings
}

fn set_again_at_each_start(files: &Files, finding: Finding) -> Finding {
    let commands = files.started_with_bach();
    let again = commands
        .iter()
        .find_map(|command| match command.as_slice() {
            [program, set, interface, key, _]
                if last_part(program) == "gsettings" && set == "set" && interface == INTERFACE =>
            {
                let changes = format!("gsettings set {INTERFACE} {key} ");
                finding.fix.as_ref()?.contains(&changes).then_some(key)
            }
            _ => None,
        });
    match again {
        Some(key) => {
            let line = format!(
                "wm.kdl sets `{key}` anew at each start, so change it in that `autostart` line too"
            );
            finding.with(vec![line])
        }
        None => finding,
    }
}

pub fn findings(machine: &Machine, files: &Files) -> Vec<Finding> {
    looked_at(machine)
        .into_iter()
        .map(|finding| set_again_at_each_start(files, finding))
        .collect()
}

fn looked_at(machine: &Machine) -> Vec<Finding> {
    let scheme = match setting(machine, "color-scheme") {
        Ok(scheme) => scheme,
        Err(why) => return vec![Finding::not_checked(format!("the theme: {why}"))],
    };
    let wanted = match scheme.as_str() {
        "prefer-dark" => Some(Look::Dark),
        "prefer-light" => Some(Look::Light),
        _ => None,
    };
    let mut findings = vec![portal(machine, &scheme)];
    findings.push(gtk(machine, wanted));
    findings.extend(qt(machine, wanted));
    findings.push(match setting(machine, "icon-theme") {
        Ok(icons) => named_theme(machine, "icon", &icons, "index.theme", "icon-theme"),
        Err(why) => Finding::not_checked(format!("the icon theme: {why}")),
    });
    let chosen = setting(machine, "cursor-theme");
    if let Err(why) = &chosen {
        findings.push(Finding::not_checked(format!("the cursor theme: {why}")));
    }
    let chosen = chosen.ok();
    findings.extend(cursors(machine, chosen.as_deref()));
    findings
}
