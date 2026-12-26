use super::*;

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(ToString::to_string).collect()
}

#[test]
fn the_flags_are_read_and_anything_else_is_refused() {
    assert_eq!(Flags::read(&[]).unwrap(), Flags::default());
    assert_eq!(
        Flags::read(&words("--hold 600 --break-after 3 --quiet")).unwrap(),
        Flags {
            hold: Some(Duration::from_millis(600)),
            break_after: Some(3),
            quiet: true,
            busy: false,
            report: None,
        }
    );
    assert!(Flags::read(&words("--hold")).is_err());
    assert!(Flags::read(&words("--hold soon")).is_err());
    assert!(Flags::read(&words("--fast")).is_err());
    assert_eq!(
        Flags::read(&words("--report /run/told")).unwrap().report,
        Some(std::path::PathBuf::from("/run/told"))
    );
    assert!(Flags::read(&words("--report")).is_err());
    assert!(Flags::read(&words("--busy")).unwrap().busy);
}

#[test]
fn windows_stand_side_by_side_on_the_first_screen() {
    let left = Spot {
        x: 0,
        y: 0,
        width: 1024,
        height: 768,
    };
    let right = Spot {
        x: 1024,
        y: 0,
        width: 800,
        height: 600,
    };
    assert_eq!(first_screen(&[right, left]), left);
    assert_eq!(
        side_by_side(left, 2),
        [
            Spot {
                x: 0,
                y: 0,
                width: 512,
                height: 768
            },
            Spot {
                x: 512,
                y: 0,
                width: 512,
                height: 768
            }
        ]
    );
    assert!(side_by_side(left, 0).is_empty());
    let narrow = Spot { width: 1, ..left };
    assert!(side_by_side(narrow, 3).iter().all(|spot| spot.width == 1));
    assert_eq!(first_screen(&[]).width, 640);
}

#[test]
fn the_lines_say_the_round_and_what_was_told() {
    assert_eq!(
        round_line(7, "manage", 2, 1),
        "wayland-wm: round 7 manage windows 2 outputs 1"
    );
    assert_eq!(
        told_line(
            &[(1, 1), (512, 768)],
            &[Spot {
                x: 0,
                y: 0,
                width: 1024,
                height: 768
            }]
        ),
        "wayland-wm: told windows [1x1 512x768] outputs [1024x768+0+0]"
    );
    assert_eq!(
        told_line(&[], &[]),
        "wayland-wm: told windows [] outputs []"
    );
}

#[test]
fn a_told_line_is_read_back() {
    let line = told_line(
        &[(1, 1), (1, 1)],
        &[Spot {
            x: 0,
            y: 0,
            width: 1024,
            height: 768,
        }],
    );
    assert_eq!(
        told(&line),
        Some((
            vec!["1x1".to_string(), "1x1".to_string()],
            vec!["1024x768+0+0".to_string()]
        ))
    );
    assert_eq!(
        told("wayland-wm: told windows [] outputs []"),
        Some((vec![], vec![]))
    );
    assert_eq!(told("wayland-wm: round 1 manage windows 0 outputs 1"), None);
}

#[test]
fn a_round_line_is_read_back() {
    assert_eq!(
        round(&round_line(7, "manage", 2, 1)),
        Some(Round {
            number: 7,
            kind: "manage".to_string(),
            windows: 2,
            outputs: 1,
        })
    );
    assert_eq!(round("wayland-wm: round 7 manage windows 2"), None);
    assert_eq!(
        round("wayland-wm: round 7 manage outputs 2 windows 1"),
        None
    );
    assert_eq!(
        round("wayland-wm: round 7 manage windows 2 outputs 1 more"),
        None
    );
    assert_eq!(round("wayland-wm: told windows [] outputs []"), None);
}

#[test]
fn a_screen_line_names_the_monitor_and_what_it_was_told() {
    let line = screen_line("DEL-U2720Q-7XYZ", "held");
    assert_eq!(screen(&line), Some(("DEL-U2720Q-7XYZ", "held")));
    assert_eq!(screen("wayland-wm: round 1"), None);
    assert_eq!(identified(""), "new");
    assert_eq!(identified("port:DP-2"), "renamed");
}
