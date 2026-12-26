use super::json;
use crate::wayland::WindowTold;

pub const WINDOWS_MOST: usize = 200;

pub fn line(windows: &[WindowTold]) -> String {
    let mut line = String::new();
    json::object(&mut line, |object| {
        object.list("windows", |list| {
            for window in windows.iter().take(WINDOWS_MOST) {
                list.object(|object| {
                    object.text("identifier", Some(&window.identifier));
                    object.text("title", Some(&window.title));
                    object.text("app", Some(&window.app));
                    object.maybe("seen", window.seen, |object, seen| {
                        object.number("x", Some(seen.at.x));
                        object.number("y", Some(seen.at.y));
                        object.number("width", Some(seen.size.width));
                        object.number("height", Some(seen.size.height));
                    });
                    object.yes("active", window.active);
                });
            }
        });
        let more = windows.len().saturating_sub(WINDOWS_MOST);
        object.count("more_windows", more);
    });
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::spoken::ANSWER_LONGEST;
    use bach_model::{Point, Rect, Size};

    fn window(title: &str) -> WindowTold {
        WindowTold {
            identifier: "9f3c61d2-2".to_string(),
            title: title.to_string(),
            app: "org.notes".to_string(),
            seen: None,
            active: false,
        }
    }

    #[test]
    fn a_window_is_told_with_its_place_or_without_one() {
        let seen = Rect {
            at: Point { x: -5, y: 24 },
            size: Size {
                width: 960,
                height: 1056,
            },
        };
        let shown = WindowTold {
            seen: Some(seen),
            active: true,
            ..window("a \"b\"")
        };
        assert_eq!(
            line(&[shown, window("Mail")]),
            concat!(
                r#"{"windows":[{"identifier":"9f3c61d2-2","title":"a \"b\"","app":"org.notes","#,
                r#""seen":{"x":-5,"y":24,"width":960,"height":1056},"active":true},"#,
                r#"{"identifier":"9f3c61d2-2","title":"Mail","app":"org.notes","seen":null,"active":false}],"#,
                r#""more_windows":0}"#,
                "\n"
            )
        );
    }

    #[test]
    fn as_many_windows_as_are_told_fit_into_an_answer_whatever_their_titles() {
        for longest in ["\"".repeat(1024), "\u{2028}".repeat(341)] {
            let one = WindowTold {
                app: longest.clone(),
                ..window(&longest)
            };
            let line = line(&vec![one; WINDOWS_MOST + 3]);
            assert!(line.len() <= ANSWER_LONGEST, "{}", line.len());
            assert!(line.ends_with("],\"more_windows\":3}\n"));
        }
    }
}
