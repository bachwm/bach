use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bach_config::MAX_BYTES;
use bach_config::theme::{Choice, PARTS, USUAL, chosen_in, read, read_choice};
use bach_file::{full, told, whole};

pub use bach_config::theme::{
    BUILT_IN, Colour, Colours, Part, SHADES, STEPS, Shade, Theme, between, contrast,
};

pub const LOOKS_EVERY: Duration = Duration::from_secs(1);

pub const BROUGHT: [&str; 9] = [
    USUAL, "glow", "lagoon", "reef", "ember", "gilt", "dusk", "fern", "ivory",
];

const FILE: &str = "theme.kdl";
const BY_HAND: &str = "bach-theme-mode";
const THEMES: &str = "themes";
const WALLPAPER: &str = "desktop/wallpaper.jpg";
const WALLPAPERS: &str = "desktop/wallpapers";
const SHARED: &str = "/usr/share/bach";
const EMPTY: &[u8] = b"version 1\n";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    path: PathBuf,
    bytes: bach_file::Read,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Files {
    choice: Option<Found>,
    theme: Option<Found>,
    by_hand: Option<Shade>,
}

pub struct Followed {
    own: Option<PathBuf>,
    shared: PathBuf,
    by_hand: Option<PathBuf>,
    files: Option<Files>,
    choice: Choice,
    theme: Theme,
    held: Option<Shade>,
}

impl Followed {
    pub fn named(named: impl Fn(&str) -> Option<OsString>) -> Followed {
        let own = bach_file::of_settings(&named).map(|config| config.join("bach"));
        Followed::at(own, SHARED.into(), by_hand(named))
    }

    fn at(own: Option<PathBuf>, shared: PathBuf, by_hand: Option<PathBuf>) -> Followed {
        Followed {
            own,
            shared,
            by_hand,
            files: None,
            choice: Choice::default(),
            theme: BUILT_IN,
            held: None,
        }
    }

    pub fn colours_of(&self, part: Part) -> Colours {
        self.theme.colours(self.mode_of(part), self.choice.accent)
    }

    pub fn mode_of(&self, part: Part) -> Shade {
        let always = self.choice.always.get(&part).copied();
        always.unwrap_or(self.mode())
    }

    pub fn mode(&self) -> Shade {
        self.held.unwrap_or(self.choice.mode)
    }

    pub fn dark(&self) -> Colours {
        self.theme.colours(Shade::Dark, self.choice.accent)
    }

    pub fn name(&self) -> &str {
        &self.choice.theme
    }

