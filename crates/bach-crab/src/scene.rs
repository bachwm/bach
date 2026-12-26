use crate::canvas::{Canvas, Rgb, blend};
use crate::run::{Kind, LEAD, Obstacle, Run, UNITS_AN_EIGHTH, place};
use crate::score::{LENGTH, TURN};

pub const LEAST_COLUMNS: usize = 50;
pub const LEAST_ROWS: usize = 16;

const TALL: usize = 46;
const WIDE: usize = 100;
const AHEAD: f64 = 0.24;
const CHANGES_SIDES: f64 = 6.0;
const HORIZON: f64 = 0.46;
const SHORE: f64 = 0.62;
const GROUND: f64 = 0.84;
const SHADES: f64 = 48.0;
const LOWEST_NOTE: f64 = 55.0;
const HIGHEST_NOTE: f64 = 68.0;

const NOTE: Rgb = [255, 226, 150];
const FOAM: Rgb = [240, 246, 248];
const SUN: Rgb = [255, 214, 130];
const MOON: Rgb = [236, 238, 222];
const DARK: Rgb = [24, 18, 30];
pub const TEXT: Rgb = [250, 244, 226];
pub const FAINT: Rgb = [214, 200, 196];

struct Light {
    high: Rgb,
    low: Rgb,
    sea: Rgb,
    sand: Rgb,
    shade: f64,
}

const DUSK: Light = Light {
    high: [66, 82, 134],
    low: [246, 170, 104],
    sea: [70, 116, 146],
    sand: [222, 184, 134],
    shade: 0.0,
};
const EVENING: Light = Light {
    high: [30, 34, 82],
    low: [158, 84, 122],
    sea: [44, 70, 112],
    sand: [152, 124, 120],
    shade: 0.18,
};
const NIGHT: Light = Light {
    high: [8, 12, 36],
    low: [32, 48, 92],
    sea: [18, 34, 70],
    sand: [88, 86, 112],
    shade: 0.34,
};

impl Light {
    fn of(night: f64) -> Light {
        let (from, to, part) = if night < 0.5 {
            (DUSK, EVENING, night * 2.0)
        } else {
            (EVENING, NIGHT, night * 2.0 - 1.0)
        };
        Light {
            high: blend(from.high, to.high, part),
            low: blend(from.low, to.low, part),
            sea: blend(from.sea, to.sea, part),
            sand: blend(from.sand, to.sand, part),
            shade: from.shade + (to.shade - from.shade) * part,
        }
    }
}

const CRAB: [&str; 9] = [
    ".RR.......RR.",
    "R..R.....R..R",
    "RR..W...W..RR",
    ".RR.W...W.RR.",
    "..RRRRRRRRR..",
    ".RROROOOROOR.",
    ".RRRRRRRRRRR.",
    "..RDDDDDDDR..",
    "...DRRRRRD...",
];
const CRAB_HURT: [&str; 9] = [
    ".............",
    ".............",
    "....K...K....",
    "....R...R....",
    "RR.RRRRRRR.RR",
    "R.ROROOOROR.R",
    "RRRRRRRRRRRRR",
    "..RDDDDDDDR..",
    "...DRRRRRD...",
];
const LEGS: [[&str; 2]; 3] = [
    [".D.D.D.D.D.D.", "D..D.D.D.D..D"],
    ["..D.DD.DD.D..", ".D.D..D..D.D."],
    ["D.D.D...D.D.D", "............."],
];
const ROCK: [&str; 4] = ["..GGG..", ".GLGGG.", "GLGGGGH", "GGGGHHH"];
const SHELL: [&str; 4] = [".PPP.", "PWPWP", "PWPWP", ".PWP."];
const URCHIN: [&str; 4] = ["V.V.V", ".VVV.", "VVBVV", ".VVV."];
const CASTLE: [&str; 5] = ["...F...", "S.SFS.S", "SSSSSSS", "STSTSTS", "SSSTSSS"];
const PALM: [&str; 9] = [
    "..NN...NN..",
    ".NNNN.NNNN.",
    "NN..NNN..NN",
    "N...NMN...N",
    "....M......",
    "....M......",
    ".....M.....",
    "...NNNNN...",
    ".NNNNNNNNN.",
];
const HOLE: [&str; 2] = ["..KKKKKKKKKKKKK..", "....KKKKKKKKK...."];

