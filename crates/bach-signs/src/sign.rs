use serde_json::Value;

use crate::icons::{Icon, Icons};
use crate::inside::{self, Names};
use crate::known;

pub const MOST_LETTERS: usize = 4;
const MOST_ICONS: usize = 512;
const PROGRAM: &str = "program:";
const TITLE: &str = "title:";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Line(&'static [(f32, f32)]),
    Loop(&'static [(f32, f32)]),
    Oval((f32, f32), (f32, f32)),
    Frame((f32, f32), (f32, f32), f32),
}

use Shape::{Frame, Line, Loop, Oval};

macro_rules! kinds {
    ($($kind:ident $name:literal [$($app:literal)*] [$($shape:expr),*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Kind {
            $($kind,)*
        }

        impl Kind {
            const ALL: &[Kind] = &[$(Kind::$kind,)*];

            pub fn named(name: &str) -> Option<Kind> {
                let mut all = Kind::ALL.iter();
                all.find(|kind| kind.name().eq_ignore_ascii_case(name)).copied()
            }

            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$kind => $name,)*
                }
            }

            fn apps(self) -> &'static [&'static str] {
                match self {
                    $(Kind::$kind => &[$($app,)*],)*
                }
            }

            pub fn shapes(self) -> &'static [Shape] {
                match self {
                    $(Kind::$kind => &[$($shape,)*],)*
                }
            }
        }
    };
}

