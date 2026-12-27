use bach_theme::BUILT_IN;

use super::*;

fn faces() -> Faces {
    Faces::built_in().unwrap()
}

fn texts(language: &'static str) -> Texts {
    Texts::of_the_overview(|_| Some(language.into()))
}

fn tag(name: Option<&str>, layout: Layout) -> CardTag {
    CardTag {
        number: 2,
        name: name.map(str::to_string),
        layout,
        layouts: None,
        empty: false,
        here: false,
    }
}

fn named(tag: &CardTag) -> String {
    named_in("en_US.UTF-8", tag)
}

fn named_in(language: &'static str, tag: &CardTag) -> String {
    match card(tag, &texts(language)) {
        Shown::Card { name, layout, .. } => name + &layout,
        Shown::Window { .. } | Shown::Field(_) | Shown::Toast(..) => String::new(),
    }
}

#[test]
fn a_workspace_has_its_own_name_without_the_icons_of_a_bar_or_that_of_its_layout() {
    assert_eq!(named(&tag(Some("mail"), Layout::Master)), "mail");
    let icons = "\u{f120} \u{f0239}  dev \u{e7c5}";
    assert_eq!(named(&tag(Some(icons), Layout::Master)), "dev");
    assert_eq!(named(&tag(Some("\u{f120}"), Layout::Master)), "Master");
    assert_eq!(named(&tag(None, Layout::Scrolling)), "Scrolling");
    let empty = CardTag {
        empty: true,
        ..tag(None, Layout::Dwindle)
    };
    assert_eq!(named(&empty), "New workspace");
    assert_eq!(named_in("ru_RU.UTF-8", &empty), "Новый рабочий стол");
}

#[test]
fn the_layout_stands_beside_the_name_as_the_settings_say() {
    let shown = |name, layouts, empty| {
        let tag = CardTag {
            layouts,
            empty,
            ..tag(name, Layout::Master)
        };
        match card(&tag, &texts("en_US.UTF-8")) {
            Shown::Card {
                name, plan, layout, ..
            } => (name, plan.is_some(), layout),
            _ => panic!("a card"),
        }
    };
    let says = |name: &str, plan, layout: &str| (name.to_string(), plan, layout.to_string());
    let (both, picture, name) = (Showing::Both, Showing::Picture, Showing::Name);
    let mail = Some("mail");
    for (given, layouts, wanted) in [
        (mail, Some(both), says("mail", true, "Master")),
        (mail, Some(picture), says("mail", true, "")),
        (mail, Some(name), says("mail", false, "Master")),
        (mail, None, says("mail", false, "")),
        (None, Some(both), says("", true, "Master")),
        (None, Some(picture), says("", true, "")),
        (None, Some(name), says("", false, "Master")),
        (None, None, says("", false, "Master")),
    ] {
        assert_eq!(
            shown(given, layouts, false),
            wanted,
            "{given:?} {layouts:?}"
        );
    }
    let empty = says("New workspace", false, "");
    assert_eq!(shown(None, Some(both), true), empty);
    assert_eq!(shown(mail, Some(both), true), says("mail", false, ""));
}

fn seen_in(language: &'static str, toast: Toast, layout: Layout) -> (u32, u32) {
    let look = Look {
        faces: &faces(),
        texts: &texts(language),
        colours: BUILT_IN.dark,
    };
    let picture = drawn(look, &Shown::Toast(toast, layout), ONE).unwrap();
    assert_eq!((picture.width, picture.height), TOAST_SIZE);
    let solid = |x: &u32| picture.pixels.pixel(*x, 22).unwrap().alpha() > 0;
    let mut across = (0..TOAST_SIZE.0).filter(solid);
    let first = across.next().unwrap();
    (first, across.next_back().unwrap() + 1)
}

#[test]
fn a_toast_stands_at_its_end_and_finds_room_in_each_language() {
    let usual = Toast::USUAL;
    for language in ["en_US.UTF-8", "ru_RU.UTF-8", "he_IL.UTF-8"] {
        for all in [false, true] {
            let placed = |at| seen_in(language, Toast { all, at, ..usual }, Layout::Scrolling);
            let (left, end) = placed(ToastPlace::BottomLeft);
            assert_eq!(left, 0);
            assert!(end < TOAST_SIZE.0, "{language} {end}");
            let (start, right) = placed(ToastPlace::BottomRight);
            assert_eq!(right, TOAST_SIZE.0);
            assert!(start.abs_diff(TOAST_SIZE.0 - end) <= 1);
            let (left, right) = placed(ToastPlace::Bottom);
            assert!(left.abs_diff(TOAST_SIZE.0 - right) <= 1);
        }
    }
}

