use smithay::reexports::wayland_server::Resource;

use super::blurring::{ADD, EDGE, Parts, SUBTRACT, TOP, papered, papered_at, region};
use super::drawing::{BLUE, Events, Onscreen, RED, Studio, events};
use super::drawn::Onto;
use super::managers::{MANAGE_DIRTY, MANAGE_FINISH, PROPOSE, RENDER_FINISH};
use super::rounding::{HIGH, Stage, WIDE, channels, stage};
use super::wire::{error, hears_all, text, word, words};
use super::*;

const EFFECTS: &str = "ext_background_effect_manager_v1";
const STOP: u32 = 0;
pub(super) const SET_APPS_BLUR: u32 = 9;
const SET_WALLPAPER_BLUR: u32 = 23;
const INVALID_BLUR: u32 = 15;
const CLEAR: u32 = 0;
const ANIMATE_WITH_CURVE: u32 = 12;

fn effect(studio: &mut Studio, door: u32, surface: u32) -> u32 {
    let wire = &mut studio.desk.wire;
    let effect = wire.id();
    wire.send(door, 1, &words(&[effect, surface]));
    effect
}

pub(super) fn asks(
    studio: &mut Studio,
    server: &mut Server,
    surface: u32,
    parts: Parts<'_>,
) -> u32 {
    let door = studio.desk.door(server, EFFECTS, 1);
    let effect = effect(studio, door, surface);
    sets(studio, effect, surface, parts);
    effect
}

pub(super) fn sets(studio: &mut Studio, effect: u32, surface: u32, parts: Parts<'_>) {
    let region = region(studio, parts);
    studio.desk.wire.send(effect, 1, &words(&[region]));
    studio.desk.wire.send(surface, 6, &[]);
}

pub(super) fn bar(studio: &mut Studio, server: &mut Server) -> u32 {
    let shell = studio.desk.door(server, "zwlr_layer_shell_v1", 5);
    let surface = studio.surface();
    let wire = &mut studio.desk.wire;
    let role = wire.id();
    let mut asked = words(&[role, surface, 0, 2]);
    asked.extend(text("bar"));
    wire.send(shell, 0, &asked);
    wire.send(role, 0, &words(&[0, 20]));
    wire.send(role, 1, &words(&[13]));
    wire.send(surface, 6, &[]);
    let heard = wire.read(server);
    let at = heard
        .windows(8)
        .position(|at| word(at, 0) == role && word(at, 4) & 0xffff == 0)
        .expect("a size for the bar");
    let serial = word(&heard, at + 8);
    wire.send(role, 6, &words(&[serial]));
    let picture = studio.painted(WIDE as u32, 20, CLEAR);
    studio.gives(surface, picture);
    surface
}

impl Stage {
    fn lets_apps_blur(&mut self, size: u32) {
        self.server.can_blur(true);
        let manager = self.wm.manager;
        self.wm.wire.send(manager, SET_APPS_BLUR, &words(&[size]));
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
    }

    fn told(&mut self, door: u32) -> Vec<u32> {
        capabilities(
            &events(&self._studio.desk.wire.read(&mut self.server)),
            door,
        )
    }
}

fn capabilities(heard: &Events, door: u32) -> Vec<u32> {
    heard
        .iter()
        .filter(|(from, opcode, _)| *from == door && *opcode == 0)
        .map(|(_, _, body)| word(body, 0))
        .collect()
}

fn soft(seen: &Onscreen, x: i32, y: i32) -> bool {
    let [red, _, blue] = channels(seen.at((x, y, 1, 1)));
    red > 40 && blue > 40
}

fn sharp(seen: &Onscreen, y: i32) {
    assert_eq!(seen.at((EDGE - 1, y, 1, 1)), RED, "{y}");
    assert_eq!(seen.at((EDGE, y, 1, 1)), BLUE, "{y}");
}

const HERE: fn() -> Onto = || Onto::upright(WIDE, HIGH);

#[test]
fn a_bar_shows_the_wallpaper_blurred_only_where_it_asks() {
    let parts = [(ADD, [0, 0, 1_000, 15]), (SUBTRACT, [0, 5, 1_000, 5])];
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        let bar = bar(studio, server);
        asks(studio, server, bar, &parts);
    });
    let before = stage.seen(HERE(), 4);
    (0..20).for_each(|y| sharp(&before, y));
    stage.lets_apps_blur(8);
    let seen = stage.seen(HERE(), 4);
    for y in 0..HIGH {
        if y < 5 || (10..15).contains(&y) {
            assert!(soft(&seen, EDGE - 1, y) && soft(&seen, EDGE, y), "{y}");
        } else {
            sharp(&seen, y);
        }
    }
    stage.server.draws_effects(false);
    sharp(&stage.seen(HERE(), 4), 2);
}

