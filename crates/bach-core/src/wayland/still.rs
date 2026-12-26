use bach_model::Point;

use super::drawing::{
    BLUE, GREEN, RED, Seen, Studio, Win, YELLOW, on_software, pictured_by_the_gpu, screen,
};
use super::drawn::Textures;
use super::lifecycle::server;
use super::rounding::red_window;
use super::wire::words;
use super::*;

const ATTACH: u32 = 1;
const COMMIT: u32 = 6;
const SCALE: u32 = 8;
const DAMAGE_BUFFER: u32 = 9;
const MOVES_CHILD: u32 = 1;
const CORNER: Point = Point { x: 0, y: 0 };
const FURTHER_IN: Point = Point { x: 60, y: 30 };

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 % u64::from(sides)).unwrap()
    }
}

fn pictures(server: &mut Server, corner: Point) -> Vec<Picture> {
    let mut pictures = server.pictures(corner);
    pictures.extend(server.pointer(corner, 1.0));
    pictures
}

fn compared(pictures: &[Picture]) -> Gist {
    Gist::of(pictures, &Onto::upright(200, 100))
}

fn gist(server: &mut Server) -> Gist {
    compared(&pictures(server, CORNER))
}

struct App {
    studio: Studio,
    windows: Vec<Win>,
    children: Vec<(u32, u32)>,
    pictures: Vec<u32>,
}

impl App {
    fn new(server: &mut Server) -> App {
        let mut studio = Studio::new(server);
        let pictures = [RED, GREEN, BLUE, YELLOW]
            .into_iter()
            .flat_map(|color| [(40, 20, color), (30, 24, color)])
            .map(|(wide, high, color)| studio.painted(wide, high, color))
            .collect();
        let mut app = App {
            studio,
            windows: Vec::new(),
            children: Vec::new(),
            pictures,
        };
        app.opens(server);
        app
    }

    fn opens(&mut self, server: &mut Server) {
        let win = self.studio.window(server);
        let child = self.studio.surface();
        self.studio.joins((child, win.surface), 5, 5, false);
        let role = child + 1;
        self.studio.gives(win.surface, self.pictures[0]);
        self.windows.push(win);
        self.children.push((child, role));
    }

    fn sends(&mut self, surface: u32, request: u32, body: &[u32]) {
        self.studio.desk.wire.send(surface, request, &words(body));
    }

    fn does_something(&mut self, server: &mut Server, dice: &mut Dice) {
        let at = usize::try_from(dice.roll(self.windows.len() as u32)).unwrap();
        let win = self.windows[at].surface;
        let (child, role) = self.children[at];
        let surface = if dice.roll(3) == 0 { child } else { win };
        let picture = self.pictures[dice.roll(self.pictures.len() as u32) as usize];
        match dice.roll(8) {
            0 | 1 => {
                self.sends(surface, ATTACH, &[picture, 0, 0]);
                self.sends(surface, DAMAGE_BUFFER, &[0, 0, 64, 64]);
            }
            2 => self.sends(surface, DAMAGE_BUFFER, &[0, 0, 8, 8]),
            3 => {
                let (x, y) = (dice.roll(9), dice.roll(9));
                self.sends(role, MOVES_CHILD, &[x, y]);
            }
            4 => self.sends(surface, SCALE, &[1 + dice.roll(2)]),
            5 if self.windows.len() < 3 => self.opens(server),
            6 => {
                let (x, y) = (dice.roll(200), dice.roll(100));
                server.pointer_to(f64::from(x), f64::from(y));
            }
            _ => {}
        }
        self.sends(child, COMMIT, &[]);
        self.sends(win, COMMIT, &[]);
        self.studio.settles(server);
    }
}

#[test]
fn whenever_the_drawing_differs_so_does_what_is_compared() {
    let mut server = server();
    screen(&mut server);
    let mut gpu = on_software();
    let mut kept = Textures::default();
    let mut app = App::new(&mut server);
    app.studio.settles(&mut server);
    let mut dice = Dice(0x5eed_0410_0000_0001);
    let mut draws = |server: &mut Server| -> (Gist, Seen) {
        let pictures = pictures(server, FURTHER_IN);
        let seen = pictured_by_the_gpu(&mut gpu, &pictures, &mut kept);
        (compared(&pictures), seen)
    };
    let mut last = draws(&mut server);
    let (mut same, mut others) = (0, 0);
    for step in 0..400 {
        app.does_something(&mut server, &mut dice);
        let now = draws(&mut server);
        if now.0 == last.0 {
            same += 1;
            assert!(now.1 == last.1, "step {step} drew something else");
        } else {
            others += 1;
        }
        last = now;
    }
    assert!(same > 60 && others > 60, "{same} same, {others} others");
}

#[test]
fn a_pointer_counts_as_long_as_any_of_it_is_seen() {
    let mut server = server();
    screen(&mut server);
    let mut gpu = on_software();
    let mut kept = Textures::default();
    let mut looks = |server: &mut Server, x: i32| {
        server.pointer_to(f64::from(x), 60.0);
        let pictures = pictures(server, FURTHER_IN);
        let seen = pictured_by_the_gpu(&mut gpu, &pictures, &mut kept);
        (compared(&pictures), seen)
    };
    let away = looks(&mut server, 0);
    let mut cut = 0;
    for x in 1..=FURTHER_IN.x {
        let now = looks(&mut server, x);
        let is_seen = now.1 != away.1;
        assert!(now.0 != away.0 || !is_seen, "{x}");
        cut += i32::from(is_seen && x < FURTHER_IN.x);
    }
    assert!(cut > 3, "{cut}");
}

#[test]
fn nothing_differs_while_nothing_happens() {
    let mut server = server();
    screen(&mut server);
    let mut app = App::new(&mut server);
    app.studio.settles(&mut server);
    let before = gist(&mut server);
    app.sends(app.windows[0].surface, COMMIT, &[]);
    app.studio.settles(&mut server);
    assert_eq!(gist(&mut server), before);
}

#[test]
fn the_same_picture_given_again_counts_as_another() {
    let mut server = server();
    screen(&mut server);
    let mut app = App::new(&mut server);
    app.studio.settles(&mut server);
    let before = gist(&mut server);
    app.studio.gives(app.windows[0].surface, app.pictures[0]);
    app.studio.settles(&mut server);
    assert_ne!(gist(&mut server), before);
}

#[test]
fn a_moved_pointer_differs_and_one_that_stands_does_not() {
    let mut server = server();
    screen(&mut server);
    server.pointer_to(20.0, 20.0);
    let before = gist(&mut server);
    assert_eq!(gist(&mut server), before);
    server.pointer_to(21.0, 20.0);
    assert_ne!(gist(&mut server), before);
}

#[test]
fn a_border_and_corners_that_a_window_manager_asks_for_differ() {
    let mut stage = red_window(100, 60);
    let bare = gist(&mut stage.server);
    stage.asks(0, 3);
    let bordered = gist(&mut stage.server);
    assert_ne!(bordered, bare);
    stage.next_round();
    stage.asks(10, 3);
    let round = gist(&mut stage.server);
    assert_ne!(round, bordered);
    stage.next_round();
    stage.asks(10, 3);
    assert_eq!(gist(&mut stage.server), round);
}
