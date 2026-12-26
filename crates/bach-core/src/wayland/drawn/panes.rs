use bach_model::Part;
use smithay::backend::renderer::Texture;
use smithay::utils::{Physical, Point, Rectangle, Size};

use super::super::edged::{Blurred, Edges, Spares, on_the_grid, room_to_blur};
use super::super::rounded::Round;
use super::{Behind, Imported, Onto, Paint};

const REACHES: f64 = 3.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pane {
    size: f64,
    who: Option<Part>,
    over: Rectangle<i32, Physical>,
}

impl Pane {
    fn is_of<T>(&self, picture: &Imported<T>) -> bool {
        let window = picture.cut.map(|cut| cut.of);
        matches!(self.who, Some(Part::Window(id)) if window == Some(id))
    }

    fn around(&self, onto: &Onto) -> Option<(Rectangle<i32, Physical>, f64)> {
        let spread = self.size * onto.scale;
        let reach = (spread * REACHES).ceil() as i32;
        let corner = self.over.loc - Point::from((reach, reach));
        let around = Rectangle::new(corner, self.over.size + Size::from((2 * reach, 2 * reach)));
        let shown = onto.everywhere().shown();
        let around = around.intersection(shown)?;
        Some((on_the_grid(around, shown, spread), spread))
    }
}

pub(super) fn reaches(
    looks: impl Iterator<Item = (Behind, Rectangle<i32, Physical>)>,
    onto: &Onto,
) -> Vec<Rectangle<i32, Physical>> {
    let mut panes: Vec<Pane> = Vec::new();
    for (behind, seen) in looks.filter(|(behind, _)| behind.real) {
        match panes.iter_mut().find(|pane| pane.who == behind.who) {
            Some(pane) => pane.over = pane.over.merge(seen),
            None => panes.push(Pane {
                size: behind.size,
                who: behind.who,
                over: seen,
            }),
        }
    }
    let around = panes.iter().filter_map(|pane| pane.around(onto));
    around.map(|(area, _)| area).collect()
}

struct Asked {
    at: usize,
    pane: Pane,
    parts: Vec<(Rectangle<i32, Physical>, Round)>,
}

struct Made<T> {
    who: Option<Part>,
    seen: Option<Blurred<T>>,
}

pub(super) struct Panes<'a, T> {
    spares: &'a mut Spares<T>,
    whole: Size<i32, Physical>,
    canvas: Option<T>,
    made: Option<Made<T>>,
    lacks: bool,
    read: bool,
}

pub(super) fn looks_through<T: Texture + Clone>(
    ready: &mut [Imported<T>],
    most: u64,
    onto: &Onto,
) -> bool {
    let mut asked: Vec<Asked> = Vec::new();
    for (at, picture) in ready.iter().enumerate() {
        let Paint::Backdrop(behind) = &picture.paint else {
            continue;
        };
        let dst = picture.lies_behind(behind, onto);
        let Some(dst) = dst.filter(|_| behind.real) else {
            continue;
        };
        match asked.iter_mut().find(|one| one.pane.who == behind.who) {
            Some(one) => {
                one.pane.over = one.pane.over.merge(dst);
                one.parts.push((dst, picture.shaped(dst, onto)));
            }
            None => asked.push(Asked {
                at,
                pane: Pane {
                    size: behind.size,
                    who: behind.who,
                    over: dst,
                },
                parts: vec![(dst, picture.shaped(dst, onto))],
            }),
        }
    }
    asked.retain(|Asked { at, pane, parts }| {
        let below = ready.get(..*at).unwrap_or_default();
        below
            .iter()
            .any(|picture| !pane.is_of(picture) && picture.lies_under(parts, onto))
    });
    let mut left = most;
    let mut panes: Vec<Pane> = Vec::with_capacity(asked.len());
    let mut all = true;
    for Asked { pane, .. } in asked.iter().rev() {
        let room = pane
            .around(onto)
            .map(|(area, spread)| room_to_blur(area, spread));
        if let Some(rest) = room.and_then(|room| left.checked_sub(room)) {
            left = rest;
            panes.push(*pane);
        } else {
            all = false;
        }
    }
    for picture in ready {
        if let Paint::Backdrop(behind) = &picture.paint
            && let Some(pane) = panes.iter().find(|pane| pane.who == behind.who)
        {
            picture.fixed = picture.lies_behind(behind, onto);
            picture.paint = Paint::Pane(*pane);
        }
    }
    all
}