fn dyed(letter: char) -> Option<Rgb> {
    Some(match letter {
        'R' => [232, 84, 62],
        'O' => [255, 142, 96],
        'D' => [176, 48, 48],
        'W' => [255, 255, 250],
        'K' => DARK,
        'G' => [128, 130, 142],
        'L' => [178, 180, 188],
        'H' => [92, 92, 108],
        'P' => [240, 162, 170],
        'V' => [98, 62, 122],
        'B' => [168, 124, 190],
        'S' => [240, 204, 142],
        'T' => [176, 134, 92],
        'F' => [226, 74, 74],
        'N' => [38, 62, 66],
        'M' => [58, 50, 58],
        _ => return None,
    })
}

struct View<'a> {
    canvas: &'a mut Canvas,
    scale: usize,
}

impl View<'_> {
    fn wide(&self) -> f64 {
        self.canvas.width() as f64 / (2 * self.scale) as f64
    }

    fn tall(&self) -> f64 {
        self.canvas.height() as f64 / self.scale as f64
    }

    fn across(&self, units: f64) -> i64 {
        (units * (2 * self.scale) as f64).round() as i64
    }

    fn down(&self, units: f64) -> i64 {
        (units * self.scale as f64).round() as i64
    }

    fn fill(&mut self, x: f64, y: f64, wide: f64, tall: f64, colour: Rgb, part: f64) {
        for row in self.down(y)..self.down(y + tall) {
            for column in self.across(x)..self.across(x + wide) {
                self.canvas.paint(column, row, colour, part);
            }
        }
    }

    fn sprite(&mut self, lines: &[&str], x: f64, y: f64, shade: f64) {
        let y = self.down(y) as f64 / self.scale as f64;
        for (line, row) in lines.iter().zip(0_u16..) {
            for (letter, column) in line.chars().zip(0_u16..) {
                if let Some(colour) = dyed(letter) {
                    let colour = blend(colour, [20, 24, 60], shade);
                    let (x, y) = (x + f64::from(column), y + f64::from(row));
                    self.fill(x, y, 1.0, 1.0, colour, 1.0);
                }
            }
        }
    }

    fn disc(&mut self, x: f64, y: f64, radius: f64, colour: Rgb, floor: f64, part: f64) {
        for row in self.down(y - radius)..self.down((y + radius).min(floor)) {
            for column in self.across(x - radius)..self.across(x + radius) {
                let across = (column as f64 + 0.5) / (2 * self.scale) as f64 - x;
                let down = (row as f64 + 0.5) / self.scale as f64 - y;
                if across.hypot(down) <= radius - 0.15 {
                    self.canvas.paint(column, row, colour, part);
                }
            }
        }
    }
}

