use super::*;
use crate::CORNERS;
use bach_config::wm::{BorderSetting, OpacitySetting};

const ROOM: Rect = Rect::new(100, 30, 1000, 800);
const LEAST: (i32, i32) = (50, 50);
const MOST: (i32, i32) = (i32::MAX, i32::MAX);

fn app(app_id: &str) -> Match {
    Match {
        app_id: Some(app_id.to_string()),
        ..Match::default()
    }
}

fn titled(title: &str) -> Match {
    Match {
        title: Some(title.to_string()),
        ..Match::default()
    }
}

fn seen<'a>(app_id: &'a str, title: &'a str) -> Seen<'a> {
    Seen {
        app_id,
        title,
        dialog: false,
        x11: false,
        at_startup: false,
    }
}

#[test]
fn a_pattern_is_the_whole_text_with_stars_and_question_marks() {
    for (pattern, text, wanted) in [
        ("zoom", "zoom", true),
        ("zoom", "zoomed", false),
        ("zoom", "Zoom", false),
        ("zoom*", "zoomed", true),
        ("*", "", true),
        ("", "", true),
        ("", "a", false),
        ("?", "", false),
        ("?", "ж", true),
        ("??", "ж", false),
        ("*.pdf*", "report.pdf - viewer", true),
        ("*a*b", "a b a", false),
        ("*a*b", "a b a b", true),
        ("a*a", "a", false),
        ("***", "abc", true),
        ("a**?c", "abc", true),
    ] {
        assert_eq!(like(pattern, text), wanted, "{pattern:?} for {text:?}");
    }
}

#[test]
fn a_pattern_made_to_be_slow_still_ends() {
    let pattern = "*a".repeat(100) + "b";
    assert!(!like(&pattern, &"a".repeat(4000)));
}

#[test]
fn a_window_fits_one_match_line_in_full_and_no_exclude_line() {
    let rule = Rule {
        line: 1,
        matches: vec![
            Match {
                title: Some("Settings*".to_string()),
                ..app("zoom")
            },
            app("pavu*"),
        ],
        excludes: vec![titled("*secret*")],
        ..Rule::default()
    };
    assert!(fits(&rule, seen("zoom", "Settings - Audio")));
    assert!(!fits(&rule, seen("zoom", "Call")));
    assert!(fits(&rule, seen("pavucontrol", "")));
    assert!(!fits(&rule, seen("pavucontrol", "a secret one")));
    assert!(fits(&Rule::default(), seen("anything", "")));
}

#[test]
fn a_match_line_tells_dialogs_from_main_windows() {
    let dialogs = Match {
        dialog: Some(true),
        ..Match::default()
    };
    let rule = Rule {
        matches: vec![dialogs],
        ..Rule::default()
    };
    assert!(!fits(&rule, seen("a", "")));
    assert!(fits(
        &rule,
        Seen {
            dialog: true,
            ..seen("a", "")
        }
    ));
}

#[test]
fn every_rule_that_fits_counts_and_the_later_one_wins_setting_by_setting() {
    let rules = [
        Rule {
            wanted: Wanted {
                float: Some(true),
                place: Some(Place::Workspace(3)),
                ..Wanted::default()
            },
            ..Rule::default()
        },
        Rule {
            matches: vec![app("zoom")],
            wanted: Wanted {
                float: Some(false),
                pin: Some(true),
                ..Wanted::default()
            },
            ..Rule::default()
        },
        Rule {
            matches: vec![app("other")],
            wanted: Wanted {
                focus: Some(false),
                ..Wanted::default()
            },
            ..Rule::default()
        },
    ];
    let found = wanted(&rules, seen("zoom", ""));
    assert_eq!(
        found,
        Wanted {
            float: Some(false),
            place: Some(Place::Workspace(3)),
            pin: Some(true),
            ..Wanted::default()
        }
    );
}

#[test]
fn a_size_is_a_share_of_the_free_area_with_its_border_or_a_number_that_fits() {
    let size = |width, height, least, most| {
        let spot = Spot {
            size: Some((width, height)),
            position: None,
        };
        spot.length(ROOM, 2, least, most)
    };
    let (half, all) = (Length::Percent(50), Length::Percent(100));
    assert_eq!(size(half, all, LEAST, MOST), Some((496, 796)));
    let units = (Length::Units(640), Length::Units(480));
    assert_eq!(size(units.0, units.1, LEAST, MOST), Some((640, 480)));
    let huge = (Length::Units(16_384), Length::Units(900));
    assert_eq!(size(huge.0, huge.1, LEAST, MOST), Some((996, 796)));
    assert_eq!(size(units.0, units.1, (700, 1), MOST), Some((700, 480)));
    assert_eq!(size(units.0, units.1, LEAST, (600, 400)), Some((600, 400)));
    assert_eq!(Spot::default().length(ROOM, 2, LEAST, MOST), None);
}

#[test]
fn a_position_is_measured_from_the_edges_of_the_free_area() {
    let at = |across, down| {
        let spot = Spot {
            size: None,
            position: Some((across, down)),
        };
        spot.stand(ROOM, 2, (200, 100)).map(|rect| (rect.x, rect.y))
    };
    assert_eq!(at(Edge::Start(0), Edge::Start(10)), Some((102, 42)));
    assert_eq!(at(Edge::End(0), Edge::End(10)), Some((898, 718)));
    assert_eq!(at(Edge::Middle, Edge::Middle), Some((500, 380)));
    assert_eq!(Spot::default().stand(ROOM, 2, (200, 100)), None);
}

