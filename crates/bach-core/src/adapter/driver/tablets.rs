use bach_model::{DrawingArea, PlaceId, Point, Rect, Spot, Turn};

use super::{Display, Driver, no};
use crate::control::changing::{Done, No};
use crate::control::spoken::Code;
use crate::control::tablets::{Area, Asked};
use crate::kept::DrawsOn;

const NOT_ON_IT: &str = "this is not an area of that monitor as it stands on the desktop now";

fn on_its_side(turn: Turn) -> bool {
    matches!(turn, Turn::Right | Turn::Left)
}

impl<D: Display> Driver<D> {
    pub(super) fn tablet_asked(&mut self, display: &mut D, asked: Asked) -> Result<Done, No> {
        match asked {
            Asked::Active => self.tablet.draws_on = None,
            Asked::Area(monitor, part) => {
                let place = self.place_numbered(monitor, None)?;
                let area = part.map(|part| {
                    let area = self
                        .spot(place)
                        .and_then(|spot| DrawingArea::new(part, spot.size));
                    area.ok_or_else(|| no(Code::Setting, None, NOT_ON_IT.to_string()))
                });
                self.tablet.draws_on = Some(DrawsOn {
                    monitor: self.only_name(place, None)?.to_string(),
                    area: area.transpose()?,
                });
            }
            Asked::Turned(turn) => {
                let quarter = on_its_side(turn) != on_its_side(self.tablet.turned);
                let area = self.tablet.draws_on.as_mut();
                if let Some(area) = area.and_then(|on| on.area.as_mut()).filter(|_| quarter) {
                    *area = area.on_its_side();
                }
                self.tablet.turned = turn;
            }
            Asked::Keep => {
                self.shelves.tablet.clone_from(&self.tablet);
                self.write_kept(display);
            }
            Asked::Revert => self.tablet.clone_from(&self.shelves.tablet),
        }
        Ok(Done::Settled)
    }

    pub fn draws_on(&self) -> Option<(PlaceId, Option<DrawingArea>)> {
        let wanted = self.tablet.draws_on.as_ref()?;
        let mut named = self
            .names
            .iter()
            .filter(|(_, name)| *name == wanted.monitor);
        let (place, _) = named.next()?;
        named.next().is_none().then_some((*place, wanted.area))
    }

    pub fn tablet_turned(&self) -> Turn {
        self.tablet.turned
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
        let area = self.tablet.draws_on.as_ref().map(|wanted| Area {
            monitor: place.and_then(|place| self.number_of(place.0)),
            name: wanted.monitor.clone(),
            part: wanted.area.map(part),
        });
        (area, self.tablet == self.shelves.tablet)
    }

    fn spot(&self, place: PlaceId) -> Option<Spot> {
        let mut spots = self.desktop().iter();
        spots.find(|spot| spot.place == place).copied()
    }
}