#[test]
fn a_window_and_a_menu_show_the_blur_where_they_ask_and_never_outside_themselves() {
    let mut under = None;
    let (mut stage, _) = papered(|studio, server| {
        let win = studio.shows(server, 60, 40, CLEAR);
        under = Some(win);
        asks(studio, server, win.surface, &[(ADD, [0, 0, 500, 10])]);
    });
    stage.lets_apps_blur(8);
    let win = under.unwrap();
    let asked = win.surface;
    let studio = &mut stage._studio;
    let menu = studio.menu(&mut stage.server, win, 40, 30);
    let picture = studio.painted(40, 30, CLEAR);
    studio.gives(menu.surface, picture);
    let whole = [(ADD, [0, 0, 500, 500])];
    asks(studio, &mut stage.server, menu.surface, &whole);
    studio.settles(&mut stage.server);
    let backdrops = |stage: &Stage| {
        let pictures = stage.server.pictures(bach_model::Point { x: 0, y: 0 });
        let mut areas = Vec::new();
        for (at, picture) in pictures.iter().enumerate() {
            if picture.is_a_backdrop() {
                let over = pictures[at + 1].surface().map(|s| s.id().protocol_id());
                let area = picture.bounds();
                areas.push((over == Some(asked), (area.size.w, area.size.h)));
            }
        }
        areas
    };
    assert_eq!(
        backdrops(&stage),
        [(true, (60.0, 10.0)), (false, (40.0, 30.0))]
    );
    stage.next_round();
    let size = words(&[8]);
    stage.wm.wire.send(stage.window, SET_WALLPAPER_BLUR, &size);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    assert_eq!(
        backdrops(&stage),
        [(true, (60.0, 40.0)), (false, (40.0, 30.0))]
    );
    stage.next_round();
    stage.lets_apps_blur(0);
    assert_eq!(backdrops(&stage), [(true, (60.0, 40.0))]);
}

#[test]
fn apps_are_told_when_they_can_ask_and_when_no_longer() {
    let mut door = 0;
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        door = studio.desk.door(server, EFFECTS, 1);
        let heard = events(&studio.desk.wire.read(server));
        assert_eq!(capabilities(&heard, door), [0]);
    });
    stage.lets_apps_blur(8);
    assert_eq!(stage.told(door), [1]);
    stage.next_round();
    stage.lets_apps_blur(12);
    assert!(stage.told(door).is_empty());
    stage.server.can_blur(false);
    assert_eq!(stage.told(door), [0]);
    stage.server.can_blur(true);
    assert_eq!(stage.told(door), [1]);
    let late = stage._studio.desk.door(&mut stage.server, EFFECTS, 1);
    assert_eq!(stage.told(late), [1]);
    stage._studio.desk.wire.send(late, 0, &[]);
    stage.wm.finish(&mut stage.server, STOP);
    hears_all(&mut stage.server);
    assert_eq!(stage.told(door), [0]);
    assert_eq!(stage.server.asked.doors.len(), 1);
}

#[test]
fn a_region_ends_with_its_object_and_a_new_one_can_follow() {
    let (mut surface, mut first) = (0, 0);
    let mut stage = stage(|studio, server| {
        surface = studio.shows(server, 60, 40, CLEAR).surface;
        first = asks(studio, server, surface, &[(ADD, [0, 0, 60, 40])]);
    });
    stage.lets_apps_blur(8);
    let backdrops = |stage: &Stage| {
        let pictures = stage.server.pictures(bach_model::Point { x: 0, y: 0 });
        pictures.iter().filter(|one| one.is_a_backdrop()).count()
    };
    assert_eq!(backdrops(&stage), 1);
    let studio = &mut stage._studio;
    studio.desk.wire.send(first, 0, &[]);
    studio.settles(&mut stage.server);
    assert_eq!(backdrops(&stage), 1);
    stage._studio.desk.wire.send(surface, 6, &[]);
    stage._studio.settles(&mut stage.server);
    assert_eq!(backdrops(&stage), 0);
    let parts = [(ADD, [0, 0, 20, 20]), (ADD, [10, 10, 20, 20])];
    let second = asks(&mut stage._studio, &mut stage.server, surface, &parts);
    stage._studio.settles(&mut stage.server);
    assert!(backdrops(&stage) >= 2);
    let far = [
        (SUBTRACT, [i32::MIN as u32, 0, 5, 5]),
        (ADD, [10, 10, i32::MAX as u32, i32::MAX as u32]),
    ];
    sets(&mut stage._studio, second, surface, &far);
    stage._studio.settles(&mut stage.server);
    assert_eq!(backdrops(&stage), 1);
    for (many, drawn) in [(64, 30), (65, 0)] {
        let many: Vec<(u32, [u32; 4])> =
            (0..many).map(|at| (ADD, [at % 30 * 2, 0, 1, 40])).collect();
        sets(&mut stage._studio, second, surface, &many);
        stage._studio.settles(&mut stage.server);
        assert_eq!(backdrops(&stage), drawn);
    }
}

