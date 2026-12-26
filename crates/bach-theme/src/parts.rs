use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use bach_theme::{Colour, Colours, Followed, Part, Shade, between};

const DESKTOP: &str = "/usr/share/bach/desktop";
const FOLDER: &str = "bach-theme";
const DIM: u8 = 4;
const FAINT: u8 = 7;
const TERMINAL: [(Shade, [&str; 16]); 2] = [
    (
        Shade::Dark,
        [
            "1c2430", "ff8f7e", "3ddc97", "ffd08f", "5aa9ff", "c79bff", "33ccff", "c9d3df",
            "6b7787", "ffa99b", "6ff0b6", "ffdfb0", "8bc3ff", "d9bbff", "7fdfff", "ffffff",
        ],
    ),
    (
        Shade::Light,
        [
            "25313c", "b3261e", "007a4d", "8f5200", "1f62c4", "7a42c2", "00738f", "dfe6ec",
            "6a7783", "c8372d", "00804f", "9a5a00", "2b6fd3", "8750cc", "007a99", "eef2f6",
        ],
    ),
];
const TELLS: &str =
    "pkill -USR1 -u \"$(id -u)\" -f '^kitty --config /usr/share/bach/desktop/kitty[.]conf( |$)'
busctl --user call --auto-start=no org.freedesktop.Notifications /fr/emersion/Mako fr.emersion.Mako Reload";

pub fn write(followed: &Followed) -> Result<(), String> {
    let folder = env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR names no folder")?;
    let folder = PathBuf::from(folder).join(FOLDER);
    let written = fs::create_dir_all(&folder).and_then(|()| {
        parts(followed)
            .iter()
            .try_for_each(|(name, text)| whole(&folder.join(name), text))
    });
    written.map_err(|error| format!("{}: {error}", folder.display()))
}

pub fn tell() {
    let _ = Command::new("sh")
        .args(["-c", TELLS])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn whole(path: &Path, text: &str) -> io::Result<()> {
    if fs::read(path).is_ok_and(|bytes| bytes == text.as_bytes()) {
        return Ok(());
    }
    let new = path.with_extension(std::process::id().to_string());
    fs::write(&new, text).and_then(|()| fs::rename(&new, path))
}

fn hex([red, green, blue]: Colour) -> String {
    format!("{red:02x}{green:02x}{blue:02x}")
}

fn parts(followed: &Followed) -> [(&'static str, String); 4] {
    [
        ("bar.css", Part::Bar),
        ("mako.conf", Part::Notifications),
        ("fuzzel.ini", Part::Launcher),
        ("kitty.conf", Part::Terminal),
    ]
    .map(|(name, part)| {
        let (shade, colours) = (followed.mode_of(part), followed.colours_of(part));
        (name, in_colours(part, shade, &colours))
    })
}

fn in_colours(part: Part, shade: Shade, colours: &Colours) -> String {
    let ground = match shade {
        Shade::Dark => colours.background,
        Shade::Light => colours.card,
    };
    let dim = hex(between(colours.soft_text, ground, DIM));
    let faint = hex(between(colours.soft_text, ground, FAINT));
    let ground = hex(ground);
    let text = hex(colours.text);
    let soft = hex(colours.soft_text);
    let accent = hex(colours.accent);
    let on_accent = hex(colours.on_accent);
    let good = hex(colours.accent_text);
    let focus = hex(colours.focus);
    let error = hex(colours.error);
    let warning = hex(colours.warning);
    match part {
        Part::Terminal => {
            let sixteen: String = TERMINAL
                .iter()
                .filter(|(one, _)| *one == shade)
                .flat_map(|(_, colours)| colours.iter().enumerate())
                .map(|(number, colour)| format!("color{number} #{colour}\n"))
                .collect();
            format!(
                "cursor #{focus}
cursor_text_color #{ground}
background #{ground}
foreground #{soft}
selection_background #{accent}
selection_foreground #{on_accent}
url_color #{focus}
{sixteen}"
            )
        }
        Part::Notifications => format!(
            "include={DESKTOP}/mako.conf
background-color=#{ground}e6
text-color=#{text}
border-color=#{accent}

[urgency=critical]
border-color=#{error}
"
        ),
        Part::Launcher => format!(
            "include={DESKTOP}/fuzzel.ini

[colors]
background={ground}ee
text={soft}ff
prompt={focus}ff
placeholder={faint}ff
input={text}ff
match={good}ff
selection={accent}30
selection-text={text}ff
selection-match={good}ff
border={focus}ff
"
        ),
        _ => {
            let bar: String = [
                ("ground", &ground),
                ("text", &soft),
                ("dim", &dim),
                ("faint", &faint),
                ("strong", &text),
                ("accent", &accent),
                ("line", &focus),
                ("good", &good),
                ("warning", &warning),
                ("urgent", &error),
            ]
            .iter()
            .map(|(name, colour)| format!("@define-color bach_{name} #{colour};\n"))
            .collect();
            format!("@import url(\"file://{DESKTOP}/bar.css\");\n{bar}")
        }
    }
}