kinds! {
    Terminal "terminal"
        ["kitty" "foot" "footclient" "alacritty" "wezterm" "ghostty" "konsole" "xterm" "urxvt"
         "terminal" "terminator" "tilix" "ptyxis" "console" "kgx" "st" "rio" "yakuake"]
        [Line(&[(5.0, 7.0), (10.0, 12.0), (5.0, 17.0)]), Line(&[(12.0, 18.0), (19.0, 18.0)])];
    Browser "browser"
        ["firefox" "chrome" "chromium" "brave" "vivaldi" "librewolf" "zen" "opera" "epiphany"
         "qutebrowser" "falkon" "browser" "edge" "floorp" "waterfox" "nyxt"]
        [Oval((12.0, 12.0), (9.0, 9.0)), Oval((12.0, 12.0), (4.0, 9.0)),
         Line(&[(3.0, 12.0), (21.0, 12.0)])];
    Editor "editor"
        ["code" "codium" "vscodium" "vscode" "cursor" "windsurf" "zed" "emacs" "nvim" "neovide"
         "gvim" "vim" "sublime" "jetbrains" "idea" "kate" "gedit" "texteditor" "lapce" "helix"
         "geany" "studio" "builder" "kwrite" "mousepad"]
        [Line(&[(8.0, 7.0), (3.0, 12.0), (8.0, 17.0)]),
         Line(&[(16.0, 7.0), (21.0, 12.0), (16.0, 17.0)]), Line(&[(13.5, 5.0), (10.5, 19.0)])];
    Chat "chat"
        ["telegram" "telegramdesktop" "slack" "discord" "vesktop" "signal" "element" "whatsapp"
         "teams" "zoom" "skype" "fractal" "claude" "chatgpt" "zapzap" "webcord" "mattermost"]
        [Loop(&[(4.0, 5.0), (20.0, 5.0), (20.0, 16.0), (11.0, 16.0), (7.0, 20.0), (7.0, 16.0),
                (4.0, 16.0)])];
    Mail "mail"
        ["thunderbird" "geary" "evolution" "mail" "kmail" "neomutt" "mutt" "mailspring" "betterbird"]
        [Frame((3.0, 5.0), (18.0, 14.0), 2.0), Line(&[(3.5, 7.0), (12.0, 13.5), (20.5, 7.0)])];
    Music "music"
        ["spotify" "rhythmbox" "lollypop" "ardour" "bitwig" "reaper" "audacity" "tenacity"
         "pavucontrol" "easyeffects" "cider" "strawberry" "amberol" "elisa" "qpwgraph" "music"
         "tidal" "lmms" "musescore" "helvum"]
        [Line(&[(9.0, 18.0), (9.0, 6.0), (19.0, 4.0), (19.0, 16.0)]),
         Oval((6.5, 18.0), (2.5, 2.5)), Oval((16.5, 16.0), (2.5, 2.5))];
    Video "video"
        ["mpv" "vlc" "celluloid" "totem" "obs" "kdenlive" "shotcut" "resolve" "stremio" "jellyfin"
         "haruna" "showtime" "freetube" "kodi"]
        [Frame((3.0, 5.0), (18.0, 14.0), 2.0), Loop(&[(10.0, 9.0), (15.0, 12.0), (10.0, 15.0)])];
    Pictures "pictures"
        ["imv" "feh" "eog" "loupe" "gimp" "krita" "gwenview" "nomacs" "darktable" "shotwell"
         "swayimg" "nsxiv" "rawtherapee" "digikam" "satty" "swappy" "photos" "qimgv"]
        [Frame((3.0, 4.0), (18.0, 16.0), 2.5), Oval((16.0, 8.5), (1.0, 1.0)),
         Line(&[(4.0, 18.0), (9.5, 12.0), (13.5, 16.0), (16.0, 13.5), (20.5, 18.0)])];
    Drawing "drawing"
        ["drawio" "draw" "inkscape" "figma" "blender" "freecad" "excalidraw" "penpot" "openscad"
         "kicad" "dia" "xournalpp" "rnote"]
        [Frame((9.0, 3.0), (6.0, 6.0), 1.0), Frame((3.0, 15.0), (6.0, 6.0), 1.0),
         Frame((15.0, 15.0), (6.0, 6.0), 1.0), Line(&[(12.0, 9.0), (12.0, 12.0)]),
         Line(&[(6.0, 15.0), (6.0, 12.0), (18.0, 12.0), (18.0, 15.0)])];
    Files "files"
        ["nautilus" "thunar" "dolphin" "nemo" "pcmanfm" "caja" "files" "ranger" "yazi" "krusader"]
        [Loop(&[(3.0, 5.5), (9.5, 5.5), (12.0, 8.5), (21.0, 8.5), (21.0, 19.0), (3.0, 19.0)])];
    Document "document"
        ["zathura" "evince" "okular" "libreoffice" "soffice" "onlyoffice" "papers" "sioyek"
         "obsidian" "logseq" "notion" "joplin" "zotero" "calibre" "foliate" "masterpdfeditor"
         "xreader" "atril" "anytype" "acroread" "notes"]
        [Loop(&[(6.0, 3.0), (14.5, 3.0), (18.5, 7.0), (18.5, 21.0), (6.0, 21.0)]),
         Line(&[(9.5, 11.5), (15.0, 11.5)]), Line(&[(9.5, 15.5), (15.0, 15.5)])];
    Calendar "calendar"
        ["calendar" "korganizer" "merkuro"]
        [Frame((3.5, 5.0), (17.0, 15.5), 2.0), Line(&[(3.5, 10.0), (20.5, 10.0)]),
         Line(&[(8.0, 3.0), (8.0, 7.0)]), Line(&[(16.0, 3.0), (16.0, 7.0)])];
    Monitor "monitor"
        ["btop" "htop" "systemmonitor" "missioncenter" "resources" "nvtop" "corectrl" "plasma"]
        [Line(&[(3.0, 13.0), (7.0, 13.0), (10.0, 5.0), (14.0, 19.0), (17.0, 13.0), (21.0, 13.0)])];
    Settings "settings"
        ["blueman" "wdisplays" "nwg" "settings" "systemsettings" "connection" "seahorse" "lxappearance"
         "keepassxc" "bitwarden" "1password" "overskride" "networkmanager" "config"]
        [Line(&[(4.0, 7.0), (6.5, 7.0)]), Line(&[(11.5, 7.0), (20.0, 7.0)]),
         Oval((9.0, 7.0), (2.5, 2.5)), Line(&[(4.0, 17.0), (12.5, 17.0)]),
         Line(&[(17.5, 17.0), (20.0, 17.0)]), Oval((15.0, 17.0), (2.5, 2.5))];
    Game "game"
        ["steam" "lutris" "heroic" "gamescope" "minecraft" "prismlauncher" "retroarch" "bottles"]
        [Frame((3.0, 6.5), (18.0, 11.5), 5.0), Line(&[(7.0, 12.3), (11.0, 12.3)]),
         Line(&[(9.0, 10.3), (9.0, 14.3)]), Oval((16.0, 12.3), (1.0, 1.0))];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sign {
    Kind(Kind),
    Icon(Icon),
    Letters(String),
}

impl Default for Sign {
    fn default() -> Sign {
        first_letter("")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct App<'a> {
    pub app: &'a str,
    pub title: &'a str,
    pub runs: &'a [Names],
}

type Own = Vec<(String, String)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signs {
    apps: Own,
    programs: Own,
    titles: Own,
}

impl Signs {
    pub fn read(written: &str) -> Signs {
        let written = serde_json::from_str::<Value>(written).ok();
        let lines = written.as_ref().and_then(Value::as_object);
        let mut signs = Signs::default();
        for (pattern, sign) in lines.into_iter().flatten().take(MOST_ICONS) {
            let sign = sign.as_str().unwrap_or_default().trim();
            if letters(sign).is_none() {
                continue;
            }
            let pattern = pattern.to_lowercase();
            let (own, pattern) = if let Some(program) = pattern.strip_prefix(PROGRAM) {
                (&mut signs.programs, program)
            } else if let Some(title) = pattern.strip_prefix(TITLE) {
                (&mut signs.titles, title)
            } else {
                (&mut signs.apps, pattern.as_str())
            };
            own.push((pattern.trim().to_string(), sign.to_string()));
        }
        for own in [&mut signs.apps, &mut signs.programs, &mut signs.titles] {
            own.sort_by_key(|(pattern, _)| {
                let exact = pattern.chars().filter(|letter| *letter != '*').count();
                (std::cmp::Reverse(exact), pattern.clone())
            });
        }
        signs
    }

    pub fn of(&self, app: App<'_>, icons: &Icons) -> Sign {
        let App { app, title, runs } = app;
        let app = app.to_lowercase();
        let title = title.to_lowercase();
        if let Some(sign) = given(&self.titles, &title) {
            return read(sign, icons);
        }
        let inside = match self.kind(&app) {
            Some(Kind::Terminal) => self.program(&title, runs, icons),
            Some(Kind::Browser) => site(&title, icons),
            _ => None,
        };
        inside
            .or_else(|| given(&self.apps, &app).map(|sign| read(sign, icons)))
            .or_else(|| icons.app(&app))
            .or_else(|| kind(&app).and_then(|kind| icons.sign(kind.name())))
            .unwrap_or_else(|| first_letter(&app))
    }

    pub fn is_a_terminal(&self, app: &str) -> bool {
        self.kind(&app.to_lowercase()) == Some(Kind::Terminal)
    }

    fn kind(&self, app: &str) -> Option<Kind> {
        let own = given(&self.apps, app);
        own.and_then(Kind::named).or_else(|| kind(app))
    }

    fn program(&self, title: &str, runs: &[Names], icons: &Icons) -> Option<Sign> {
        let titled = titled(title);
        let ends = ends(title);
        let by_title = || {
            let first = self.named(std::slice::from_ref(&titled), icons);
            let last = || (ends.len() == 1).then(|| self.named(&ends, icons))?;
            first.or_else(last)
        };
        match runs {
            [] => by_title(),
            [first, rest @ ..] if rest.iter().all(|other| other == first) => {
                let leads_on = first
                    .iter()
                    .any(|name| known::DOORS.contains(&name.as_str()));
                let beyond = leads_on.then(by_title).flatten();
                beyond.or_else(|| self.named(first, icons))
            }
            _ => {
                let first = alike(runs, std::slice::from_ref(&titled));
                let (words, runs) = first.or_else(|| alike(runs, &ends))?;
                let mut runs = runs.into_iter();
                let first = self.named(runs.next()?, icons);
                if runs.all(|names| self.named(names, icons) == first) {
                    first
                } else if words.iter().all(|word| Some(word) == words.first()) {
                    self.named(words.get(..1)?, icons)
                } else {
                    None
                }
            }
        }
    }

    fn named(&self, names: &[String], icons: &Icons) -> Option<Sign> {
        let given = |name: &String| {
            let fits = |pattern: &str| fits(pattern, name) || fits(pattern, bare(name));
            let own = self.programs.iter().find(|(pattern, _)| fits(pattern));
            own.map(|(_, sign)| read(sign, icons))
        };
        let own = names.iter().find_map(given);
        own.or_else(|| names.iter().find_map(|name| program(name, icons)))
    }
}

fn read(sign: &str, icons: &Icons) -> Sign {
    let named = !sign.chars().any(char::is_uppercase) || sign.chars().count() > MOST_LETTERS;
    let icon = named.then(|| icons.sign(sign)).flatten();
    icon.or_else(|| letters(sign))
        .unwrap_or_else(|| first_letter(""))
}

fn given<'a>(own: &'a Own, text: &str) -> Option<&'a str> {
    let own = own.iter().find(|(pattern, _)| fits(pattern, text));
    own.map(|(_, sign)| sign.as_str())
}