#[test]
fn a_second_effect_or_one_without_its_surface_costs_the_app_its_connection() {
    let mut stage = stage(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
    });
    let mut wrong = |ends: bool| {
        let mut studio = Studio::new(&mut stage.server);
        let door = studio.desk.door(&mut stage.server, EFFECTS, 1);
        let surface = studio.surface();
        let first = effect(&mut studio, door, surface);
        let (blamed, code) = if ends {
            studio.desk.wire.send(surface, 0, &[]);
            studio.desk.wire.send(first, 1, &words(&[0]));
            (first, 0)
        } else {
            effect(&mut studio, door, surface);
            (door, 0)
        };
        let told = studio.desk.wire.read(&mut stage.server);
        let at = told
            .windows(16)
            .position(|at| word(at, 0) == 1 && word(at, 4) & 0xffff == 0)
            .expect("an error");
        assert_eq!((word(&told, at + 8), word(&told, at + 12)), (blamed, code));
    };
    wrong(false);
    wrong(true);
}

#[test]
fn a_blur_over_64_for_apps_lets_the_window_manager_go() {
    let mut stage = stage(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
    });
    let manager = stage.wm.manager;
    stage.wm.wire.send(manager, SET_APPS_BLUR, &words(&[65]));
    hears_all(&mut stage.server);
    let _ = stage.server.flush();
    let told = error(&stage.wm.wire.ended().0).map(|(code, _)| code);
    assert_eq!(told, Some(INVALID_BLUR));
}

#[test]
fn parts_that_meet_leave_no_line_between_them_on_a_scaled_screen() {
    let (mut stage, _) = papered(|studio, server| {
        let win = studio.shows(server, 60, 40, CLEAR);
        let rows: Vec<(u32, [u32; 4])> = (0..40).map(|y| (ADD, [0, y, 60, 1])).collect();
        asks(studio, server, win.surface, &rows);
    });
    stage.lets_apps_blur(8);
    let onto = Onto {
        scale: 1.25,
        ..Onto::upright(WIDE * 5 / 4, HIGH * 5 / 4)
    };
    let edge = EDGE * 5 / 4;
    let seen = stage.seen(onto, 3);
    let rows = (0..HIGH * 5 / 4).filter(|y| soft(&seen, edge - 1, *y) && soft(&seen, edge, *y));
    assert_eq!(rows.count(), 50);
}

#[test]
fn a_shadow_the_app_draws_itself_stays_clear_of_the_blur_at_every_scale() {
    for left in 88..98 {
        let (mut stage, _) = papered_at([left, TOP], |studio, server| {
            let win = studio.shows(server, 70, 50, CLEAR);
            studio.frames(win, [5, 5, 60, 40]);
            asks(studio, server, win.surface, &[(ADD, [0, 0, 500, 500])]);
        });
        stage.lets_apps_blur(8);
        for scale in [1.25, 1.5, 1.75] {
            let long = |units: i32| (f64::from(units) * scale).round() as i32;
            let onto = Onto {
                scale,
                ..Onto::upright(long(WIDE), long(HIGH))
            };
            stage.server.draws_effects(false);
            let before = stage.seen(onto, 3);
            stage.server.draws_effects(true);
            let seen = stage.seen(onto, 3);
            let (x, y) = (long(left), long(TOP));
            let frame = (x..x + long(60), y..y + long(40));
            let changed = |x: i32, y: i32| before.at((x, y, 1, 1)) != seen.at((x, y, 1, 1));
            for y in 0..long(HIGH) {
                for x in 0..long(WIDE) {
                    let inside = frame.0.contains(&x) && frame.1.contains(&y);
                    assert!(inside || !changed(x, y), "{left} {scale}: {x} {y}");
                }
            }
            for y in frame.1.start + 1..frame.1.end - 1 {
                for x in frame.0.start + 1..long(EDGE + 8) {
                    assert!(changed(x, y), "{left} {scale}: {x} {y}");
                }
            }
        }
    }
}

