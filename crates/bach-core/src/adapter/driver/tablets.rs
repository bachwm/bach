use bach_model::{DrawingArea, PlaceId, Point, Rect, Spot};

use super::{Display, Driver, no};
use crate::control::changing::{Done, No};
use crate::control::spoken::Code;
use crate::control::tablets::{Area, Asked};
use crate::kept::DrawsOn;

const NOT_ON_IT: &str = "this is not an area of that monitor as it stands on the desktop now";

impl<D: Display> Driver<D> {
    pub(super) fn tablet_asked(&mut self, display: &mut D, asked: Asked) -> Result<Done, No> {
        match asked {
            Asked::Active => self.draws_on = None,
            Asked::Area(monitor, part) => {
                let place = self.place_numbered(monitor, None)?;
                let area = part.map(|part| {
                    let area = self
                        .spot(place)
                        .and_then(|spot| DrawingArea::new(part, spot.size));
                    area.ok_or_else(|| no(Code::Setting, None, NOT_ON_IT.to_string()))
                });
                self.draws_on = Some(DrawsOn {
                    monitor: self.only_name(place, None)?.to_string(),
                    area: area.transpose()?,
                });
            }
            Asked::Keep => {
                self.shelves.draws_on.clone_from(&self.draws_on);
                self.write_kept(display);
            }
            Asked::Revert => self.draws_on.clone_from(&self.shelves.draws_on),
        }
        Ok(Done::Settled)
    }

    pub fn draws_on(&self) -> Option<(PlaceId, Option<DrawingArea>)> {
        let wanted = self.draws_on.as_ref()?;
        let mut named = self
            .names
            .iter()
            .filter(|(_, name)| *name == wanted.monitor);
        let (place, _) = named.next()?;
        named.next().is_none().then_some((*place, wanted.area))
    }

    pub fn area_told(&self) -> (Option<Area>, bool) {
        let place = self.draws_on().map(|(place, _)| place);
        let spot = place.and_then(|place| self.spot(place));
        let part = |area: DrawingArea| match spot {
            Some(spot) => {
                let at = Point::default();
                let Spot { at, size, .. } = area.on(&Spot { at, ..spot });
                Rect { at, size }
            }
            None => area.rect(),
        };
        let area = self.draws_on.as_ref().map(|wanted| Area {
            monitor: place.and_then(|place| self.number_of(place.0)),
            name: wanted.monitor.clone(),
            part: wanted.area.map(part),
        });
        (area, self.draws_on == self.shelves.draws_on)
    }

    fn spot(&self, place: PlaceId) -> Option<Spot> {
        let mut spots = self.desktop().iter();
        spots.find(|spot| spot.place == place).copied()
    }
}
