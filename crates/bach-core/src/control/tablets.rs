use bach_model::{Point, Rect, Size, Turn};

use super::changing::whole;
use super::json::Object;
use super::state::UPRIGHT;
use super::turn;
use crate::adapter::driver::turn_as_written;
use crate::wayland::TabletTold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Active,
    Area(u64, Option<Rect>),
    Turned(Turn),
    Keep,
    Revert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    pub monitor: Option<u64>,
    pub name: String,
    pub part: Option<Rect>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tablets {
    pub all: Vec<TabletTold>,
    pub turned: Turn,
    pub area: Option<Area>,
    pub kept: bool,
}

pub fn asked(line: &str) -> Option<Asked> {
    let words: Vec<&str> = line.split(' ').collect();
    match words.as_slice() {
        ["area", "active"] => Some(Asked::Active),
        ["area", monitor] => Some(Asked::Area(whole(monitor)?, None)),
        ["area", monitor, x, y, width, height] => {
            let number = |word: &str, name: &str| {
                bach_config::coordinate_written(word.strip_prefix(name)?.strip_prefix('=')?)
            };
            let side = |word, name| u32::try_from(number(word, name)?).ok();
            let part = Rect {
                at: Point {
                    x: number(x, "x")?,
                    y: number(y, "y")?,
                },
                size: Size {
                    width: side(width, "width")?,
                    height: side(height, "height")?,
                },
            };
            Some(Asked::Area(whole(monitor)?, Some(part)))
        }
        ["turned", word] => turn(word).map(Asked::Turned),
        ["keep"] => Some(Asked::Keep),
        ["revert"] => Some(Asked::Revert),
        _ => None,
    }
}

impl Tablets {
    pub(super) fn told(&self, object: &mut Object<'_>) {
        object.list("all", |list| {
            for tablet in &self.all {
                list.object(|object| {
                    object.text("name", Some(&tablet.name));
                    object.number("width_um", tablet.sides_um.map(|sides| sides.0));
                    object.number("height_um", tablet.sides_um.map(|sides| sides.1));
                });
            }
        });
        object.text("turned", turn_as_written(self.turned).or(Some(UPRIGHT)));
        object.maybe("area", self.area.as_ref(), |object, area| {
            object.number("monitor", area.monitor);
            object.text("name", Some(&area.name));
            object.maybe("part", area.part, |object, part| {
                object.number("x", Some(part.at.x));
                object.number("y", Some(part.at.y));
                object.number("width", Some(part.size.width));
                object.number("height", Some(part.size.height));
            });
        });
        object.yes("kept", self.kept);
    }
}