pub fn bare(name: &str) -> &str {
    let bare = name.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '.');
    if bare.is_empty() { name } else { bare }
}

fn program(name: &str, icons: &Icons) -> Option<Sign> {
    icons.program(name).or_else(|| {
        let kind = kind(bare(name)).filter(|kind| *kind != Kind::Terminal);
        kind.and_then(|kind| icons.sign(kind.name()))
    })
}

fn words(app: &str) -> impl Iterator<Item = &str> {
    app.split(|letter: char| !letter.is_alphanumeric())
}

fn kind(app: &str) -> Option<Kind> {
    let mut kinds = Kind::ALL.iter();
    let known = kinds.find(|kind| words(app).any(|word| kind.apps().contains(&word)));
    known.copied()
}

fn titled(title: &str) -> String {
    let first = title.split_whitespace().next().unwrap_or_default();
    let mark = first.chars().next();
    if mark.is_some_and(|mark| mark == '✳' || ('\u{2800}'..='\u{28ff}').contains(&mark)) {
        return "claude".to_string();
    }
    inside::name(first)
}

fn alike<'a>(runs: &'a [Names], told: &[String]) -> Option<(Names, Vec<&'a Names>)> {
    let of = |same: fn(&str, &str) -> bool| {
        let fits = |names: &Names, told: &String| names.iter().any(|name| same(name, told));
        let words = told.iter();
        let words = words.filter(|told| runs.iter().any(|names| fits(names, told)));
        let runs = runs.iter();
        let runs = runs.filter(|names| told.iter().any(|told| fits(names, told)));
        let found: (Names, Vec<&Names>) = (words.cloned().collect(), runs.collect());
        Some(found).filter(|(words, _)| !words.is_empty())
    };
    of(|name, told| name == told).or_else(|| of(|name, told| bare(name) == bare(told)))
}

