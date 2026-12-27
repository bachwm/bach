use crate::map::FRAME;

const TALLEST: f64 = 30.0;
const SMALLEST: f64 = 16.0;
const ICON: f64 = 16.0;
const TILE_INSET: f64 = 5.0;
const VIEW_LINES: (f64, f64) = (1.0, 2.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub radius: f64,
    pub spacing: f64,
    pub icon: f64,
    pub height: Option<f64>,
    pub edge: f64,
    pub separator: Option<char>,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape {
            radius: 8.0,
            spacing: 6.0,
            icon: ICON,
            height: None,
            edge: 1.5,
            separator: None,
        }
    }
}

impl Shape {
    pub fn read<'a>(value: impl Fn(&str) -> Option<&'a str>) -> (Shape, Vec<String>) {
        let mut troubles = Vec::new();
        let mut number = |key: &str, least: f64, most: f64| {
            let written = value(key)?.trim();
            let number = written.parse().ok();
            let number = number.filter(|number| (least..=most).contains(number));
            if number.is_none() {
                troubles.push(format!(
                    "`{key}` is a number from {least} to {most}, and not {written}; the usual one counts"
                ));
            }
            number
        };
        let usual = Shape::default();
        let shape = Shape {
            radius: number("radius", 0.0, 50.0).unwrap_or(usual.radius),
            spacing: number("spacing", 0.0, 50.0).unwrap_or(usual.spacing),
            icon: number("icon-size", 8.0, 64.0).unwrap_or(usual.icon),
            height: number("height", SMALLEST, 100.0),
            edge: number("edge", 0.0, 8.0).unwrap_or(usual.edge),
            separator: value("separator").and_then(|written| {
                let written = written.trim();
                let mut letters = written.chars();
                let one = letters.next().filter(|_| letters.next().is_none());
                if one.is_none() && !written.is_empty() {
                    troubles.push(format!(
                        "`separator` is one character, and not {written}; there is none"
                    ));
                }
                one
            }),
        };
        (shape, troubles)
    }

    pub fn tall(&self, bar: f64) -> f64 {
        let usual = (bar - 2.0 * FRAME).clamp(SMALLEST, TALLEST);
        self.height.map_or(usual, |height| height.min(bar))
    }

    pub fn wider(&self) -> f64 {
        self.icon / ICON
    }

    pub fn tile(&self) -> f64 {
        self.icon + 6.0
    }

    pub fn cell(&self) -> f64 {
        self.icon + 8.0
    }

    pub fn down(&self, height: f64) -> (f64, f64) {
        let usual = TILE_INSET * height / TALLEST;
        let inset = (usual - (self.icon - ICON).max(0.0) / 2.0).max(1.0);
        (inset, height - inset)
    }

    pub fn tile_radius(&self) -> f64 {
        self.radius / 2.0
    }

    pub fn edge_in(&self, height: f64) -> f64 {
        self.edge.min(height / 4.0)
    }

    pub fn view_line(&self) -> f64 {
        self.edge.clamp(VIEW_LINES.0, VIEW_LINES.1)
    }

    pub fn view_inset(&self, height: f64) -> f64 {
        (self.edge_in(height) - 0.5).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(written: &[(&str, &'static str)]) -> (Shape, Vec<String>) {
        Shape::read(|key| written.iter().find(|one| one.0 == key).map(|one| one.1))
    }

    #[test]
    fn each_setting_changes_its_part_and_the_rest_stays_as_it_was() {
        assert_eq!(read(&[]), (Shape::default(), Vec::new()));
        let (shape, troubles) = read(&[
            ("radius", "0\n"),
            ("spacing", "2"),
            ("icon-size", " 20 "),
            ("height", "24"),
            ("edge", "2.5"),
            ("separator", ":\n"),
        ]);
        assert!(troubles.is_empty(), "{troubles:?}");
        let expected = Shape {
            radius: 0.0,
            spacing: 2.0,
            icon: 20.0,
            height: Some(24.0),
            edge: 2.5,
            separator: Some(':'),
        };
        assert_eq!(shape, expected);
        let one = read(&[("spacing", "0")]).0;
        assert_eq!((one.spacing, one.radius), (0.0, Shape::default().radius));
    }

    #[test]
    fn the_file_for_waybar_shows_each_setting_with_its_usual_value() {
        const SHOWN: &str = include_str!("../../../share/bach/waybar/widget.jsonc");
        let shown = |key: &str| {
            let start = format!("// \"{key}\": ");
            let mut lines = SHOWN.lines().map(str::trim);
            let line = lines.find_map(|line| line.strip_prefix(&start))?;
            Some(line.trim_end_matches(',').trim_matches('"'))
        };
        for key in [
            "radius",
            "spacing",
            "icon-size",
            "height",
            "edge",
            "separator",
        ] {
            assert!(shown(key).is_some(), "{key}");
        }
        let written = Shape {
            height: Some(TALLEST),
            ..Shape::default()
        };
        assert_eq!(Shape::read(shown), (written, Vec::new()));
    }

    #[test]
    fn a_value_without_sense_is_named_and_costs_nothing_else() {
        for senseless in ["-1", "51", "wide", "", "\"4\"", "NaN", "inf", "[4]", "null"] {
            let (shape, troubles) = read(&[("radius", senseless), ("edge", "3")]);
            assert_eq!(shape.radius, Shape::default().radius, "{senseless}");
            assert_eq!(shape.edge, 3.0);
            let [trouble] = troubles.as_slice() else {
                panic!("{troubles:?}");
            };
            assert!(trouble.contains("`radius`") && trouble.contains("0 to 50"));
            assert!(trouble.contains(senseless));
        }
        let (shape, troubles) = read(&[("separator", "::")]);
        assert_eq!((shape, troubles.len()), (Shape::default(), 1));
        let (shape, troubles) = read(&[("height", "15"), ("icon-size", "65")]);
        assert_eq!((shape, troubles.len()), (Shape::default(), 2));
    }

    #[test]
    fn a_height_is_kept_unless_the_bar_is_lower() {
        let usual = Shape::default();
        assert_eq!(usual.tall(38.0), 30.0);
        assert_eq!(usual.tall(30.0), 22.0);
        let own = Shape {
            height: Some(24.0),
            ..usual
        };
        assert_eq!(own.tall(38.0), 24.0);
        assert_eq!(own.tall(24.0), 24.0);
        assert_eq!(own.tall(20.0), 20.0);
    }

    #[test]
    fn the_frame_of_a_row_stays_inside_the_edge_and_is_never_gone() {
        let frame = |edge: f64, height: f64| {
            let shape = Shape {
                edge,
                ..Shape::default()
            };
            (shape.view_line(), shape.view_inset(height))
        };
        assert_eq!(frame(1.5, 30.0), (1.5, 1.0));
        assert_eq!(frame(0.0, 30.0), (1.0, 1.0));
        assert_eq!(frame(6.0, 30.0), (2.0, 5.5));
        assert_eq!(frame(8.0, 16.0), (2.0, 3.5));
    }

    #[test]
    fn a_large_icon_gets_a_higher_tile_within_the_box() {
        let icon = |icon: f64| Shape {
            icon,
            ..Shape::default()
        };
        assert_eq!(icon(16.0).down(30.0), (5.0, 25.0));
        assert_eq!(icon(12.0).down(30.0), (5.0, 25.0));
        assert_eq!(icon(22.0).down(30.0), (2.0, 28.0));
        assert_eq!(icon(40.0).down(30.0), (1.0, 29.0));
    }
}
