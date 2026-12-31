use crate::pick::{Area, Mark, Pick, SLIPS, Window};

const LEAST: f64 = 100.0;
const CORNER: f64 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chosen {
    Active,
    Monitor(usize),
    Part(Mark),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Corner,
    Area,
    Rest,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    over: Over,
    screen: usize,
    from: (f64, f64),
    before: Chosen,
    began: bool,
}

pub struct Choice {
    pick: Pick,
    ratio: f64,
    chosen: Chosen,
    at: Option<(f64, f64)>,
    drag: Option<Drag>,
    pen: Option<usize>,
}

impl Choice {
    pub fn new(screens: Vec<Area>, windows: Vec<Window>, ratio: f64, chosen: Chosen) -> Self {
        Self {
            pick: Pick::new(screens, windows),
            ratio,
            chosen,
            at: None,
            drag: None,
            pen: None,
        }
    }

    pub fn has_the_ratio(&mut self, ratio: f64) {
        self.ratio = ratio;
    }

    pub fn screen(&self, index: usize) -> Option<Area> {
        self.pick.screen(index)
    }

    pub fn standing(&self) -> usize {
        self.pick.standing()
    }

    pub fn chosen(&self) -> Chosen {
        self.chosen
    }

    pub fn takes(&mut self, chosen: Chosen) {
        self.chosen = chosen;
    }

    pub fn has_the_pen(&mut self, screen: Option<usize>) {
        self.pen = screen;
    }

    pub fn is_pressed(&self) -> bool {
        self.drag.is_some()
    }

    pub fn is_dragged(&self) -> bool {
        self.drag.is_some_and(|drag| drag.began)
    }

    pub fn shown(&self) -> Option<Mark> {
        match self.chosen {
            Chosen::Part(mark) => Some(mark),
            Chosen::Monitor(screen) => self.pick.whole(screen),
            Chosen::Active => self.pick.whole(self.pen.unwrap_or(self.standing())),
        }
    }

    pub fn over(&self) -> Over {
        if let Some(drag) = self.drag {
            return drag.over;
        }
        let (Chosen::Part(Mark { area, .. }), Some(at)) = (self.chosen, self.at) else {
            return Over::Rest;
        };
        let near = |at: f64, end: f64| (at - end).abs() < CORNER;
        if near(at.0, area.x + area.width) && near(at.1, area.y + area.height) {
            Over::Corner
        } else if area.holds(at) {
            Over::Area
        } else {
            Over::Rest
        }
    }

    pub fn hovered(&self) -> Option<Mark> {
        let rests = !self.is_pressed() && self.over() == Over::Rest;
        let under = self.at.filter(|_| rests).and(self.pick.marked());
        under.filter(|mark| self.shown() != Some(*mark))
    }

    pub fn moves(&mut self, screen: usize, to: (f64, f64)) {
        self.at = self.pick.at(screen, to);
        let (Some(at), Some(drag)) = (self.at, &mut self.drag) else {
            self.pick.moves(screen, to);
            return;
        };
        drag.began |= (at.0 - drag.from.0).hypot(at.1 - drag.from.1) >= SLIPS;
        let drag = *drag;
        if let Some(mark) = self.dragged(drag, at).filter(|_| drag.began) {
            self.chosen = Chosen::Part(mark);
        }
    }

    pub fn presses(&mut self, screen: usize, at: (f64, f64)) {
        self.moves(screen, at);
        self.drag = self.at.map(|from| Drag {
            over: self.over(),
            screen,
            from,
            before: self.chosen,
            began: false,
        });
    }

    pub fn lets_go(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        if drag.began {
            self.at = None;
        } else if drag.over == Over::Rest {
            let under = self.pick.marked().and_then(|mark| self.around(mark));
            self.chosen = under.unwrap_or(self.chosen);
        }
        self.chosen != drag.before
    }

    pub fn loses_the_mouse(&mut self) {
        if let Some(drag) = self.drag.take() {
            self.chosen = drag.before;
        }
        self.at = None;
    }

