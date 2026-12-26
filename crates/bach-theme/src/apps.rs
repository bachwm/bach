use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use bach_theme::{Colour, Followed, Part, Shade};

const SCHEMA: &str = "org.gnome.desktop.interface";
const GTK3: &str = "adw-gtk3";
const ACCENTS: [(&str, Colour); 9] = [
    ("blue", [0x35, 0x84, 0xe4]),
    ("teal", [0x21, 0x90, 0xa4]),
    ("green", [0x3a, 0x94, 0x4a]),
    ("yellow", [0xc8, 0x88, 0x00]),
    ("orange", [0xed, 0x5b, 0x00]),
    ("red", [0xe6, 0x2d, 0x42]),
    ("pink", [0xd5, 0x61, 0x99]),
    ("purple", [0x91, 0x41, 0xac]),
    ("slate", [0x6f, 0x83, 0x96]),
];

pub fn told(followed: &Followed, say: impl Fn(&str)) {
    let dark = followed.mode_of(Part::Apps) == Shade::Dark;
    let (scheme, gtk3) = match dark {
        true => ("prefer-dark", "adw-gtk3-dark"),
        false => ("prefer-light", GTK3),
    };
    set("color-scheme", scheme, &say);
    set(
        "accent-color",
        nearest(followed.colours_of(Part::Apps).accent),
        &say,
    );
    if installed(gtk3) {
        set("gtk-theme", gtk3, &say);
    } else {
        say(&format!(
            "the theme {gtk3} for GTK 3 is not installed, so older apps keep the look they have"
        ));
    }
}

fn set(key: &str, value: &str, say: &impl Fn(&str)) {
    let done = Command::new("gsettings")
        .args(["set", SCHEMA, key, value])
        .stdin(Stdio::null())
        .status();
    match done {
        Ok(status) if status.success() => {}
        Ok(status) => say(&format!("gsettings did not set {key} to {value}: {status}")),
        Err(error) => say(&format!("cannot start gsettings: {error}")),
    }
}

fn nearest(accent: Colour) -> &'static str {
    let far = |named: Colour| -> u32 {
        let parts = accent.into_iter().zip(named);
        parts
            .map(|(one, other)| u32::from(one.abs_diff(other)).pow(2))
            .sum()
    };
    let nearest = ACCENTS.into_iter().min_by_key(|(_, colour)| far(*colour));
    nearest.map_or("blue", |(name, _)| name)
}

fn installed(theme: &str) -> bool {
    let home = env::var_os("HOME").map(PathBuf::from);
    let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.filter(|data| data.is_absolute());
    let data = data.or_else(|| Some(home.as_ref()?.join(".local/share")));
    let own = [
        home.map(|home| home.join(".themes")),
        data.map(|data| data.join("themes")),
    ];
    let shared = env::var_os("XDG_DATA_DIRS")
        .filter(|folders| !folders.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let shared: Vec<PathBuf> = env::split_paths(&shared)
        .map(|folder| folder.join("themes"))
        .collect();
    own.into_iter()
        .flatten()
        .chain(shared)
        .any(|themes| Path::is_dir(&themes.join(theme).join("gtk-3.0")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accent_becomes_the_nearest_that_apps_know() {
        for (accent, name) in [
            ([0x33, 0xcc, 0xff], "blue"),
            ([0x2f, 0xb9, 0xee], "blue"),
            ([0xff, 0x88, 0x00], "orange"),
            ([0xff, 0x00, 0x33], "red"),
            ([0x80, 0x80, 0x80], "slate"),
        ] {
            assert_eq!(nearest(accent), name);
        }
    }
}