#[test]
fn a_toast_shows_what_the_settings_say() {
    let wide = |show, all| {
        let toast = Toast {
            show,
            all,
            ..Toast::USUAL
        };
        seen_in("en_US.UTF-8", toast, Layout::Master).1
    };
    let (both, picture, name) = (Showing::Both, Showing::Picture, Showing::Name);
    assert_eq!(wide(picture, false), 58);
    assert!(wide(both, false) > wide(name, false));
    assert!(wide(name, false) > wide(picture, false));
    for show in [both, picture, name] {
        assert!(wide(show, true) > 2 * wide(show, false));
    }
}

#[test]
fn an_app_is_called_what_a_person_would_call_it() {
    for (app_id, name) in [
        ("kitty", "Kitty"),
        ("org.mozilla.firefox", "Firefox"),
        ("org.telegram.desktop", "Telegram"),
        ("google-chrome", "Google chrome"),
        ("chrome-mail.google.com__mail-Default", "Chrome"),
        ("com.mitchellh.ghostty", "Ghostty"),
        ("draw.io", "Draw.io"),
        ("", ""),
        ("...", "..."),
    ] {
        assert_eq!(called(app_id), name);
    }
}

#[test]
fn a_label_says_more_the_wider_its_window_is() {
    let faces = faces();
    let says = |title: &str, width| text(&faces, ("kitty", title), width);
    assert_eq!(says("notes.md", 118), "");
    assert_eq!(says("notes.md", 160), "Kitty");
    assert_eq!(says("notes.md", 260), "Kitty, notes.md");
    assert_eq!(says("kitty", 260), "Kitty");
    let long = says(&"a long title ".repeat(9), 260);
    assert!(long.ends_with('…'), "{long}");
    assert!(faces.medium.width(&long, TEXT) <= 210.0);
}

#[test]
fn a_title_in_letters_the_font_lacks_is_left_out_and_a_stray_sign_is_dropped() {
    let faces = faces();
    let says = |title: &str| text(&faces, ("firefox", title), 400);
    assert_eq!(says("مرحبا بالعالم"), "Firefox");
    assert_eq!(
        says("12:30 שלום עולם"),
        "Firefox, \u{2067}12:30 שלום עולם\u{2069}"
    );
    assert_eq!(says("✳ fix the bar"), "Firefox, fix the bar");
    assert_eq!(says(""), "Firefox");
}

#[test]
fn a_label_is_drawn_in_the_dots_of_its_screen_and_keeps_its_size() {
    let (faces, texts) = (faces(), texts("en_US.UTF-8"));
    let look = Look {
        faces: &faces,
        texts: &texts,
        colours: BUILT_IN.dark,
    };
    let shown = Shown::Window {
        sign: Sign::Letters("W".to_string()),
        text: "Kitty".to_string(),
        here: false,
        lit: true,
    };
    let one = drawn(look, &shown, ONE).unwrap();
    let more = drawn(look, &shown, ONE * 3 / 2).unwrap();
    assert_eq!((one.width, one.height), (more.width, more.height));
    assert_eq!(one.height, 26);
    assert_eq!(one.pixels.width(), one.width);
    assert_eq!(more.pixels.height(), 39);
    let seen = |picture: &Picture| picture.pixels.pixel(0, 0).unwrap().alpha();
    assert!(seen(&one) < 80 && seen(&more) < 80);
    let bytes = more.bytes();
    let middle = 4 * (more.pixels.width() as usize * 2 + 60);
    let [blue, green, red, alpha] = bytes[middle..middle + 4] else {
        panic!("four parts")
    };
    assert!(blue > green && green > red && alpha == 242, "{alpha}");
}

#[test]
fn the_workspace_in_view_and_the_focused_window_are_the_bright_ones() {
    let (faces, texts) = (faces(), texts("en_US.UTF-8"));
    let look = Look {
        faces: &faces,
        texts: &texts,
        colours: BUILT_IN.dark,
    };
    let light = |shown: &Shown| {
        let picture = drawn(look, shown, ONE).unwrap();
        let dot = picture.pixels.pixel(2, 11).unwrap();
        u32::from(dot.red()) + u32::from(dot.green()) + u32::from(dot.blue())
    };
    let card = |here| Shown::Card {
        number: 12,
        name: String::new(),
        plan: Some(Layout::Dwindle),
        layout: "Dwindle".to_string(),
        here,
    };
    let window = |here, lit| Shown::Window {
        sign: Sign::Letters("W".to_string()),
        text: String::new(),
        here,
        lit,
    };
    assert!(light(&card(true)) > light(&card(false)) + 200);
    assert!(light(&window(true, true)) > light(&window(false, true)) + 200);
    let faint = light(&window(false, false));
    assert!(faint > 0 && faint * 3 < light(&window(false, true)));
}

