use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;
use std::{env, error};

use bach_kit::look::Faces;
use bach_settings::page::{Key, List, Page, Spot, Tab, Worn, scrolling};
use bach_settings::painter::Painter;
use bach_settings::plan::{Fitted, plan};
use bach_settings::power::{BUTTON, ON_BATTERY, Power, works};
use bach_settings::told::{Refused, State, Turn};
use bach_settings::words::Speech;
use bach_theme::Followed;
use serde_json::{Value, json};

const WINDOW: (f32, f32) = (1316.0, 792.0);
const NARROW: (f32, f32) = (620.0, 1026.0);
const LAPTOP: &str = "sleep yes\nbattery 64\ncharger no\nwatts 9\nprofile power-saver\nprofiles power-saver balanced performance\nbacklight yes\nlimit on\nlimit-at 80\nlid bach\nbutton bach\nruns yes";

fn monitor(id: u64, name: &str, port: &str, modes: &[(u32, u32, u32)], shows: Value) -> Value {
    let modes: Vec<_> = modes
        .iter()
        .map(|(width, height, mhz)| json!({"width": width, "height": height, "mhz": mhz}))
        .collect();
    let mut shows = shows;
    if let Some(shows) = shows.as_object_mut() {
        shows
            .entry("mode")
            .or_insert_with(|| modes.first().cloned().unwrap_or_default());
    }
    json!({
        "id": id, "place": id, "name": name, "given": null, "port": port, "plugged": true,
        "standing": if shows.is_null() { "switched off" } else { "lit" }, "why": null,
        "shows": shows, "modes": modes, "more_modes": 0, "settings": []
    })
}

fn put(told: &mut Value, at: &str, value: Value) {
    if let Some(there) = told.pointer_mut(at) {
        *there = value;
    }
}

fn stands(x: i64, percent: u32) -> Value {
    json!({"scale_percent": percent, "turned": "upright", "flipped": false, "x": x, "y": 0, "mirrors": null})
}

fn three() -> Value {
    let modes = [
        (3840, 2160, 59997),
        (3840, 2160, 30000),
        (3360, 1890, 60000),
        (3200, 1800, 60000),
        (2560, 1440, 59951),
        (1920, 1200, 60000),
        (1920, 1080, 60000),
        (1920, 1080, 119_880),
        (1600, 900, 60000),
        (1280, 720, 60000),
        (1024, 768, 60000),
    ];
    let small = [(1920, 1080, 60000), (1280, 720, 60000)];
    let laptop = [(1920, 1200, 60000), (1920, 1200, 48000)];
    let mut big = monitor(1, "DEL-S3221QS-ABC1", "DP-1", &modes, stands(0, 125));
    put(
        &mut big,
        "/settings",
        json!([{"setting": "scale", "value": "1.25", "from": "file"}]),
    );
    json!({"state": {
        "monitors": [
            big,
            monitor(2, "DEL-P2414H-42XY", "DP-2", &small, stands(3072, 100)),
            monitor(3, "CMN-1417", "eDP-1", &laptop, stands(4992, 125)),
        ],
        "more_monitors": 0, "main": {"id": 1, "chosen": true}, "trial": null, "screens": "on",
        "settings": {"source": "file", "safe_mode": false, "trouble": null, "mistakes": 0},
        "session": {"locked": false}
    }})
}

fn with_profiles(told: &Value, in_use: &str) -> Value {
    let all = ["DEL-S3221QS-ABC1", "DEL-P2414H-42XY", "CMN-1417"];
    let one = |name: &str, from: &str, fits: bool| {
        let monitors = if fits { &all[..] } else { &all[2..] };
        json!({"name": name, "from": from, "fits": fits, "monitors": monitors})
    };
    let mut state = told.get("state").cloned().unwrap_or_default();
    let profiles = json!({"in_use": in_use, "automatic": false, "all": [
        one("Presentation", "file", true),
        one("Desk", "saved", true),
        one("Three screens", "saved", true),
        one("On the go", "saved", false),
    ]});
    if let Some(state) = state.as_object_mut() {
        state.insert("profiles".to_owned(), profiles);
    }
    state
}

