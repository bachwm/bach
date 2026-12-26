use crate::map::Map;
use crate::row::Row;
use crate::told::Area;

const LAGS: f64 = 0.06;
const NEAR: f64 = 0.2;
const LONGEST_STEP: f64 = 0.1;

#[derive(Debug, Default)]
pub struct Glide {
    aim: Option<Map>,
    seen: Option<Map>,
    leaving: Option<Leaving>,
}

#[derive(Debug)]
struct Leaving {
    map: Map,
    down: f64,
    left: f64,
}

impl Glide {
    pub fn aims(&mut self, aim: Option<Map>) {
        let before = self.seen.take();
        self.seen = match (before, &aim) {
            (Some(before), Some(aim)) if before.workspace == aim.workspace => {
                Some(from(&before, aim))
            }
            (Some(before), Some(aim)) => {
                let down = if aim.workspace > before.workspace {
                    1.0
                } else {
                    -1.0
                };
                self.leaving = Some(Leaving {
                    map: before,
                    down,
                    left: 1.0,
                });
                Some(aim.clone())
            }
            (_, aim) => {
                self.leaving = None;
                aim.clone()
            }
        };
        self.aim = aim;
    }

    pub fn passes(&mut self, seconds: f64) {
        let keeps = left_after(seconds);
        if let Some(leaving) = &mut self.leaving {
            leaving.left *= keeps;
            if leaving.left * leaving.map.height < NEAR {
                self.leaving = None;
            }
        }
        if let (Some(seen), Some(aim)) = (&mut self.seen, &self.aim) {
            nears(&mut seen.view, aim.view, keeps);
            for (tile, aim) in seen.tiles.iter_mut().zip(&aim.tiles) {
                nears(&mut tile.area, aim.area, keeps);
            }
        }
    }

    pub fn moves(&self) -> bool {
        self.leaving.is_some() || self.seen != self.aim
    }

    pub fn aim(&self) -> Option<&Map> {
        self.aim.as_ref()
    }

    pub fn width(&self) -> f64 {
        let leaving = self.leaving.as_ref().map(|leaving| &leaving.map);
        let both = self.aim.iter().chain(leaving);
        both.map(|map| map.width).fold(0.0, f64::max)
    }

    pub fn at(&self, (x, y): (f64, f64), room: (f64, f64)) -> Option<u64> {
        self.seen().rev().find_map(|(map, shift)| {
            let (left, top) = map.stands(shift, room);
            map.at((x - left, y - top))
        })
    }

    pub fn seen(&self) -> impl DoubleEndedIterator<Item = (&Map, f64)> {
        let passed = self.leaving.as_ref().map(|leaving| {
            let shift = (leaving.left - 1.0) * leaving.down * leaving.map.height;
            (&leaving.map, shift)
        });
        let comes = self.leaving.as_ref();
        let comes = comes.map_or(0.0, |leaving| leaving.left * leaving.down);
        let seen = self.seen.as_ref();
        passed
            .into_iter()
            .chain(seen.map(|map| (map, comes * map.height)))
    }
}

fn from(before: &Map, aim: &Map) -> Map {
    let mut map = aim.clone();
    if before.height.to_bits() != aim.height.to_bits() {
        return map;
    }
    map.view = before.view;
    for tile in &mut map.tiles {
        if let Some(earlier) = before.tiles.iter().find(|one| one.id == tile.id) {
            tile.area = earlier.area;
        }
    }
    map
}

fn nears(seen: &mut Area, aim: Area, keeps: f64) {
    side(&mut seen.x, aim.x, keeps);
    side(&mut seen.y, aim.y, keeps);
    side(&mut seen.width, aim.width, keeps);
    side(&mut seen.height, aim.height, keeps);
}

fn side(seen: &mut f64, aim: f64, keeps: f64) {
    let far = (*seen - aim) * keeps;
    *seen = if far.abs() < NEAR { aim } else { aim + far };
}

fn sides(seen: &mut (f64, f64), aim: (f64, f64), keeps: f64) {
    side(&mut seen.0, aim.0, keeps);
    side(&mut seen.1, aim.1, keeps);
}

fn left_after(seconds: f64) -> f64 {
    (-seconds.clamp(0.0, LONGEST_STEP) / LAGS).exp()
}

#[derive(Debug, Default)]
pub struct Slide {
    aim: Option<Row>,
    seen: Option<Row>,
}

impl Slide {
    pub fn aims(&mut self, aim: Option<Row>) {
        let before = self.seen.take();
        self.seen = match (&before, &aim) {
            (Some(before), Some(aim)) if before.height.to_bits() == aim.height.to_bits() => {
                Some(slid(before, aim))
            }
            _ => aim.clone(),
        };
        self.aim = aim;
    }

    pub fn passes(&mut self, seconds: f64) {
        let keeps = left_after(seconds);
        let (Some(seen), Some(aim)) = (&mut self.seen, &self.aim) else {
            return;
        };
        for (seen, aim) in seen.labels.iter_mut().zip(&aim.labels) {
            side(&mut seen.x, aim.x, keeps);
            side(&mut seen.width, aim.width, keeps);
            sides(&mut seen.inside, aim.inside, keeps);
            if let (Some(seen), Some(aim)) = (&mut seen.view, aim.view) {
                sides(seen, aim, keeps);
            }
            for (seen, aim) in seen.tiles.iter_mut().zip(&aim.tiles) {
                side(&mut seen.x, aim.x, keeps);
                side(&mut seen.width, aim.width, keeps);
                side(&mut seen.sign_at, aim.sign_at, keeps);
            }
        }
    }

    pub fn moves(&self) -> bool {
        self.seen != self.aim
    }

    pub fn aim(&self) -> Option<&Row> {
        self.aim.as_ref()
    }

    pub fn seen(&self) -> Option<&Row> {
        self.seen.as_ref()
    }

    pub fn width(&self) -> f64 {
        let both = self.aim.iter().chain(&self.seen);
        both.map(Row::width).fold(0.0, f64::max)
    }
}

fn slid(before: &Row, aim: &Row) -> Row {
    let mut row = aim.clone();
    for label in &mut row.labels {
        let mut earlier = before.labels.iter();
        let Some(earlier) = earlier.find(|one| one.number == label.number) else {
            continue;
        };
        label.x = earlier.x;
        label.width = earlier.width;
        label.inside = earlier.inside;
        label.view = label.view.map(|view| earlier.view.unwrap_or(view));
        for tile in label.tiles.iter_mut().filter(|tile| tile.id.is_some()) {
            if let Some(earlier) = earlier.tiles.iter().find(|one| one.id == tile.id) {
                tile.x = earlier.x;
                tile.width = earlier.width;
                tile.sign_at = earlier.sign_at;
            }
        }
    }
    row
}

#[cfg(test)]
mod tests;