#[test]
fn a_spot_is_read_as_it_was_written() {
    let sizes = [
        None,
        Some((Length::Units(400), Length::Percent(50))),
        Some((Length::Percent(1), Length::Units(1))),
    ];
    let positions = [
        None,
        Some((Edge::Middle, Edge::End(20))),
        Some((Edge::Start(0), Edge::Middle)),
    ];
    for size in sizes {
        for position in positions {
            let spot = Spot { size, position };
            let written = spot.written();
            let words: Vec<&str> = written.split(' ').collect();
            assert_eq!(Spot::read(&words), Some(spot), "{written}");
        }
    }
    for bad in [
        "",
        "400",
        "400 - - -",
        "a b - -",
        "- - middle -",
        "- - left:3 middle",
        "- - - - -",
    ] {
        let words: Vec<&str> = bad.split(' ').collect();
        assert_eq!(Spot::read(&words), None, "{bad}");
    }
}

#[test]
fn a_look_changes_only_the_parts_it_names() {
    let gradient = Look {
        border: Border {
            focused: Shade { from: 1, to: 2 },
            other: Shade { from: 3, to: 4 },
            ..Border::I3
        },
        ..Look::I3
    };
    let look = |looks: Looks| over(&looks, gradient, Halo::GLOW);
    assert_eq!(look(Looks::default()), gradient);
    for (from, to, wanted) in [
        (None, None, Shade { from: 1, to: 2 }),
        (Some(7), None, Shade { from: 7, to: 7 }),
        (None, Some(8), Shade { from: 1, to: 8 }),
        (Some(7), Some(8), Shade { from: 7, to: 8 }),
    ] {
        let found = look(Looks {
            border: Some(BorderSetting {
                focused: from,
                focused_to: to,
                ..BorderSetting::default()
            }),
            ..Looks::default()
        });
        assert_eq!(found.border.focused, wanted);
        assert_eq!(found.border.other, gradient.border.other);
        assert_eq!(found.border.width, gradient.border.width);
    }
    let found = look(Looks {
        opacity: Some(OpacitySetting {
            unfocused: Some(50),
            ..OpacitySetting::default()
        }),
        ..Looks::default()
    });
    assert_eq!((found.opacity.focused, found.opacity.other), (100, 50));
    assert_eq!(found.border, gradient.border);
}

#[test]
fn a_shadow_line_changes_the_shadow_there_is_or_starts_the_usual_one() {
    let has = Halo {
        size: 9,
        color: 0x8011_2233,
        x: 1,
        y: 2,
    };
    let part = HaloSetting::default();
    for (looks, over_one, over_none) in [
        (part, has, Halo::NONE),
        (
            HaloSetting { x: Some(5), ..part },
            Halo { x: 5, ..has },
            Halo {
                x: 5,
                ..Halo::SHADOW
            },
        ),
        (
            HaloSetting {
                color: Some(0xffaa_bbcc),
                ..part
            },
            Halo {
                color: 0x80aa_bbcc,
                ..has
            },
            Halo {
                color: 0x66aa_bbcc,
                ..Halo::SHADOW
            },
        ),
        (
            HaloSetting {
                strength: Some(100),
                ..part
            },
            Halo {
                color: 0xff11_2233,
                ..has
            },
            Halo {
                color: 0xff00_0000,
                ..Halo::SHADOW
            },
        ),
        (
            HaloSetting {
                size: Some(0),
                x: Some(5),
                ..part
            },
            Halo::NONE,
            Halo::NONE,
        ),
    ] {
        assert_eq!(halo(Some(looks), has, Halo::SHADOW), over_one, "{looks:?}");
        assert_eq!(
            halo(Some(looks), Halo::NONE, Halo::SHADOW),
            over_none,
            "{looks:?}"
        );
    }
}

#[test]
fn all_rules_that_fit_give_a_look_and_a_later_one_wins_part_by_part() {
    let rule = |pattern: Match, looks: Looks| Rule {
        matches: vec![pattern],
        looks,
        ..Rule::default()
    };
    let mut settings = Settings::i3(Vec::new());
    settings.rules = vec![
        rule(
            app("zoom"),
            Looks {
                border: Some(crate::tests::of_width(4)),
                corners: Some(1),
                ..Looks::default()
            },
        ),
        rule(
            titled("Call*"),
            Looks {
                corners: Some(2),
                dim: Some(7),
                ..Looks::default()
            },
        ),
        rule(
            app("mpv"),
            Looks {
                border: Some(crate::tests::of_width(9)),
                ..Looks::default()
            },
        ),
    ];
    let parts = |app_id: &str, title: &str| {
        let look = look(&settings, seen(app_id, title));
        (look.border.width, look.corners, look.dimming)
    };
    assert_eq!(parts("zoom", "Call with Ann"), (4, 2, 7));
    assert_eq!(parts("zoom", "Chat"), (4, 1, 0));
    assert_eq!(parts("foot", "vim"), (2, CORNERS, 0));
}