#[test]
fn a_blur_ends_where_its_window_ends_while_that_changes_its_size() {
    let left = 45;
    let mut win = None;
    let (mut stage, _) = papered_at([left, TOP], |studio, server| {
        let shown = studio.shows(server, 80, 60, CLEAR);
        studio.frames(shown, [10, 10, 60, 40]);
        let parts = [(ADD, [10, 10, 40, 40]), (ADD, [50, 10, 500, 40])];
        asks(studio, server, shown.surface, &parts);
        win = Some(shown);
    });
    let (win, manager, window) = (win.unwrap(), stage.wm.manager, stage.window);
    let line = words(&[0, 100, 0, 0, 1000, 1000]);
    stage.wm.wire.send(manager, ANIMATE_WITH_CURVE, &line);
    stage.server.moves(true);
    stage.lets_apps_blur(8);
    stage.server.moves(true);
    stage.wm.finish(&mut stage.server, MANAGE_DIRTY);
    stage.wm.wire.send(window, PROPOSE, &words(&[50, 40]));
    stage.wm.finish(&mut stage.server, MANAGE_FINISH);
    stage._studio.answered(&mut stage.server, win.xdg);
    let picture = stage._studio.painted(70, 60, CLEAR);
    stage._studio.frames(win, [10, 10, 50, 40]);
    stage._studio.gives(win.surface, picture);
    stage._studio.settles(&mut stage.server);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    assert!(error(&stage.wm.wire.take()).is_none());
    let mut looked = 0;
    for step in 1..100 {
        stage.server.wm.clock += 1;
        stage.server.moves(true);
        let wide = 60.0 - 10.0 * f64::from(step) / 100.0;
        if step % 10 == 5 || step % 3 == 0 {
            continue;
        }
        let end = left + wide.round() as i32;
        let onto = Onto::upright(WIDE, HIGH);
        stage.server.draws_effects(false);
        let before = stage.seen(onto, 3);
        stage.server.draws_effects(true);
        let seen = stage.seen(onto, 3);
        let changed = |x: i32| before.at((x, TOP + 20, 1, 1)) != seen.at((x, TOP + 20, 1, 1));
        let last = (0..WIDE).filter(|x| changed(*x)).max();
        assert_eq!(last, Some(end - 1), "{step}");
        looked += 1;
    }
    assert!(looked > 30, "{looked}");
}

#[test]
fn a_menu_that_asks_for_another_size_keeps_its_blur_until_it_redraws() {
    let mut under = None;
    let (mut stage, _) = papered(|studio, server| {
        under = Some(studio.shows(server, 60, 40, CLEAR));
    });
    stage.lets_apps_blur(8);
    let studio = &mut stage._studio;
    let menu = studio.menu(&mut stage.server, under.unwrap(), 40, 30);
    let picture = studio.painted(50, 40, CLEAR);
    studio.frames(menu, [5, 5, 40, 30]);
    studio.gives(menu.surface, picture);
    let whole = [(ADD, [0, 0, 500, 500])];
    asks(studio, &mut stage.server, menu.surface, &whole);
    studio.settles(&mut stage.server);
    let blurred = |server: &Server| {
        let pictures = server.pictures(bach_model::Point { x: 0, y: 0 });
        let areas: Vec<_> = (pictures.iter().filter(|one| one.is_a_backdrop()))
            .map(|one| one.bounds())
            .collect();
        let [area] = areas[..] else {
            panic!("{areas:?}")
        };
        (area.size.w, area.size.h)
    };
    assert_eq!(blurred(&stage.server), (40.0, 30.0));
    studio.asks_another_size(menu, 60, 30);
    studio.settles(&mut stage.server);
    assert_eq!(stage.server.windows().popups()[0].size.width, 60);
    assert_eq!(blurred(&stage.server), (40.0, 30.0));
    let picture = studio.painted(70, 40, CLEAR);
    studio.frames(menu, [5, 5, 60, 30]);
    studio.gives(menu.surface, picture);
    studio.settles(&mut stage.server);
    assert_eq!(blurred(&stage.server), (60.0, 30.0));
}

#[test]
fn a_part_behind_opaque_pixels_is_not_blurred() {
    let (mut stage, _) = papered(|studio, server| {
        let win = studio.shows(server, 60, 40, CLEAR);
        let opaque = region(studio, &[(ADD, [0, 0, 60, 20])]);
        studio.desk.wire.send(win.surface, 4, &words(&[opaque]));
        let parts = [(ADD, [0, 0, 60, 20]), (ADD, [0, 20, 60, 20])];
        asks(studio, server, win.surface, &parts);
    });
    stage.lets_apps_blur(8);
    let seen = stage.seen(Onto::upright(WIDE, HIGH), 3);
    assert_eq!(seen.at((EDGE - 2, TOP + 19, 1, 1)), RED);
    let [red, _, blue] = channels(seen.at((EDGE - 2, TOP + 20, 1, 1)));
    assert!(red > 100 && blue > 50, "{red} {blue}");
}
