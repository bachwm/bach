use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;
use std::{env, error};

use bach_locale::{Dates, Texts, Time};
use bach_lock::look::{
    Backdrop, Faces, Field, Ink, List, Login, Note, Painter, Picture, Scene, Spot, Tones, Typed,
};
use bach_theme::Followed;

const SCREENS: [(&str, (u32, u32), f32); 6] = [
    ("full-hd", (1920, 1080), 1.0),
    ("4k-at-2", (3840, 2160), 2.0),
    ("laptop", (1920, 1200), 1.25),
    ("on-its-side", (1080, 1920), 1.0),
    ("small", (800, 600), 1.0),
    ("small-at-3", (1024, 768), 3.0),
];

fn note(text: impl Into<String>, ink: Ink) -> Note {
    Note {
        text: text.into(),
        ink,
    }
}

fn field(
    texts: &Texts,
    dots: usize,
    refused: bool,
    notes: Vec<Note>,
    more: Vec<Note>,
) -> Option<Field> {
    Some(Field {
        prompt: texts.text("password"),
        typed: Typed::Dots(dots),
        layout: "en".to_owned(),
        refused,
        notes,
        more,
        turn: 0,
        everywhere: false,
    })
}

type Shown = (&'static str, Option<Field>, Login);

fn logins(texts: &Texts) -> [Shown; 5] {
    let plain = |name| note(texts.text(name), Ink::Plain);
    let quiet = |name| note(texts.text(name), Ink::Quiet);
    let sessions = ["Bach", "Plasma (Wayland)", "GNOME", "Sway", "Weston"];
    let login = |name: &str, session: &str| Login {
        name: name.to_owned(),
        session: texts.with("session", [("name", session.into())]),
        list: None,
        powers: ["sleep", "restart", "shut-down"].map(|name| texts.text(name)),
        lit: None,
        focus: None,
    };
    let idle = |dots| {
        let first = if dots == 0 {
            "type-your-password"
        } else {
            "press-enter"
        };
        let more = if dots == 0 {
            vec![quiet("another-name")]
        } else {
            Vec::new()
        };
        field(texts, dots, false, vec![plain(first)], more)
    };
    let wrong = vec![note(texts.text("not-right"), Ink::Troubled)];
    let mut named = field(texts, 0, false, vec![plain("press-enter")], Vec::new());
    if let Some(field) = &mut named {
        field.prompt = texts.text("name");
        field.typed = Typed::Letters("kim.o'hara".to_owned());
    }
    [
        ("login", idle(0), login("Kim", "Bach")),
        (
            "login-list",
            idle(9),
            Login {
                list: Some(List {
                    titles: sessions.map(str::to_owned).to_vec(),
                    chosen: 1,
                    at: 2,
                }),
                ..login("Kim", "Plasma (Wayland)")
            },
        ),
        (
            "login-wrong",
            field(texts, 0, true, wrong, vec![quiet("another-name")]),
            Login {
                lit: Some(Spot::Sleep),
                focus: Some(Spot::Restart),
                ..login("Kim", "Bach")
            },
        ),
        ("login-name", named, login("", "Bach")),
        (
            "login-starts",
            field(
                texts,
                0,
                false,
                vec![note(
                    texts.with("starting", [("session", "Bach".into())]),
                    Ink::Plain,
                )],
                Vec::new(),
            ),
            login("Kim", "Bach"),
        ),
    ]
}

fn written(picture: &Picture, file: &Path) -> Result<(), Box<dyn error::Error>> {
    let area = picture.whole();
    let dots: Vec<u8> = picture
        .dots(area)
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[blue, green, red, _]| [red, green, blue])
        .collect();
    let mut encoder =
        png::Encoder::new(BufWriter::new(File::create(file)?), area.width, area.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(&dots)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn error::Error>> {
    let mut args = env::args_os().skip(1);
    let folder = args.next().ok_or("name a folder for the pictures")?;
    let folder = Path::new(&folder);
    fs::create_dir_all(folder)?;
    let mut theme = Followed::named(|name| env::var_os(name));
    theme.looks(|trouble| println!("{trouble}"));
    let tones = Tones::of(&theme.dark());
    let start = Instant::now();
    let backdrop = Rc::new(match args.next() {
        Some(file) => Backdrop::from_file(&fs::read(file)?)?.in_tones(tones),
        None => Backdrop::plain(tones),
    });
    println!("background {:?}", start.elapsed());
    let faces = Rc::new(Faces::built_in().ok_or("the fonts cannot be read")?);
    let texts = Rc::new(Texts::of_the_login(|name| env::var_os(name)));
    let field = |dots, refused, notes, more| field(&texts, dots, refused, notes, more);
    let counted = |text, name, count: u32| texts.with(text, [(name, count.into())]);
    let dates = Dates::named(|name| env::var_os(name));
    let Time { digits, beside } = dates.time(17, 42, |text| faces.light.draws(text));
    let date = dates.date((2026, 12, 23), 3, |text| faces.medium.draws(text));
    let says = [
        "The account is locked due to 5 failed logins.",
        "(10 minutes left to unlock)",
        "Your password will expire in 3 days. Change it soon, or ask the people who look after this computer to do it for you.",
    ];
    let scenes = [
        (
            "idle",
            field(
                0,
                false,
                vec![note(texts.text("type-your-password"), Ink::Plain)],
                vec![],
            ),
        ),
        (
            "typing",
            field(
                9,
                false,
                vec![note(texts.text("press-enter"), Ink::Plain)],
                vec![],
            ),
        ),
        (
            "uncovered",
            field(
                0,
                false,
                vec![
                    note(texts.text("type-your-password"), Ink::Plain),
                    note(texts.text("uncovered"), Ink::Troubled),
                ],
                vec![],
            ),
        ),
        (
            "wrong",
            field(
                0,
                true,
                vec![
                    note(texts.text("wrong-password"), Ink::Troubled),
                    note(texts.text("caps-lock"), Ink::Plain),
                ],
                vec![note(counted("wrong-since", "count", 3), Ink::Quiet)],
            ),
        ),
        (
            "said",
            field(
                0,
                true,
                vec![note(
                    counted("wrong-password-wait", "seconds", 30),
                    Ink::Troubled,
                )],
                says.iter()
                    .map(|text| note(*text, Ink::Plain))
                    .cycle()
                    .take(8)
                    .collect(),
            ),
        ),
        (
            "long",
            field(
                60,
                false,
                vec![note(texts.text("checking"), Ink::Plain)],
                vec![],
            ),
        ),
        ("other", None),
    ];
    let logins = logins(&texts);
    for (screen, size, scale) in SCREENS {
        let mut painter = Painter::new(
            Rc::clone(&faces),
            Rc::clone(&texts),
            Rc::clone(&backdrop),
            size,
            scale,
        );
        let locks = scenes.iter().map(|(name, field)| (*name, field, None));
        let logins = logins.iter();
        let logins = logins.map(|(name, field, login)| (*name, field, Some(login)));
        for (name, field, login) in locks.chain(logins) {
            let scene = Scene {
                clock: digits.clone(),
                beside: beside.clone(),
                date: date.clone(),
                field: field.clone(),
                login: login.cloned(),
            };
            let start = Instant::now();
            let picture = painter.picture(&scene);
            let drawn = start.elapsed();
            let start = Instant::now();
            let whole = picture.dots(picture.whole()).len();
            println!(
                "{screen} {name}: drawn {drawn:?}, {whole} bytes {:?}",
                start.elapsed()
            );
            written(&picture, &folder.join(format!("{screen}-{name}.png")))?;
        }
    }
    Ok(())
}