fn ends(title: &str) -> Names {
    let last = title.rsplit_once(" - ").map(|(_, last)| last);
    let words = last.unwrap_or_default().split_whitespace();
    words.map(inside::name).collect()
}

fn site(title: &str, icons: &Icons) -> Option<Sign> {
    let mut parts: Vec<&str> = title
        .split(['—', '–', '|', '·', '•', '\u{200e}'])
        .flat_map(|part| part.split(" - "))
        .flat_map(|part| part.split(" / "))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let browser = |part: &&str| kind(part) == Some(Kind::Browser);
    if parts.last().is_some_and(browser) {
        parts.pop();
    }
    let last = parts.last()?;
    let first = parts.first()?;
    let counted = first
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'));
    let first = counted.map_or(*first, |(_, first)| first.trim());
    let by_last = || icons.site(last);
    let by_first = || icons.start(first);
    let leads = title.contains(&format!("{first} | "));
    let site = if leads {
        by_first().or_else(by_last)
    } else {
        by_last().or_else(by_first)
    };
    if site.is_some() {
        return site;
    }
    let begun = first.split(": ").next().unwrap_or_default();
    if is_a_repository(last) || first.contains(": ") && is_a_repository(begun) {
        return icons.sign("github");
    }
    let board = last.rsplit(" : ").next().unwrap_or_default();
    let board = board.strip_prefix("r/");
    board
        .filter(|name| is_a_name(name))
        .and_then(|_| icons.sign("reddit"))
}

fn is_a_name(text: &str) -> bool {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    !text.is_empty() && text.chars().all(plain)
}

fn is_a_repository(text: &str) -> bool {
    let sides = text.split_once('/');
    sides.is_some_and(|(owner, name)| owner != "r" && is_a_name(owner) && is_a_name(name))
}

fn first_letter(app: &str) -> Sign {
    let last = app.rsplit('.').next().unwrap_or_default();
    let mut letters = last.chars().chain(app.chars());
    let first = letters.find(|letter| letter.is_alphanumeric());
    let first = first.map_or_else(|| "?".to_string(), |letter| letter.to_uppercase().collect());
    Sign::Letters(first)
}

fn letters(written: &str) -> Option<Sign> {
    let shown = written.chars().filter(|letter| !letter.is_control());
    let shown: String = shown.take(MOST_LETTERS).collect();
    (!shown.is_empty()).then_some(Sign::Letters(shown))
}

fn fits(pattern: &str, app: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('*') else {
        return pattern == app;
    };
    let Some(mut app) = app.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let last = parts.pop().unwrap_or_default();
    for part in parts {
        let Some((_, after)) = app.split_once(part) else {
            return false;
        };
        app = after;
    }
    app.ends_with(last)
}

#[cfg(test)]
pub(crate) mod tests;