#[test]
fn labels_can_be_read_in_dark_and_in_light() {
    let (faces, texts) = (faces(), texts("en_US.UTF-8"));
    for colours in [BUILT_IN.dark, BUILT_IN.light] {
        let look = Look {
            faces: &faces,
            texts: &texts,
            colours,
        };
        for here in [true, false] {
            let label = Shown::Window {
                sign: Sign::Letters("W".to_string()),
                text: "Firefox, a page".to_string(),
                here,
                lit: true,
            };
            let picture = drawn(look, &label, ONE * 2).unwrap();
            let solid = picture.pixels.pixels().iter().map(|dot| dot.demultiply());
            let shades = solid
                .filter(|dot| dot.alpha() > 230)
                .map(|dot| [dot.red(), dot.green(), dot.blue()]);
            let behind = picture.pixels.pixel(12, 26).unwrap().demultiply();
            let behind = [behind.red(), behind.green(), behind.blue()];
            let most = shades
                .map(|shade| bach_theme::contrast(shade, behind))
                .fold(0.0, f64::max);
            assert!(most > 4.4, "{here} {most}");
        }
    }
}

fn asked(typed: &str, keys: &str, found: Option<usize>) -> (u32, u32) {
    asked_in("en_US.UTF-8", (typed, keys), found)
}

fn asked_in(
    language: &'static str,
    (typed, keys): (&str, &str),
    found: Option<usize>,
) -> (u32, u32) {
    let text = Text {
        typed: typed.to_string(),
        keys: keys.to_string(),
        found,
        waits: false,
    };
    let look = Look {
        faces: &faces(),
        texts: &texts(language),
        colours: BUILT_IN.dark,
    };
    let picture = drawn(look, &Shown::Field(text), ONE * 2).unwrap();
    assert_eq!((picture.width, picture.height), FIELD_SIZE);
    let dot = |x: u32| picture.pixels.pixel(x, 44).unwrap();
    let leftwards = texts(language).run_leftwards();
    let from_start = |x: u32| if leftwards { 959 - x } else { x };
    let seen = (0..960).rev().find(|x| dot(from_start(*x)).alpha() > 0);
    let edge = dot(from_start(1));
    assert!(edge.alpha() > 0);
    let green = u32::from(edge.green()).saturating_sub(edge.red().into());
    (seen.unwrap(), green)
}

#[test]
fn the_field_says_what_to_do_and_grows_with_what_is_typed_up_to_its_room() {
    let (empty, calm) = asked("", "", None);
    let (short, bright) = asked("git", "git", Some(2));
    let (none, _) = asked("git", "git", Some(0));
    assert!((300..700).contains(&empty), "{empty}");
    assert!(short < none && none < 960, "{short} {none}");
    assert!(calm < 30 && bright > 150, "{calm} {bright}");
    let long = "w".repeat(40);
    let (most, _) = asked(&long, &long, Some(3));
    assert!((900..960).contains(&most), "{most}");
}

#[test]
fn letters_that_the_font_lacks_are_shown_as_those_on_the_keys() {
    let one = Some(1);
    assert_eq!(asked("لهف", "git", one), asked("git", "git", one));
    assert_ne!(asked("עןא", "git", one), asked("git", "git", one));
    assert_ne!(asked("пше", "git", one), asked("git", "git", one));
}

#[test]
fn every_text_of_the_overview_finds_room_in_each_language_and_the_font_has_its_letters() {
    let faces = faces();
    for language in ["en_US.UTF-8", "ru_RU.UTF-8", "he_IL.UTF-8"] {
        let texts = texts(language);
        let said = ["new-workspace", "dwindle", "master", "scrolling"].map(|name| texts.text(name));
        for name in &said {
            assert!(faces.medium.width(name, NAME) <= NAME_MOST, "{name}");
        }
        let more = ["type-to-find", "no-window"].map(|name| texts.text(name));
        let counted = texts.with("windows", [("count", 5.into())]);
        for text in said.iter().chain(&more).chain([&counted]) {
            assert!(
                text.chars().all(|letter| faces.medium.has(letter)
                    || "\u{200f}\u{2068}\u{2069}".contains(letter)),
                "{text}"
            );
        }
        let (empty, _) = asked_in(language, ("", ""), None);
        let (none, _) = asked_in(language, ("git", "git"), Some(0));
        assert!(empty < 940 && none < 940, "{language} {empty} {none}");
    }
}

#[test]
fn the_field_shows_only_while_there_is_a_search_and_glows_only_while_it_is_typed() {
    let faces = faces();
    let texts = texts("en_US.UTF-8");
    let edge = |typed: &str, waits| {
        let look = Look {
            faces: &faces,
            texts: &texts,
            colours: BUILT_IN.dark,
        };
        let text = Text {
            typed: typed.to_string(),
            keys: typed.to_string(),
            found: None,
            waits,
        };
        let picture = drawn(look, &Shown::Field(text), ONE * 2).unwrap();
        assert_eq!((picture.width, picture.height), FIELD_SIZE);
        picture.pixels.pixel(1, 44).unwrap()
    };
    assert_eq!(edge("", true).alpha(), 0);
    assert!(edge("git", true).alpha() > 0);
    assert_ne!(edge("git", true), edge("git", false));
}
