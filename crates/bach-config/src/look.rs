use std::path::{Component, PathBuf};

use crate::syntax::{Node, Value};
use crate::{Error, Errors, examine_as, leaf, version_first};

pub const MAX_PATH_BYTES: usize = 4096;

const BACKGROUND: &str = "`background` takes the path of one picture in quotes, from the root or from your home folder, as in `background \"~/pictures/lake.jpg\"`";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub background: Option<Named>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    FromTheRoot(PathBuf),
    FromHome(PathBuf),
}

pub fn read(bytes: &[u8]) -> Result<Look, Vec<Error>> {
    examine_as(bytes, look).0
}

fn named(value: &Value) -> Option<Named> {
    let Value::Text(text) = value else {
        return None;
    };
    if text.len() > MAX_PATH_BYTES || text.contains(char::is_control) || text.ends_with('/') {
        return None;
    }
    if let Some(inside) = text.strip_prefix("~/") {
        let inside = PathBuf::from(inside);
        let begins = inside.components().next();
        return matches!(begins, Some(Component::Normal(_))).then_some(Named::FromHome(inside));
    }
    let path = PathBuf::from(text);
    (path.is_absolute() && path.file_name().is_some()).then_some(Named::FromTheRoot(path))
}

fn look(nodes: &[Node], errors: &mut Errors<'_>) -> Look {
    let mut look = Look::default();
    let mut first = None;
    for node in version_first(nodes, errors) {
        if node.name != "background" {
            errors.add(
                node.at,
                format!(
                    "`lock.kdl` knows no setting `{}`; it holds `background`",
                    node.name
                ),
            );
            continue;
        }
        if let Some(first) = first {
            errors.again(node.at, first, |earlier| {
                format!("`background` is given twice; the first time is on line {earlier}")
            });
            continue;
        }
        first = Some(node.at);
        look.background = leaf(node, BACKGROUND, errors, named);
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    fn background(line: &str) -> Result<Option<Named>, Vec<Error>> {
        read(format!("version 1\n{line}\n").as_bytes()).map(|look| look.background)
    }

    #[test]
    fn a_file_without_a_background_is_the_built_in_look() {
        assert_eq!(read(b"version 1\n"), Ok(Look::default()));
    }

    #[test]
    fn a_background_is_named_from_the_root_or_from_the_home_folder() {
        assert_eq!(
            background(r#"background "/usr/share/lake.png""#),
            Ok(Some(Named::FromTheRoot("/usr/share/lake.png".into())))
        );
        assert_eq!(
            background(r#"background "~/pictures/a lake.jpg""#),
            Ok(Some(Named::FromHome("pictures/a lake.jpg".into())))
        );
    }

    #[test]
    fn what_names_no_single_picture_is_a_mistake_and_says_where() {
        let long = format!("background \"/{}\"", "x".repeat(MAX_PATH_BYTES));
        for line in [
            "background",
            "background lake",
            "background 7",
            r#"background "lake.png""#,
            r#"background """#,
            r#"background "/""#,
            r#"background "~/""#,
            r#"background "~//etc/lake.png""#,
            r#"background "~kim/lake.png""#,
            r#"background "/pictures/""#,
            r#"background "/a.png" "/b.png""#,
            r#"background "/a.png" { blur 3 }"#,
            r#"background "/a\nb.png""#,
            "blur 7",
            "background \"/a.png\"\nbackground \"/b.png\"",
            &long,
        ] {
            let errors = background(line).expect_err(line);
            let at = if line.contains("b.png\"") && line.contains('\n') {
                3
            } else {
                2
            };
            assert_eq!(errors.first().map(|error| error.line), Some(at), "{line}");
        }
        assert!(read(b"").is_err());
        assert!(read(b"version 2\n").is_err());
    }
}