    pub fn offers(&self) -> Vec<(&'static str, Theme)> {
        let offered = |name: &'static str| {
            let choice = Choice {
                theme: name.to_owned(),
                ..Choice::default()
            };
            let theme = self.worn(&choice).as_ref().map_or(Ok(BUILT_IN), worn);
            let in_shade = |theme: &Theme, shade| theme.colours(shade, self.choice.accent);
            theme.ok().map(|theme| Theme {
                dark: in_shade(&theme, Shade::Dark),
                light: in_shade(&theme, Shade::Light),
            })
        };
        let each = BROUGHT.into_iter();
        each.filter_map(|name| Some((name, offered(name)?)))
            .collect()
    }

    pub fn picks(&self, name: &str, mode: Shade) -> Result<(), String> {
        let own = self.own.as_ref();
        let path = own
            .ok_or("neither XDG_CONFIG_HOME nor HOME is set to a full path")?
            .join(FILE);
        let bytes = bach_file::read(&path)?.unwrap_or_else(|| EMPTY.to_vec());
        let text = chosen_in(&bytes, name, mode)
            .map_err(|errors| told(&path, &errors).into_iter().next().unwrap_or_default())?;
        saves(&path, &text).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn wallpaper(&self) -> PathBuf {
        let shade = match self.mode() {
            Shade::Dark => "dark",
            Shade::Light => "light",
        };
        let name = format!("{}-{shade}.jpg", self.choice.theme);
        let own = self.own.as_ref().map(|own| own.join(THEMES).join(&name));
        let shared = self.shared.join(WALLPAPERS).join(&name);
        own.into_iter()
            .chain([shared])
            .find(|picture| picture.is_file())
            .unwrap_or_else(|| self.shared.join(WALLPAPER))
    }

    pub fn looks(&mut self, say: impl Fn(&str)) -> bool {
        let before = self.all();
        let begins = self.files.is_none();
        let choice = self.own.as_ref().map(|own| found(own.join(FILE)));
        let chosen = match choice.as_ref().map(chosen) {
            None => Ok(Choice::default()),
            Some(chosen) => chosen,
        };
        let theme = chosen.as_ref().ok().and_then(|choice| self.worn(choice));
        let files = Files {
            choice,
            theme,
            by_hand: self.chosen_by_hand(),
        };
        if self.files.as_ref() == Some(&files) {
            return false;
        }
        let problems = match chosen {
            Err(problems) => problems,
            Ok(choice) => match files.theme.as_ref().map_or(Ok(BUILT_IN), worn) {
                Ok(theme) => {
                    self.theme = theme;
                    self.choice = choice;
                    Vec::new()
                }
                Err(problems) => {
                    if begins {
                        self.choice = choice;
                    }
                    problems
                }
            },
        };
        if problems.is_empty() {
            self.held = files.by_hand;
        } else {
            self.held = files.by_hand.or(self.held);
            problems.iter().for_each(|problem| say(problem));
            say(if begins {
                "starting with the theme `aurora` instead"
            } else {
                "going on with the colours from before"
            });
        }
        self.files = Some(files);
        self.all() != before
    }

    fn all(&self) -> [(Shade, Colours); PARTS.len()] {
        PARTS.map(|(_, part)| (self.mode_of(part), self.colours_of(part)))
    }

    fn chosen_by_hand(&self) -> Option<Shade> {
        let path = self.by_hand.as_ref()?;
        let bytes = whole(path, MAX_BYTES).ok()?;
        let saved = |path: &Path| path.metadata().ok()?.modified().ok();
        let file = self.own.as_ref().and_then(|own| saved(&own.join(FILE)));
        let counts = file.is_none_or(|file| saved(path).is_some_and(|by_hand| by_hand >= file));
        let shades = SHADES.into_iter().filter(|_| counts);
        let mut named = shades.filter(|(name, _)| name.as_bytes() == bytes.trim_ascii());
        named.next().map(|(_, shade)| shade)
    }

    fn worn(&self, choice: &Choice) -> Option<Found> {
        let name = format!("{}.kdl", choice.theme);
        let own = self.own.as_ref().map(|own| own.join(THEMES).join(&name));
        let own = own.map(found).filter(|own| own.bytes != Ok(None));
        if own.is_some() || choice.theme == USUAL {
            return own;
        }
        Some(found(self.shared.join(THEMES).join(&name)))
    }
}

fn saves(path: &Path, text: &str) -> io::Result<()> {
    let path = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if path.is_symlink() => return Err(error),
        Err(_) => path.to_owned(),
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension(format!("kdl.{}", std::process::id()));
    let mut file = File::create_new(&new)?;
    let written = file.write_all(text.as_bytes());
    let saved = written.and_then(|()| fs::rename(&new, &path));
    if saved.is_err() {
        let _ = fs::remove_file(&new);
    }
    saved
}

pub fn by_hand(named: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(full(&named, "XDG_RUNTIME_DIR")?.join(BY_HAND))
}

fn found(path: PathBuf) -> Found {
    let bytes = bach_file::read(&path);
    Found { path, bytes }
}

fn chosen(file: &Found) -> Result<Choice, Vec<String>> {
    match &file.bytes {
        Err(why) => Err(vec![why.clone()]),
        Ok(None) => Ok(Choice::default()),
        Ok(Some(bytes)) => read_choice(bytes).map_err(|errors| told(&file.path, &errors)),
    }
}

fn worn(file: &Found) -> Result<Theme, Vec<String>> {
    match &file.bytes {
        Err(why) => Err(vec![why.clone()]),
        Ok(None) => Err(vec![format!(
            "there is no theme of that name: {} is missing",
            file.path.display()
        )]),
        Ok(Some(bytes)) => read(bytes).map_err(|errors| told(&file.path, &errors)),
    }
}

#[cfg(test)]
mod tests;