fn scatter(x: i64, y: i64) -> u64 {
    let mut mixed = (x as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add((y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    mixed = (mixed ^ (mixed >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed ^ (mixed >> 32)
}

fn smooth(part: f64) -> f64 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

pub fn tide(beat: f64) -> f64 {
    f64::from(TURN) - (beat - f64::from(TURN)).abs()
}

fn crab_stands(beat: f64) -> f64 {
    let turned = (beat - f64::from(TURN)) / (2.0 * CHANGES_SIDES) + 0.5;
    AHEAD + (1.0 - 2.0 * AHEAD) * smooth(turned)
}

pub fn draw(canvas: &mut Canvas, run: &Run, tide: f64) {
    canvas.clear();
    let scale = (canvas.height() / TALL)
        .min(canvas.width() / 2 / WIDE)
        .max(1);
    let mut view = View { canvas, scale };
    let beat = run.beat();
    let here = place(beat);
    let night = (here / f64::from(TURN) * SHADES).round() / SHADES;
    let light = Light::of(night);
    let camera = here * UNITS_AN_EIGHTH - view.wide() * crab_stands(beat);

    sky(&mut view, &light, night);
    notes(&mut view, run, camera);
    sea(&mut view, &light, night, camera, tide);
    beach(&mut view, &light, camera, tide);

    let ground = (view.tall() * GROUND).round();
    let home = -8.5 - camera;
    view.sprite(&HOLE, home, ground, light.shade * 0.5);
    for obstacle in &run.obstacles {
        stands(&mut view, obstacle, camera, ground, &light);
    }
    crab(&mut view, run, ground, &light);
}

fn sky(view: &mut View, light: &Light, night: f64) {
    let horizon = view.tall() * HORIZON;
    let rows = view.down(horizon);
    for row in 0..rows {
        let part = row as f64 / rows.max(1) as f64;
        let colour = blend(light.high, light.low, part * part);
        for column in 0..view.across(view.wide()) {
            view.canvas.paint(column, row, colour, 1.0);
        }
    }
    let seen = (night - 0.45) * 1.6;
    if seen > 0.0 {
        let step = i64::try_from(view.scale).unwrap_or(1);
        for row in 0..view.down(horizon * 0.8) / step {
            for column in 0..view.across(view.wide()) / step {
                if scatter(column, row).is_multiple_of(150) {
                    view.canvas
                        .paint(column * step, row * step, [190, 200, 235], seen * 0.55);
                }
            }
        }
    }
    let middle = view.wide() * 0.5;
    let sun = horizon - 5.0 + night * 30.0;
    view.disc(middle, sun, 8.0, SUN, horizon, 0.18);
    view.disc(middle, sun, 5.5, SUN, horizon, 1.0);
    let moon = horizon + 6.0 - (night - 0.45) * (horizon + 1.0) * 1.5;
    if night > 0.4 {
        view.disc(middle, moon, 6.0, MOON, horizon, 0.12);
        view.disc(middle, moon, 3.5, MOON, horizon, 1.0);
    }
}

fn notes(view: &mut View, run: &Run, camera: f64) {
    let room = view.tall() * HORIZON - 9.0;
    let beat = run.beat();
    for (note, number) in run.theme().iter().zip(0_usize..) {
        let middle = f64::from(note.start) + f64::from(note.length) / 2.0;
        let x = middle * UNITS_AN_EIGHTH - camera;
        if x < -4.0 || x > view.wide() + 4.0 {
            continue;
        }
        let high = (f64::from(note.pitch) - LOWEST_NOTE) / (HIGHEST_NOTE - LOWEST_NOTE);
        let y = (4.0 + room * (1.0 - high)).round();
        if run.is_silent(number) {
            continue;
        }
        let back = note.backwards();
        let sounds = [note, &back]
            .iter()
            .any(|note| (f64::from(note.start)..f64::from(note.end())).contains(&beat));
        let heard = beat >= f64::from(note.start);
        if sounds {
            view.disc(x + 0.5, y + 0.5, 3.5, NOTE, f64::INFINITY, 0.22);
            view.fill(x - 2.0, y, 5.0, 1.0, NOTE, 0.75);
            view.fill(x, y - 2.0, 1.0, 5.0, NOTE, 0.75);
        }
        if heard {
            view.fill(x - 1.0, y, 3.0, 1.0, NOTE, 0.6);
            view.fill(x, y - 1.0, 1.0, 3.0, NOTE, 0.6);
            view.fill(x, y, 1.0, 1.0, [255, 250, 230], 1.0);
        } else {
            view.fill(x, y, 1.0, 1.0, NOTE, 0.4);
        }
    }
}

fn sea(view: &mut View, light: &Light, night: f64, camera: f64, tide: f64) {
    let (horizon, shore) = (view.tall() * HORIZON, view.tall() * SHORE);
    let (from, to) = (view.down(horizon), view.down(shore) + view.down(3.0));
    for row in from..to {
        let part = (row - from) as f64 / (to - from).max(1) as f64;
        let colour = blend(blend(light.low, light.sea, 0.55 + part), light.sea, part);
        for column in 0..view.across(view.wide()) {
            view.canvas.paint(column, row, colour, 1.0);
        }
    }
    let island = view.wide() * 0.72 - camera * 0.04;
    view.sprite(&PALM, island, horizon.floor() - 9.0, light.shade * 0.6);
    let shine = if night < 0.45 { SUN } else { MOON };
    let middle = view.wide() * 0.5;
    let mut down = 0.0;
    let mut line = 0_i64;
    while horizon + down < shore {
        let depth = down / (shore - horizon);
        let drift = camera * (0.05 + 0.25 * depth);
        let cell = 5.0 + 6.0 * depth;
        let first = (drift / cell).floor() as i64;
        let many = (view.wide() / cell) as i64 + 2;
        for number in first..first + many {
            let chance = scatter(number, line);
            let phase = (chance % 628) as f64 / 100.0;
            let glint = (tide * 0.8 + phase).sin();
            if glint < 0.35 {
                continue;
            }
            let x = number as f64 * cell - drift + phase * 0.6;
            let long = (1.5 + 2.5 * depth) * glint;
            let near = 1.0 - (x - middle).abs() / (5.0 + 9.0 * depth);
            let (colour, part) = if near > 0.0 {
                (shine, 0.35 + 0.5 * near)
            } else {
                (FOAM, 0.16)
            };
            view.fill(x, horizon + down, long, 1.0, colour, part);
        }
        down += 2.0;
        line += 1;
    }
}

fn beach(view: &mut View, light: &Light, camera: f64, tide: f64) {
    let shore = view.tall() * SHORE;
    let floor = view.down(view.tall());
    let across = (2 * view.scale) as f64;
    let wet = blend(light.sand, light.sea, 0.45);
    let reach = 1.6 * (tide * 0.52).sin();
    for column in 0..view.across(view.wide()) {
        let world = column as f64 / across + camera;
        let edge = shore + reach + (world * 0.09).sin() + 0.6 * (world * 0.23 + 1.0).sin();
        let damp = shore + 3.4 + (world * 0.09).sin();
        let grain = world.floor() as i64;
        for row in view.down(edge)..floor {
            let y = row as f64 / view.scale as f64;
            let colour = if y < edge + 1.0 {
                blend(FOAM, light.sea, light.shade)
            } else if y < damp {
                wet
            } else {
                let fall = (y - shore) / (view.tall() - shore);
                let sand = blend(light.sand, DARK, fall * 0.16);
                match scatter(grain, y.floor() as i64) % 60 {
                    0 => blend(sand, FOAM, 0.16),
                    1 | 2 => blend(sand, DARK, 0.09),
                    _ => sand,
                }
            };
            view.canvas.paint(column, row, colour, 1.0);
        }
    }
}

fn stands(view: &mut View, obstacle: &Obstacle, camera: f64, ground: f64, light: &Light) {
    let lines: &[&str] = match obstacle.kind {
        Kind::Rock => &ROCK,
        Kind::Shell => &SHELL,
        Kind::Urchin => &URCHIN,
        Kind::Castle => &CASTLE,
    };
    let wide = obstacle.kind.width();
    let x = f64::from(obstacle.at) * UNITS_AN_EIGHTH - camera - wide / 2.0;
    if x > view.wide() || x < -wide {
        return;
    }
    view.fill(x + 0.5, ground, wide, 1.0, DARK, 0.25);
    view.sprite(lines, x, ground - obstacle.kind.height(), light.shade * 0.7);
}

fn crab(view: &mut View, run: &Run, ground: f64, light: &Light) {
    let beat = run.beat();
    let middle = view.wide() * crab_stands(beat);
    let height = run.height();
    let x = middle - 6.5;
    let small = height * 0.2;
    view.fill(
        x + 1.5 + small,
        ground,
        10.0 - 2.0 * small,
        1.0,
        DARK,
        0.35 - height * 0.015,
    );
    let walks = (0.0..f64::from(LENGTH)).contains(&beat);
    let stride = (place(beat) * UNITS_AN_EIGHTH / 3.0).floor() as i64;
    let legs = if height > 0.0 {
        LEGS.get(2)
    } else if walks && stride % 2 == 1 {
        LEGS.get(1)
    } else {
        LEGS.first()
    };
    let top = ground - 10.0 - height;
    let hurt = run.stumbling();
    let bob = if walks && height <= 0.0 && stride % 4 >= 2 {
        1.0
    } else {
        0.0
    };
    let shade = light.shade * 0.35;
    if let Some(legs) = legs {
        view.sprite(legs, x, top + 9.0, shade);
    }
    let body = if hurt.is_some() { &CRAB_HURT } else { &CRAB };
    let wobble = hurt.map_or(0.0, |part| (part * 25.0).sin() * (1.0 - part));
    view.sprite(body, x + wobble, top + bob, shade);
    if hurt.is_none() {
        let looks = if beat < f64::from(TURN) { 0.5 } else { 0.0 };
        let looks = if walks { looks } else { 0.25 };
        let blinks = (beat + LEAD).rem_euclid(9.0) < 0.35;
        for eye in [4.0, 8.0] {
            if blinks {
                view.fill(x + eye, top + bob + 2.0, 1.0, 1.0, [232, 84, 62], 1.0);
            } else {
                view.fill(x + eye + looks, top + bob + 2.0, 0.5, 1.0, DARK, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dots(canvas: &Canvas) -> Vec<Rgb> {
        (0..canvas.height())
            .flat_map(|y| (0..canvas.width()).map(move |x| (x, y)))
            .map(|(x, y)| canvas.dot(x, y))
            .collect()
    }

    #[test]
    fn every_moment_can_be_drawn_at_every_size() {
        for (columns, rows) in [(1, 1), (LEAST_COLUMNS, LEAST_ROWS), (237, 61), (400, 20)] {
            let mut canvas = Canvas::new(columns, rows);
            let mut run = Run::new(7);
            for beat in -3..150 {
                run.reaches(f64::from(beat));
                draw(&mut canvas, &run, tide(run.beat()));
            }
        }
    }

    #[test]
    fn sprites_are_as_wide_and_tall_as_the_rules_say() {
        for (kind, lines) in [
            (Kind::Rock, &ROCK[..]),
            (Kind::Shell, &SHELL[..]),
            (Kind::Urchin, &URCHIN[..]),
            (Kind::Castle, &CASTLE[..]),
        ] {
            assert_eq!(lines.len() as f64, kind.height());
            for line in lines {
                assert_eq!(line.chars().count() as f64, kind.width());
            }
        }
        assert!(CRAB.iter().chain(&CRAB_HURT).all(|line| line.len() == 13));
    }

    #[test]
    fn the_crab_changes_sides_only_where_nothing_stands() {
        assert_eq!(crab_stands(66.0), AHEAD);
        assert_eq!(crab_stands(78.0), 1.0 - AHEAD);
        assert_eq!(crab_stands(-3.0), AHEAD);
        assert_eq!(crab_stands(200.0), 1.0 - AHEAD);
    }

    #[test]
    fn the_light_and_the_water_come_back_as_they_went() {
        assert_eq!(tide(10.0), tide(134.0));
        let mut canvas = Canvas::new(100, 30);
        let mut run = Run::new(7);
        run.reaches(0.0);
        draw(&mut canvas, &run, tide(run.beat()));
        let first = dots(&canvas);
        run.reaches(72.0);
        draw(&mut canvas, &run, tide(run.beat()));
        assert_ne!(first.first(), dots(&canvas).first());
        run.reaches(144.0);
        draw(&mut canvas, &run, tide(run.beat()));
        assert_eq!(first.first(), dots(&canvas).first());
    }
}