fn spoken() -> Page {
    Page::with(Rc::new(Speech::named(|name| env::var_os(name))))
}

fn page(told: &Value, now: Instant) -> Result<Page, &'static str> {
    let mut page = spoken();
    page.hears(
        State::read(&told.to_string()).ok_or("the state cannot be read")?,
        now,
    );
    Ok(page)
}

fn power(told: &str, set: &[(&'static str, &str)]) -> Page {
    let mut page = spoken();
    page.press(Spot::Tab(Tab::Power), Instant::now());
    let set = set.iter().map(|(name, value)| (*name, (*value).to_owned()));
    page.power = Power {
        set: set.collect(),
        works: works(told),
        trouble: None,
    };
    page
}

fn tablet(tablets: Value, now: Instant) -> Result<Page, &'static str> {
    let mut told = three();
    if let Some(Value::Object(state)) = told.get_mut("state") {
        state.insert("tablets".to_owned(), tablets);
    }
    let mut page = page(&told, now)?;
    page.press(Spot::Tab(Tab::Tablet), now);
    Ok(page)
}

fn written(picture: &tiny_skia::Pixmap, file: &Path) -> Result<(), Box<dyn error::Error>> {
    let to = BufWriter::new(File::create(file)?);
    let mut encoder = png::Encoder::new(to, picture.width(), picture.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(picture.data())?;
    Ok(())
}

fn main() -> Result<(), Box<dyn error::Error>> {
    let folder = env::args_os()
        .nth(1)
        .ok_or("name a folder for the pictures")?;
    let folder = Path::new(&folder);
    let mut theme = Followed::named(|name| env::var_os(name));
    theme.looks(|line| println!("{line}"));
    let colours = theme.colours_of(bach_theme::Part::Settings);
    fs::create_dir_all(folder)?;
    let faces = Rc::new(Faces::built_in().ok_or("the fonts cannot be read")?);
    let now = Instant::now();
    let plain = page(&three(), now)?;
    let mut list = page(&three(), now)?;
    list.press(Spot::Opens(List::Sizes), now);
    let mut dragged = page(&three(), now)?;
    dragged.press(Spot::Screen(3), now);
    dragged.grabs(3, (900.0, 150.0), now);
    dragged.drags((470.0, 262.0));
    let mut drafted = page(&three(), now)?;
    drafted.press(Spot::Screen(3), now);
    drafted.grabs(3, (900.0, 150.0), now);
    drafted.drags((470.0, 262.0));
    drafted.drops(0.06, now);
    drafted.press(Spot::Turn(Turn::Right), now);
    let mut told = three();
    put(
        &mut told,
        "/state/monitors/0/settings",
        json!([
            {"setting": "mode", "value": "2560x1440@59.951", "from": "trial"},
            {"setting": "scale", "value": "1", "from": "trial"}
        ]),
    );
    put(
        &mut told,
        "/state/monitors/1/settings",
        json!([{"setting": "position", "value": "x=2560 y=0", "from": "trial"}]),
    );
    put(
        &mut told,
        "/state/trial",
        json!({"number": 4, "left_ms": 11_200, "clock": 1, "stands": false}),
    );
    let asked = page(&told, now)?;
    let mut told = three();
    put(&mut told, "/state/monitors/1/shows/mirrors", json!(1));
    put(&mut told, "/state/monitors/1/shows/x", json!(0));
    put(&mut told, "/state/monitors/2/shows", Value::Null);
    put(
        &mut told,
        "/state/monitors/2/standing",
        json!("switched off"),
    );
    let mut aside = page(&told, now)?;
    aside.press(Spot::Screen(2), now);
    let mut known = three();
    let state = with_profiles(&known, "Desk");
    put(&mut known, "/state", state);
    let desk = page(&known, now)?;
    let mut profiles = page(&known, now)?;
    profiles.press(Spot::Opens(List::Profiles), now);
    let acts = scrolling(&profiles.rows(List::Profiles));
    let opened = |act: usize, typed: &str| -> Result<Page, &'static str> {
        let mut page = page(&known, now)?;
        page.press(Spot::Opens(List::Profiles), now);
        page.press(Spot::Row(acts + act), now);
        for letter in typed.chars() {
            page.key(Key::Typed(letter), &[], now);
        }
        Ok(page)
    };
    let new = opened(0, "Office")?;
    let mut taken = opened(1, " 2")?;
    taken.press(Spot::Yes, now);
    taken.is_answered(Some(Refused::new("taken", "")), now);
    let delete = opened(2, "")?;
    let trial = |switches: Value| json!({"number": 4, "left_ms": 11_200, "clock": 1, "stands": false, "switches": switches});
    let mut told = known.clone();
    put(&mut told, "/state/trial", trial(json!({"from": "Work"})));
    let switched = page(&told, now)?;
    put(&mut told, "/state/trial", trial(Value::Null));
    put(
        &mut told,
        "/state/monitors/0/settings",
        json!([{"setting": "scale", "value": "1.25", "from": "trial"}]),
    );
    let kept = page(&told, now)?;
    put(&mut told, "/state/profiles/in_use", json!("Presentation"));
    let on_file = page(&told, now)?;
    put(&mut known, "/state/settings/trouble", json!("mistakes"));
    put(&mut known, "/state/settings/mistakes", json!(2));
    let mistakes = page(&known, now)?;
    let mut lost = spoken();
    lost.is_lost("lost-no-session");
    let mut told = three();
    put(&mut told, "/state/main/chosen", json!(false));
    let stand_in = page(&told, now)?;
    let mut other = page(&three(), now)?;
    other.press(Spot::Screen(2), now);
    let mut told = three();
    let state = with_profiles(&told, "Desk");
    put(&mut told, "/state", state);
    put(&mut told, "/state/main/id", json!(2));
    put(
        &mut told,
        "/state/monitors/1/settings",
        json!([{"setting": "main", "value": "yes", "from": "trial"}]),
    );
    put(
        &mut told,
        "/state/trial",
        json!({"number": 4, "left_ms": 11_200, "clock": 1, "stands": false}),
    );
    let mut main_asked = page(&told, now)?;
    main_asked.press(Spot::Screen(2), now);
    let mut themes = page(&three(), now)?;
    themes.press(Spot::Tab(Tab::Colours), now);
    themes.worn = Worn {
        themes: theme.offers(),
        name: theme.name().to_owned(),
        mode: theme.mode(),
    };
    themes.saved = Some(Ok("theme.kdl"));
    let chosen = [
        ("profile-on-battery", "power-saver"),
        ("dim-on-battery-to", "70"),
        ("charge-limit", "yes"),
        ("screens-off-on-battery-after-minutes", "5"),
        ("lid-closed-on-battery", "sleep"),
        ("lid-closed-on-charger", "stay-awake"),
        ("lid-closed-with-monitors", "sleep"),
        ("power-button", "ask"),
    ];
    let mut laptop = power(LAPTOP, &chosen);
    laptop.saved = Some(Ok("config.kdl"));
    let mut button = power(LAPTOP, &chosen);
    button.press(Spot::Opens(List::Power(&BUTTON)), now);
    let mut sleep = power(LAPTOP, &chosen);
    sleep.state.clone_from(&plain.state);
    sleep.press(Spot::Opens(List::Power(&ON_BATTERY)), now);
    let mut off = power(LAPTOP, &chosen);
    off.power.set.insert("manage", "no".to_owned());
    let desktop = "sleep yes\nbattery none\ncharger yes\nwatts none\nprofile balanced\nprofiles power-saver balanced\nbacklight none\nlimit none\nlimit-at none\nlid none\nbutton system\nruns yes";
    let desktop = power(desktop, &[]);
    let lacks = "sleep no unsupported\nbattery 64\ncharger yes\nwatts none\nprofile none\nprofiles none\nbacklight yes\nlimit no upower\nlimit-at none\nlid system\nbutton system\nruns yes";
    let lacks = power(lacks, &chosen);
    let small = json!({"name": "Wacom Intuos S Pen", "width_um": 152_000, "height_um": 95_000});
    let part = json!({"x": 320, "y": 180, "width": 640, "height": 400});
    let part = json!({"monitor": 1, "name": "DEL-S3221QS-ABC1", "part": part});
    let mut draws = tablet(json!({"all": [small], "area": part, "kept": true}), now)?;
    let turned = |turned: &str| {
        let told = json!({"all": [small], "area": null, "kept": true, "turned": turned});
        tablet(told, now)
    };
    let (right, upside_down) = (turned("right")?, turned("upside-down")?);
    let without = tablet(json!({"all": [], "area": null, "kept": true}), now)?;
    draws.under = Some(Spot::Select);
    let pages = [
        ("tablet", &draws, WINDOW),
        ("tablet-narrow", &draws, NARROW),
        ("tablet-right", &right, WINDOW),
        ("tablet-right-narrow", &right, NARROW),
        ("tablet-upside-down", &upside_down, WINDOW),
        ("tablet-none", &without, WINDOW),
        ("tablet-none-narrow", &without, NARROW),
        ("power", &laptop, WINDOW),
        ("power-narrow", &laptop, NARROW),
        ("power-sleep", &sleep, WINDOW),
        ("power-sleep-narrow", &sleep, NARROW),
        ("power-button", &button, WINDOW),
        ("power-button-narrow", &button, NARROW),
        ("power-off", &off, WINDOW),
        ("power-off-narrow", &off, NARROW),
        ("power-desktop", &desktop, WINDOW),
        ("power-lacks", &lacks, WINDOW),
        ("power-lacks-narrow", &lacks, NARROW),
        ("themes", &themes, WINDOW),
        ("themes-narrow", &themes, NARROW),
        ("main-this", &plain, WINDOW),
        ("main-for-now", &stand_in, WINDOW),
        ("main-other", &other, WINDOW),
        ("main-other-narrow", &other, NARROW),
        ("main-asked", &main_asked, WINDOW),
        ("plain", &plain, WINDOW),
        ("list", &list, WINDOW),
        ("dragged", &dragged, WINDOW),
        ("draft", &drafted, WINDOW),
        ("draft-narrow", &drafted, NARROW),
        ("asked", &asked, WINDOW),
        ("aside", &aside, WINDOW),
        ("lost", &lost, WINDOW),
        ("desk", &desk, WINDOW),
        ("profiles", &profiles, WINDOW),
        ("profiles-narrow", &profiles, NARROW),
        ("new", &new, WINDOW),
        ("taken", &taken, WINDOW),
        ("delete", &delete, WINDOW),
        ("switched", &switched, WINDOW),
        ("kept", &kept, WINDOW),
        ("on-file", &on_file, WINDOW),
        ("mistakes", &mistakes, NARROW),
        ("narrow", &plain, NARROW),
        ("small", &plain, (800.0, 520.0)),
    ];
    let scale = 2.0;
    let mut painter = Painter::new(Rc::clone(&faces), colours);
    for (name, page, window) in pages {
        let fitted = Fitted::new(window);
        let size = ((window.0 * scale) as u32, (window.1 * scale) as u32);
        for _ in 0..2 {
            let start = Instant::now();
            let plan = plan(page, &faces, fitted.board, now);
            let planned = start.elapsed();
            let changed = painter.paint(plan, fitted, size, scale);
            let all = start.elapsed();
            println!("{name}: planned {planned:?}, all {all:?}, changed {changed:?}");
        }
        let picture = painter.pixmap().ok_or("no room for a picture")?;
        written(picture, &folder.join(format!("{name}.png")))?;
    }
    let fitted = Fitted::new(WINDOW);
    let size = ((WINDOW.0 * scale) as u32, (WINDOW.1 * scale) as u32);
    let start = Instant::now();
    for step in 0..60 {
        dragged.drags((900.0 - 7.0 * f64::from(step), 150.0 + f64::from(step)));
        painter.paint(
            plan(&dragged, &faces, fitted.board, now),
            fitted,
            size,
            scale,
        );
    }
    println!("a step of a drag: {:?}", start.elapsed() / 60);
    Ok(())
}