    fn dragged(&self, drag: Drag, to: (f64, f64)) -> Option<Mark> {
        let by = (to.0 - drag.from.0, to.1 - drag.from.1);
        match (drag.over, drag.before) {
            (Over::Area, Chosen::Part(Mark { screen, area })) => {
                let screen = self.pick.screen_at(to).unwrap_or(screen);
                let sides = self.sides(screen, area.width)?;
                self.laid(screen, (area.x + by.0, area.y + by.1), sides)
            }
            (Over::Corner, Chosen::Part(Mark { screen, area })) => {
                let end = (area.x + area.width + by.0, area.y + area.height + by.1);
                self.pulled(screen, (area.x, area.y), end)
            }
            _ => self.pulled(drag.screen, drag.from, to),
        }
    }

    fn pulled(&self, screen: usize, from: (f64, f64), to: (f64, f64)) -> Option<Mark> {
        let whole = self.pick.screen(screen)?;
        let across = to.0.min(whole.x + whole.width).max(whole.x) - from.0;
        let down = to.1.min(whole.y + whole.height).max(whole.y) - from.1;
        let sides = self.sides(screen, across.abs().min(down.abs() * self.ratio))?;
        let begins = |from: f64, pull: f64, side: f64| if pull < 0.0 { from - side } else { from };
        let at = (
            begins(from.0, across, sides.0),
            begins(from.1, down, sides.1),
        );
        self.laid(screen, at, sides)
    }

    fn around(&self, Mark { screen, area }: Mark) -> Option<Chosen> {
        let whole = self.pick.screen(screen)?;
        let width = area.width.max(area.height * self.ratio);
        if area == whole || width > whole.width || width / self.ratio > whole.height {
            return Some(Chosen::Monitor(screen));
        }
        let sides = self.sides(screen, width)?;
        let at = (
            area.x + (area.width - sides.0) / 2.0,
            area.y + (area.height - sides.1) / 2.0,
        );
        self.laid(screen, at, sides).map(Chosen::Part)
    }

    fn sides(&self, screen: usize, width: f64) -> Option<(f64, f64)> {
        let whole = self.pick.screen(screen)?;
        let most = whole.width.min(whole.height * self.ratio);
        let width = width.max(LEAST).min(most).round();
        let height = (width / self.ratio).round().min(whole.height);
        Some((width, height.max(1.0)))
    }

    fn laid(&self, screen: usize, at: (f64, f64), (width, height): (f64, f64)) -> Option<Mark> {
        let whole = self.pick.screen(screen)?;
        let within = |at: f64, edge: f64, room: f64| at.round().min(edge + room).max(edge);
        let area = Area {
            x: within(at.0, whole.x, whole.width - width),
            y: within(at.1, whole.y, whole.height - height),
            width,
            height,
        };
        Some(Mark { screen, area })
    }

    pub fn asks(&self, monitor: impl Fn(usize) -> Option<u64>) -> Option<String> {
        Some(match self.chosen {
            Chosen::Active => "tablet area active".to_owned(),
            Chosen::Monitor(screen) => format!("tablet area {}", monitor(screen)?),
            Chosen::Part(Mark { screen, area }) => {
                let whole = self.pick.screen(screen)?;
                let (x, y) = (area.x - whole.x, area.y - whole.y);
                let (width, height) = (area.width, area.height);
                let monitor = monitor(screen)?;
                format!("tablet area {monitor} x={x} y={y} width={width} height={height}")
            }
        })
    }

    pub fn on_the_tablet(&self, screen: usize, pen: (f64, f64)) -> Option<(f64, f64)> {
        let (x, y) = self.pick.at(screen, pen)?;
        let area = match self.chosen {
            Chosen::Part(mark) => mark.area,
            Chosen::Active | Chosen::Monitor(_) => self.pick.screen(screen)?,
        };
        let width = area.width.max(area.height * self.ratio);
        let share =
            |off: f64, long: f64, whole: f64| ((off - long / 2.0) / whole + 0.5).clamp(0.0, 1.0);
        Some((
            share(x - area.x, area.width, width),
            share(y - area.y, area.height, width / self.ratio),
        ))
    }
}

#[cfg(test)]
mod tests;
