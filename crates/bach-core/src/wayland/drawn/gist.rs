use std::sync::Arc;

use bach_model::{Part, WindowId};
use smithay::backend::renderer::Color32F;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::utils::{Buffer, Logical, Physical, Point, Rectangle, Size, Transform};

use super::super::changed::Changes;
use super::panes::reaches;
use super::{
    Around, At, Behind, By, Capture, Clip, Closed, Cut, Edge, Onto, Paint, Picture, Sheet, Source,
    outlined,
};

const TEXELS_BESIDE: f64 = 1.5;

type Area = Rectangle<i32, Physical>;

#[derive(Debug)]
pub struct Gist(Vec<One>);

impl PartialEq for Gist {
    fn eq(&self, other: &Gist) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| a.is(b))
    }
}

#[derive(Debug)]
struct One {
    how: How,
    given: u64,
    lies: Lies,
    changes: Arc<Changes>,
}

#[derive(Clone, Copy, Debug)]
enum Lies {
    Nowhere,
    Anywhere,
    At {
        whole: Area,
        seen: Area,
        turn: Transform,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum Who<'a> {
    Surface(&'a ObjectId),
    Arrow,
    Border(Option<WindowId>),
    Halo(Option<WindowId>),
    Backdrop(Option<Part>),
    Shade,
    Leaving,
}

#[derive(Debug, PartialEq)]
enum What {
    Surface(ObjectId),
    Arrow(u64),
    Border(Edge),
    Halo(Around),
    Backdrop(Behind),
    Closed(Closed),
    Beneath(WindowId, Behind),
    Old(WindowId),
    Shade(Color32F),
}

#[derive(Debug, PartialEq)]
struct How {
    what: What,
    at: At,
    nudge: Point<f64, Logical>,
    exact: Option<Rectangle<f64, Logical>>,
    stretched: Option<Rectangle<f64, Logical>>,
    moves: bool,
    size: Size<f64, Logical>,
    part: Option<Rectangle<f64, Buffer>>,
    cut: Option<Cut>,
    last: Option<Cut>,
    sheet: Option<Sheet>,
    clip: Option<Clip>,
    share: f32,
    turn: Transform,
    counted: bool,
    wallpaper: bool,
    capture: Capture,
    opaque: Vec<Rectangle<i32, Logical>>,
}

impl Gist {
    pub fn of(pictures: &[Picture], onto: &Onto) -> Gist {
        let ones = pictures.iter().map(|picture| One {
            how: How::of(picture),
            given: picture.given,
            lies: Lies::of(picture, onto),
            changes: picture.changes.clone(),
        });
        Gist(
            ones.filter(|one| !matches!(one.lies, Lies::Nowhere))
                .collect(),
        )
    }

    pub fn holds_an_old_look(&self) -> bool {
        let mut all = self.0.iter();
        all.any(|one| matches!(one.how.what, What::Old(_)))
    }

    pub fn changed_since(&self, earlier: &Gist, onto: &Onto) -> Option<Area> {
        let same = |(new, old): &(&One, &One)| new.who() == old.who();
        let front = self.0.iter().zip(&earlier.0).take_while(same).count();
        let (new, old) = (self.0.get(front..)?, earlier.0.get(front..)?);
        let back = new.iter().rev().zip(old.iter().rev());
        let back = back.take_while(same).count();
        let mut touched = Touched::default();
        let pairs = self.0.iter().zip(&earlier.0).take(front);
        let last = new.iter().rev().zip(old.iter().rev()).take(back);
        for (new, old) in pairs.chain(last).filter(|(new, old)| !new.is(old)) {
            if new.how == old.how {
                touched.adds(new, new.part_since(old.given));
            } else {
                touched.adds(new, new.lies);
                touched.adds(old, old.lies);
            }
        }
        for one in new
            .iter()
            .rev()
            .skip(back)
            .chain(old.iter().rev().skip(back))
        {
            touched.adds(one, one.lies);
        }
        let blurs = self.0.iter().any(One::is_blurred);
        if touched.everywhere || (touched.wallpaper && blurs) {
            return None;
        }
        let area = touched.area.unwrap_or_default();
        Some(with_all_it_reaches(area, self.reaches(onto)))
    }

    fn reaches(&self, onto: &Onto) -> Vec<Area> {
        let looks = self
            .0
            .iter()
            .filter_map(|one| match (&one.how.what, one.lies) {
                (What::Backdrop(behind), Lies::At { seen, .. }) => Some((*behind, seen)),
                _ => None,
            });
        reaches(looks, onto)
    }
}

#[derive(Default)]
struct Touched {
    area: Option<Area>,
    everywhere: bool,
    wallpaper: bool,
}

impl Touched {
    fn adds(&mut self, one: &One, lies: Lies) {
        self.wallpaper |= one.how.wallpaper;
        match lies {
            Lies::Nowhere => {}
            Lies::Anywhere => self.everywhere = true,
            Lies::At { seen, .. } => {
                self.area = Some(self.area.map_or(seen, |area| area.merge(seen)));
            }
        }
    }
}

fn with_all_it_reaches(mut area: Area, mut others: Vec<Area>) -> Area {
    while let Some(at) = others.iter().position(|other| other.overlaps(area)) {
        area = area.merge(others.swap_remove(at));
    }
    area
}

impl Lies {
    fn of(picture: &Picture, onto: &Onto) -> Lies {
        let placed = outlined(picture, Paint::Texture(()));
        let clipped = placed.clipped(onto);
        let square = |around: Area| {
            clipped.within(around, around).map(|seen| Lies::At {
                whole: around,
                seen: Rectangle::new(around.loc + seen.loc, seen.size),
                turn: Transform::Normal,
            })
        };
        let lies = match (&picture.source, &picture.cut) {
            (Source::Closed(_) | Source::Beneath(..) | Source::Old(..), _) => Some(Lies::Anywhere),
            (Source::Backdrop(behind), _) if behind.by == By::Overruled => None,
            _ if picture.moves => Some(Lies::Anywhere),
            (Source::Surface(..) | Source::Arrow(_) | Source::Shade(_), _) => {
                placed.stands(&clipped).map(|(whole, seen)| Lies::At {
                    whole,
                    seen: Rectangle::new(whole.loc + seen.loc, seen.size),
                    turn: placed.turned(onto),
                })
            }
            (Source::Border(edge), Some(cut)) => square(onto.ring(cut, edge).around()),
            (Source::Halo(around), Some(cut)) => square(onto.soft(cut, around).around()),
            (Source::Border(_) | Source::Halo(_), None) => None,
            (Source::Backdrop(behind), _) => placed.lies_behind(behind, onto).and_then(square),
        };
        lies.unwrap_or(Lies::Nowhere)
    }
}

impl One {
    fn is(&self, other: &One) -> bool {
        self.given == other.given && self.how == other.how
    }

    fn who(&self) -> Who<'_> {
        let window = self.how.cut.map(|cut| cut.of);
        match &self.how.what {
            What::Surface(surface) => Who::Surface(surface),
            What::Arrow(_) => Who::Arrow,
            What::Border(_) => Who::Border(window),
            What::Halo(_) => Who::Halo(window),
            What::Backdrop(behind) => Who::Backdrop(behind.who),
            What::Shade(_) => Who::Shade,
            What::Closed(_) | What::Beneath(..) | What::Old(_) => Who::Leaving,
        }
    }

    fn is_blurred(&self) -> bool {
        matches!(self.how.what, What::Backdrop(behind) if behind.by != By::Overruled)
    }

    fn part_since(&self, given: u64) -> Lies {
        let Lies::At { whole, seen, turn } = self.lies else {
            return self.lies;
        };
        let size = self.changes.size().filter(|_| self.how.clip.is_none());
        let Some((size, parts)) = size.zip(self.changes.since(given)) else {
            return self.lies;
        };
        let of = self.how.part;
        let of = of.unwrap_or_else(|| Rectangle::from_size(size).to_f64());
        let upright = turn.transform_size(of.size);
        let across = f64::from(whole.size.w) / upright.w;
        let down = f64::from(whole.size.h) / upright.h;
        let within = Rectangle::new(seen.loc - whole.loc, seen.size);
        let shown = parts.iter().filter_map(|part| {
            let part = part.to_f64();
            let corner = |at| turn.transform_point_in(at - of.loc, &of.size);
            let (one, other) = (corner(part.loc), corner(part.loc + part.size));
            let part = Rectangle::<f64, Buffer>::from_extremities(
                (one.x.min(other.x), one.y.min(other.y)),
                (one.x.max(other.x), one.y.max(other.y)),
            );
            let reached = |at: f64, long: f64, by: f64, from: i32, side: i32| {
                let (least, most) = (f64::from(from), f64::from(from) + f64::from(side));
                let first = ((at - TEXELS_BESIDE) * by).floor() - 1.0;
                let last = ((at + long + TEXELS_BESIDE) * by).ceil() + 1.0;
                let (first, last) = (first.max(least), last.min(most));
                (first < last).then_some((first as i32, last as i32))
            };
            let (x, y) = (within.loc.x, within.loc.y);
            let (left, right) = reached(part.loc.x, part.size.w, across, x, within.size.w)?;
            let (top, bottom) = reached(part.loc.y, part.size.h, down, y, within.size.h)?;
            Some(Rectangle::new(
                whole.loc + Point::from((left, top)),
                Size::from((right - left, bottom - top)),
            ))
        });
        shown
            .reduce(Rectangle::merge)
            .map_or(Lies::Nowhere, |seen| Lies::At { whole, seen, turn })
    }
}

impl How {
    fn of(picture: &Picture) -> How {
        let Picture {
            source,
            at,
            nudge,
            exact,
            stretched,
            moves,
            size,
            part,
            cut,
            last,
            sheet,
            clip,
            share,
            turn,
            given: _,
            changes: _,
            counted,
            wallpaper,
            capture,
            opaque,
        } = picture;
        How {
            what: match source {
                Source::Surface(surface, _) => What::Surface(surface.id()),
                Source::Arrow(arrow) => What::Arrow(arrow.id),
                Source::Border(edge) => What::Border(*edge),
                Source::Halo(around) => What::Halo(*around),
                Source::Backdrop(behind) => What::Backdrop(*behind),
                Source::Closed(closed) => What::Closed(*closed),
                Source::Beneath(of, behind) => What::Beneath(*of, *behind),
                Source::Old(of, _) => What::Old(*of),
                Source::Shade(color) => What::Shade(*color),
            },
            at: *at,
            nudge: *nudge,
            exact: *exact,
            stretched: *stretched,
            moves: *moves,
            size: *size,
            part: *part,
            cut: *cut,
            last: *last,
            sheet: *sheet,
            clip: *clip,
            share: *share,
            turn: *turn,
            counted: *counted,
            wallpaper: *wallpaper,
            capture: *capture,
            opaque: opaque.clone(),
        }
    }
}