impl<'a, T: Texture + Clone> Panes<'a, T> {
    pub(super) fn of(spares: &'a mut Spares<T>, onto: &Onto) -> Panes<'a, T> {
        spares.next_draw();
        Panes {
            spares,
            whole: Size::from((onto.width, onto.height)),
            canvas: None,
            made: None,
            lacks: false,
            read: false,
        }
    }

    pub(super) fn cleared<R>(
        &mut self,
        renderer: &mut R,
        mut picture: Imported<T>,
        below: &[Imported<T>],
        onto: &Onto,
    ) -> Option<Imported<T>>
    where
        R: Edges<TextureId = T>,
    {
        let Paint::Pane(pane) = picture.paint else {
            return Some(picture);
        };
        let dst = picture.fixed?.intersection(onto.shown())?;
        if self.made.as_ref().is_none_or(|made| made.who != pane.who) {
            let others = below.iter().rposition(|one| !pane.is_of(one));
            let end = others.map_or(0, |at| at + 1);
            let below = below.get(..end).unwrap_or_default();
            let seen = self.seen(renderer, &pane, below, onto);
            self.lacks |= seen.is_none();
            self.made = Some(Made {
                who: pane.who,
                seen,
            });
        }
        let blurred = self.made.as_ref()?.seen.as_ref()?;
        let dst = dst.intersection(blurred.over)?;
        picture.shows_behind(blurred, dst, None);
        picture.real = true;
        Some(picture)
    }

    fn seen<R>(
        &mut self,
        renderer: &mut R,
        pane: &Pane,
        below: &[Imported<T>],
        onto: &Onto,
    ) -> Option<Blurred<T>>
    where
        R: Edges<TextureId = T>,
    {
        let (area, spread) = pane.around(onto)?;
        if self.canvas.is_none() {
            let whole = [Rectangle::from_size(self.whole)];
            if !self.spares.has_room_for(&whole) {
                return None;
            }
            self.canvas = self.spares.takes(self.whole);
        }
        let onto = Onto {
            only: Some(area),
            ..*onto
        };
        let canvas = renderer.stood(self.canvas.take(), below, &onto, &mut self.read);
        let canvas = canvas.ok()?;
        let from = Point::from((area.loc.x, area.loc.y));
        let blurred = renderer.blurred(&canvas, from, area, spread).ok();
        self.canvas = Some(canvas);
        blurred
    }

    pub(super) fn ends(self) -> (bool, bool) {
        if let Some(canvas) = self.canvas {
            self.spares.keeps(canvas, self.whole);
        }
        (!self.lacks, self.read)
    }
}

impl<T: Texture + Clone> Imported<T> {
    fn shaped(&self, dst: Rectangle<i32, Physical>, onto: &Onto) -> Round {
        let square = Round::square(dst);
        self.cut
            .as_ref()
            .map_or(square, |cut| onto.rounded(cut).over(dst))
    }

    fn lies_under(&self, parts: &[(Rectangle<i32, Physical>, Round)], onto: &Onto) -> bool {
        let shown = self.clipped(onto).shown();
        let shows = |area: Rectangle<i32, Physical>, shape: &Round| {
            parts.iter().any(|(part, glass)| {
                let both = part.intersection(area);
                let both = both.and_then(|both| both.intersection(shown));
                both.is_some_and(|both| shape.meets(glass, both))
            })
        };
        match (&self.paint, &self.cut) {
            (Paint::Texture(_), _) if !self.wallpaper => self
                .stands(onto)
                .is_some_and(|(dst, _)| shows(dst, &self.shaped(dst, onto))),
            (Paint::Border(edge), Some(cut)) => {
                let ring = onto.ring(cut, edge);
                let outer = ring.outer();
                ring.bands().into_iter().any(|band| shows(band, &outer))
            }
            _ => false,
        }
    }
}
