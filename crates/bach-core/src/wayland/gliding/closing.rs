use smithay::backend::allocator::Fourcc;

use super::super::capturing::{Recorder, lit};
use super::super::cards::{WINDOW as OF_THE_CARD, drawn_with, offering};
use super::super::drawing::{Drew, XRGB, YELLOW, onto_screen_at};
use super::super::drawn::Drawn;
use super::super::lifecycle::memory;
use super::super::pointed::{SYNC, StandIn};
use super::super::sharp::part;
use super::super::wire::{heard_from, times_heard_from};
use super::*;
use crate::backend::gpu::Drawing;

const CLOSE: u32 = 4;
const HIDE_FROM_CAPTURE: u32 = 13;
const DESTROY: u32 = 0;
const COMMIT: u32 = 6;
const DAMAGE_BUFFER: u32 = 9;
const SHADOW: u32 = 19;
const KEEP_ON_OUTPUT: u32 = 25;
const SET_GLOW: u32 = 20;
const LINUX_DMABUF: &str = "zwp_linux_dmabuf_v1";

struct Closes {
    desk: Desk,
    gpu: Drawing,
    kept: Textures<GlesTexture>,
    window: u32,
    next_node: u32,
}

fn closes(style: [u32; 2], change: impl FnOnce(&mut Desk, u32)) -> Closes {
    let gpu = on_software();
    let mut desk = desk_on(offering(&gpu));
    let window = desk.opens([0, 0], BLUE);
    let mut one = set(gpu, desk, style, |desk| {
        change(desk, window);
        desk.places(10, 10);
    });
    one.window = window;
    one.after(0);
    one
}

fn set(gpu: Drawing, mut desk: Desk, style: [u32; 2], ends: impl FnOnce(&mut Desk)) -> Closes {
    desk.after(500);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let manager = desk.wm.manager;
    let line = words(&[CLOSE, 100, 0, 0, 1000, 1000]);
    desk.wm.wire.send(manager, CURVE, &line);
    desk.wm.wire.send(manager, NOT, &words(&[OPEN]));
    desk.wm.wire.send(manager, CLOSE_STYLE, &words(&style));
    ends(&mut desk);
    let kept = Textures::default();
    Closes {
        desk,
        gpu,
        kept,
        window: 0,
        next_node: 0,
    }
}

impl Closes {
    fn after(&mut self, ms: u64) -> Onscreen {
        self.desk.passes(ms);
        self.seen()
    }

    fn seen(&mut self) -> Onscreen {
        let (server, onto) = (&mut self.desk.server, Onto::upright(WIDE, HIGH));
        let (renderer, kept) = (self.gpu.renderer(), &mut self.kept);
        onto_keeping::<_, GlesTexture>(renderer, server, onto, self.desk.drawn, kept)
    }

    fn drawn(&mut self) -> Drawn {
        let (server, onto) = (&mut self.desk.server, Onto::upright(WIDE, HIGH));
        let (drawn, refused) = drawn_with(&mut self.gpu, server, &mut self.kept, onto);
        assert_eq!(refused, None);
        drawn
    }

    fn closes(&mut self) {
        let surface = self.desk.opened;
        for id in [surface + 2, surface + 1, surface] {
            self.desk.studio.desk.wire.send(id, DESTROY, &[]);
        }
        self.desk.studio.settles(&mut self.desk.server);
        self.desk.drawn -= 1;
    }
}

#[test]
fn a_closed_window_shrinks_and_turns_clear_with_its_border_after_it_is_gone() {
    let mut one = closes([1, 50], |_, _| ());
    one.closes();
    assert_eq!(one.desk.server.windows().drawn().len(), 1);
    let start = one.after(0);
    assert_eq!(holds(&start, BLUE), Some((100, 40, 60, 40)));
    assert_eq!(start.at((99, 60, 1, 1)), GREEN);
    let half = one.after(50);
    let blue = |x, y| close_to(half.at((x, y, 1, 1)), [0, 0, 0x80]);
    let green = |x, y| close_to(half.at((x, y, 1, 1)), [0, 0x80, 0]);
    assert!(blue(108, 60) && blue(151, 60) && blue(130, 45) && blue(130, 74));
    assert!(green(106, 60) && green(153, 60) && green(130, 43));
    assert_eq!(half.at((104, 60, 1, 1)), half.at((190, 90, 1, 1)));
    let end = one.after(50);
    assert_eq!(end.at((130, 60, 1, 1)), end.at((190, 90, 1, 1)));
    assert_eq!(red(&end), (10, 10, 40, 20));
    assert!(!one.desk.server.moving());
    assert_eq!(one.kept.left(), 1);
}

#[test]
fn a_window_closed_behind_another_stays_behind_it_and_takes_its_shadow_along() {
    let mut one = closes([0, 0], |desk, window| {
        let shadow = words(&[10, 0xffff_0000, 0, 0]);
        desk.wm.wire.send(window, SHADOW, &shadow);
    });
    let win = one.desk.studio.shows(&mut one.desk.server, 20, 20, RED);
    one.desk.studio.settles(&mut one.desk.server);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    let heard = one.desk.wm.finish(&mut one.desk.server, RENDER_FINISH);
    let above = one.desk.wm.made(&heard, WINDOW)[0];
    let above = one.desk.wm.node(above);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    let at = words(&[120, 50]);
    one.desk.wm.wire.send(above, SET_POSITION, &at);
    one.desk.places(10, 10);
    one.desk.studio.settles(&mut one.desk.server);
    assert!(win.surface > 0);
    one.desk.drawn = 3;
    let shade = channels(one.after(0).at((130, 86, 1, 1)))[0];
    assert!(shade > 0x20);
    one.closes();
    one.after(0);
    let half = one.after(50);
    assert_eq!(half.at((130, 60, 1, 1)), RED);
    assert!(close_to(half.at((110, 60, 1, 1)), [0, 0, 0x80]));
    let left = channels(half.at((130, 86, 1, 1)))[0];
    assert!((left - shade / 2).abs() < 4, "{left} {shade}");
}

#[test]
fn a_closed_window_turns_clear_together_with_the_blur_behind_it() {
    for corners in [0, 8] {
        for real in [0, 1] {
            let gpu = on_software();
            let mut desk = desk_on(offering(&gpu));
            desk.opens_over_red_and_green(corners, 100, real);
            let mut one = set(gpu, desk, [0, 0], |desk| desk.places(110, 50));
            one.after(0);
            assert_eq!(one.after(500).at((130, 60, 1, 1)), BLUE);
            one.closes();
            one.after(0);
            let seen = one.after(50).at((130, 60, 1, 1));
            let [red, _, blue] = channels(seen);
            assert!((blue - 0x80).abs() < 4, "{corners} {real} {seen:x}");
            assert!(red >= 0x7c, "{corners} {real} {seen:x}");
        }
    }
}

impl Closes {
    fn draws_with_the_card(&mut self, drew: Drew) -> u32 {
        let studio = &mut self.desk.studio;
        let door = studio.desk.door(&mut self.desk.server, LINUX_DMABUF, 5);
        let (_, buffer) = studio.drew(door, false, drew);
        studio.gives(self.desk.opened, buffer);
        studio.settles(&mut self.desk.server);
        buffer
    }

    fn adds(&mut self, color: u32) -> u32 {
        let Desk {
            studio, server, wm, ..
        } = &mut self.desk;
        let win = studio.shows(server, 40, 20, color);
        studio.settles(server);
        wm.finish(server, MANAGE_FINISH);
        let heard = wm.finish(server, RENDER_FINISH);
        let window = wm.made(&heard, WINDOW)[0];
        let node = wm.node(window);
        self.next_node = node;
        wm.finish(server, MANAGE_FINISH);
        wm.wire.send(node, SET_POSITION, &words(&[10, 50]));
        self.desk.places(10, 10);
        self.desk.drawn += 1;
        win.surface
    }

    fn turns(&mut self) {
        let renderer = self.gpu.renderer();
        (self.desk.server).tries_card_pictures(Some((renderer, &mut self.kept)));
    }

    fn hears(&mut self, buffer: u32) -> bool {
        let told = self.desk.studio.desk.wire.read(&mut self.desk.server);
        heard_from(&told, buffer)
    }
}

const BY_THE_CARD: Drew = Drew {
    width: 60,
    height: 40,
    stride: 256,
    color: YELLOW,
    ..OF_THE_CARD
};

#[test]
fn a_picture_of_the_card_is_copied_once_before_the_app_gets_it_back() {
    for unmaps in [false, true] {
        let mut one = closes([1, 50], |_, _| ());
        let buffer = one.draws_with_the_card(BY_THE_CARD);
        one.desk.passes(500);
        assert!(one.drawn().read_an_app);
        one.turns();
        assert!(!one.hears(buffer));
        if unmaps {
            let surface = one.desk.opened;
            one.desk.studio.gives(surface, 0);
            one.desk.drawn -= 1;
            assert!(!one.hears(buffer));
            one.turns();
            assert!(one.hears(buffer));
        } else {
            one.desk.studio.desk.wire.send(buffer, 0, &[]);
            one.closes();
            one.turns();
        }
        one.desk.studio.paints_over_all(RED);
        one.desk.passes(0);
        let first = one.drawn();
        assert!(first.read_an_app && first.motion);
        one.desk.passes(50);
        let later = one.drawn();
        assert!(!later.read_an_app && later.motion);
        let seen = one.seen().at((130, 60, 1, 1));
        assert!(close_to(seen, [0x80, 0x80, 0]), "{seen:x}");
        one.desk.passes(50);
        assert!(!one.drawn().motion);
    }
}

#[test]
fn the_point_of_a_closing_picture_is_reached_only_after_it_was_copied() {
    for unmaps in [false, true] {
        let mut one = closes([1, 50], |_, _| ());
        let (card, file) = (StandIn::default(), memory("bach-closing-point"));
        card.finishes(&file, 0);
        let surface = one.desk.opened;
        let (app, server) = (&mut one.desk.studio.desk, &mut one.desk.server);
        server.takes_points(Some(Box::new(card.clone())));
        let door = app.door(server, SYNC, 1);
        let (synced, line) = (app.wire.id(), app.wire.id());
        app.wire.send(door, 1, &words(&[synced, surface]));
        app.wire.send_file(door, 2, &words(&[line]), file.as_fd());
        app.wire.send(synced, 1, &words(&[line, 0, 0]));
        app.wire.send(synced, 2, &words(&[line, 0, 1]));
        let buffer = one.draws_with_the_card(BY_THE_CARD);
        one.desk.passes(500);
        assert!(one.drawn().read_an_app);
        one.turns();
        if unmaps {
            one.desk.studio.gives(surface, 0);
            one.desk.drawn -= 1;
            assert!(!one.hears(buffer));
        } else {
            one.closes();
        }
        assert!(!one.desk.server.owes_points());
        one.turns();
        assert_eq!(card.reached(&file), 0);
        assert!(one.desk.server.owes_points());
        one.desk.server.reaches_points(None);
        assert_eq!(card.reached(&file), 1);
        one.desk.passes(0);
        assert!(one.drawn().motion);
    }
}

#[test]
fn a_window_whose_last_seen_picture_the_app_already_has_back_is_gone_at_once() {
    for turns in [false, true] {
        let mut one = closes([0, 0], |_, _| ());
        one.draws_with_the_card(BY_THE_CARD);
        one.desk.passes(500);
        assert!(one.drawn().read_an_app);
        one.draws_with_the_card(BY_THE_CARD);
        one.closes();
        if turns {
            one.turns();
        }
        one.desk.passes(0);
        assert!(!one.drawn().read_an_app);
        assert_eq!(holds(&one.seen(), YELLOW), None);
    }
}

#[test]
fn a_part_of_a_picture_in_memory_is_copied_without_more_time_for_the_frame() {
    let mut one = closes([0, 0], |_, _| ());
    let (studio, server) = (&mut one.desk.studio, &mut one.desk.server);
    let looks = view(&mut studio.desk, server, one.desk.opened);
    part(&mut studio.desk, looks, [10.0, 10.0, 40.0, 20.0]);
    let picture = studio.painted(60, 40, YELLOW);
    studio.gives(one.desk.opened, picture);
    studio.settles(server);
    one.after(500);
    one.closes();
    one.turns();
    one.desk.passes(0);
    let first = one.drawn();
    assert!(first.motion && !first.read_an_app);
    assert_eq!(holds(&one.seen(), YELLOW), Some((100, 40, 40, 20)));
}

#[test]
fn a_frame_knows_that_it_reads_an_app_when_the_blur_under_the_picture_is_left_out() {
    let gpu = on_software();
    let mut desk = desk_on(offering(&gpu));
    desk.opens_over_red_and_green(0, 100, 0);
    let mut one = set(gpu, desk, [0, 0], |desk| desk.places(110, 50));
    one.draws_with_the_card(Drew {
        format: Fourcc::Xrgb8888,
        ..BY_THE_CARD
    });
    one.after(500);
    one.drawn();
    one.closes();
    one.turns();
    one.desk.passes(0);
    assert!(one.drawn().read_an_app);
    assert!(!one.drawn().read_an_app);
}

#[test]
fn an_enlarged_copy_still_counts_when_the_app_frees_the_picture_it_was_made_from() {
    let mut one = closes([0, 0], |_, _| ());
    let (studio, server) = (&mut one.desk.studio, &mut one.desk.server);
    let looks = view(&mut studio.desk, server, one.desk.opened);
    part(&mut studio.desk, looks, [10.0, 10.0, 20.0, 20.0]);
    sized(&mut studio.desk, looks, 60, 40);
    let buffer = one.draws_with_the_card(BY_THE_CARD);
    one.after(500);
    let room = one.kept.room();
    assert!(room > 0);
    one.desk.studio.desk.wire.send(buffer, 0, &[]);
    one.closes();
    one.turns();
    assert_eq!((one.kept.left(), one.kept.room()), (2, room));
    one.after(0);
    assert_eq!((one.kept.left(), one.kept.room()), (2, room));
    one.after(100);
    assert_eq!((one.kept.left(), one.kept.room()), (1, 0));
}

#[test]
fn a_menu_of_a_closed_window_is_gone_at_once() {
    let mut one = closes([0, 0], |_, _| ());
    let surface = one.desk.opened;
    let win = Win {
        surface,
        xdg: surface + 1,
    };
    let menu = one.desk.studio.menu(&mut one.desk.server, win, 20, 10);
    let picture = one.desk.studio.painted(20, 10, YELLOW);
    one.desk.studio.gives(menu.surface, picture);
    one.desk.studio.settles(&mut one.desk.server);
    one.desk.drawn = 3;
    assert!(holds(&one.after(0), YELLOW).is_some());
    let wire = &mut one.desk.studio.desk.wire;
    for id in [menu.xdg + 1, menu.xdg, menu.surface] {
        wire.send(id, DESTROY, &[]);
    }
    one.closes();
    one.desk.drawn = 1;
    let seen = one.after(0);
    assert_eq!(holds(&seen, YELLOW), None);
    assert_eq!(holds(&seen, BLUE), Some((100, 40, 60, 40)));
}

#[test]
fn a_window_that_closes_over_a_hidden_one_blurs_nothing_of_it_once_a_screen_is_captured() {
    let gpu = on_software();
    let mut desk = desk_on(offering(&gpu));
    desk.server.offers_capture();
    desk.server.outputs(&[lit(1, "DP-1", 0)]);
    desk.opens_over_red_and_green(0, 100, 1);
    let mut one = set(gpu, desk, [0, 0], |desk| {
        desk.wm.wire.send(desk.window, HIDE_FROM_CAPTURE, &[]);
        desk.places(110, 50);
    });
    one.after(0);
    one.after(500);
    one.closes();
    one.after(0);
    one.after(50);
    assert!(one.drawn().real_blurs);
    let Desk { server, studio, .. } = &mut one.desk;
    let recorder = Recorder::new(server, studio);
    recorder.session(&mut studio.desk.wire, 0);
    studio.settles(server);
    assert!(server.is_captured() && server.shows_unseen());
    let drawn = one.drawn();
    assert!(drawn.blurs && !drawn.real_blurs, "{drawn:?}");
}

#[test]
fn a_closed_window_hidden_from_capture_is_still_one_while_it_is_seen() {
    let mut one = closes([0, 0], |desk, window| {
        desk.wm.wire.send(window, HIDE_FROM_CAPTURE, &[]);
    });
    assert!(one.desk.server.shows_unseen());
    one.closes();
    one.after(0);
    assert!(one.desk.server.shows_unseen());
    one.after(100);
    assert!(!one.desk.server.shows_unseen());
}

#[test]
fn a_closed_window_is_gone_at_once_when_frames_fail_or_the_cpu_draws() {
    for cpu in [false, true] {
        let mut one = closes([0, 0], |_, _| ());
        one.closes();
        one.after(0);
        if cpu {
            one.desk.server.moves(false);
        } else {
            one.desk.server.arrive();
        }
        assert_eq!(holds(&one.seen(), BLUE), None);
        assert_eq!(one.kept.left(), usize::from(!cpu));
    }
}

#[test]
fn the_last_pictures_of_the_card_go_when_every_screen_is_dark() {
    let mut one = closes([0, 0], |_, _| ());
    assert_eq!(one.kept.left(), 2);
    one.kept.forget_gone(|_| false);
    assert_eq!(one.kept.left(), 0);
}

#[test]
fn a_copy_that_does_not_fit_leaves_the_room_to_the_next_window() {
    let mut one = closes([0, 0], |_, _| ());
    one.kept = Textures::with_room_for_copies(3000);
    let first = one.desk.opened;
    let second = one.adds(BLUE);
    let below = one.desk.studio.child(first, 0, 0, false);
    let (studio, server) = (&mut one.desk.studio, &mut one.desk.server);
    for (surface, [wide, high], color) in [
        (below, [40.0, 30.0], YELLOW),
        (first, [59.0, 39.0], YELLOW),
        (second, [39.0, 19.0], BLUE),
    ] {
        let looks = view(&mut studio.desk, server, surface);
        part(&mut studio.desk, looks, [1.0, 1.0, wide, high]);
        let picture = studio.painted(60, 40, color);
        studio.gives(surface, picture);
    }
    studio.settles(server);
    one.desk.drawn = 4;
    one.after(500);
    one.closes();
    one.desk.opened = second;
    one.closes();
    one.turns();
    one.desk.drawn = 1;
    let seen = one.after(0);
    assert_eq!(holds(&seen, YELLOW), None);
    assert!(holds(&seen, BLUE).is_some());
}

#[test]
fn a_frame_in_the_same_turn_as_the_closing_still_shows_the_picture() {
    let mut one = closes([0, 0], |_, _| ());
    let buffer = one.draws_with_the_card(BY_THE_CARD);
    one.after(500);
    let surface = one.desk.opened;
    one.desk.studio.gives(surface, 0);
    one.desk.studio.settles(&mut one.desk.server);
    one.desk.drawn -= 1;
    one.desk.passes(0);
    let drawn = one.drawn();
    assert!(drawn.read_an_app && drawn.motion);
    assert!(!one.hears(buffer));
    one.turns();
    assert!(one.hears(buffer));
    assert!(holds(&one.seen(), YELLOW).is_some());
}

#[test]
fn a_picture_that_is_shown_and_waits_when_its_part_goes_is_given_back_once() {
    let mut one = closes([0, 0], |_, _| ());
    let surface = one.desk.opened;
    let child = one.desk.studio.child(surface, 0, 0, false);
    let door = one
        .desk
        .studio
        .desk
        .door(&mut one.desk.server, LINUX_DMABUF, 5);
    let (_, buffer) = one.desk.studio.drew(door, false, BY_THE_CARD);
    let below = one.desk.studio.painted(60, 40, BLUE);
    one.desk.studio.gives(child, buffer);
    one.desk.studio.gives(surface, below);
    one.desk.studio.settles(&mut one.desk.server);
    one.desk.drawn += 1;
    one.after(500);
    one.desk.studio.gives(child, buffer);
    assert!(!one.hears(buffer));
    one.desk.studio.desk.wire.send(child, DESTROY, &[]);
    assert!(!one.hears(buffer));
    one.turns();
    let told = one.desk.studio.desk.wire.read(&mut one.desk.server);
    assert_eq!(times_heard_from(&told, buffer), 1);
}

#[test]
fn a_window_that_came_back_unseen_does_not_close_with_its_earlier_picture() {
    for turns in [false, true] {
        let mut one = closes([0, 0], |_, _| ());
        let surface = one.desk.opened;
        one.desk.studio.gives(surface, 0);
        one.desk.studio.settles(&mut one.desk.server);
        if turns {
            one.turns();
        }
        one.desk.studio.gives(surface, 0);
        one.desk.studio.answered(&mut one.desk.server, surface + 1);
        let picture = one.desk.studio.painted(60, 40, YELLOW);
        one.desk.studio.gives(surface, picture);
        one.desk.studio.settles(&mut one.desk.server);
        for _ in 0..2 {
            one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
            one.desk.wm.finish(&mut one.desk.server, RENDER_FINISH);
        }
        one.desk.passes(0);
        if turns {
            one.turns();
        }
        assert_eq!(one.desk.server.windows().drawn().len(), 2);
        one.desk.studio.gives(surface, 0);
        one.desk.studio.settles(&mut one.desk.server);
        one.desk.passes(0);
        assert!(one.desk.server.motions.closes());
        one.turns();
        one.desk.drawn = 1;
        let seen = one.after(0);
        assert_eq!([BLUE, YELLOW].map(|color| holds(&seen, color)), [None; 2]);
        assert!(!one.desk.server.moving());
    }
}

#[test]
fn a_closed_window_that_cannot_be_shown_hides_no_later_frame_from_capture() {
    let mut one = closes([0, 0], |desk, window| {
        desk.wm.wire.send(window, HIDE_FROM_CAPTURE, &[]);
    });
    one.draws_with_the_card(BY_THE_CARD);
    one.after(500);
    one.draws_with_the_card(BY_THE_CARD);
    assert!(one.desk.server.shows_unseen());
    one.closes();
    one.desk.passes(0);
    assert!(one.desk.server.shows_unseen());
    one.drawn();
    assert!(!one.desk.server.shows_unseen());
}

#[test]
fn a_picture_that_two_windows_show_is_given_back_only_after_the_copy() {
    let mut one = closes([0, 0], |_, _| ());
    let buffer = one.draws_with_the_card(BY_THE_CARD);
    let (surface, other) = (one.desk.opened, one.desk.win.surface);
    one.desk.studio.gives(other, buffer);
    one.desk.studio.settles(&mut one.desk.server);
    one.after(500);
    one.desk.studio.gives(surface, 0);
    let next = one.desk.studio.painted(40, 20, RED);
    one.desk.studio.gives(other, next);
    assert!(!one.hears(buffer));
    one.turns();
    let told = one.desk.studio.desk.wire.read(&mut one.desk.server);
    assert_eq!(times_heard_from(&told, buffer), 1);
    one.desk.drawn = 1;
    assert!(holds(&one.after(0), YELLOW).is_some());
}

#[test]
fn a_window_drawn_last_when_it_was_clear_closes_with_its_border() {
    let gpu = on_software();
    let mut one = set(gpu, desk(), [0, 0], |desk| desk.places(10, 10));
    one.desk.opens([0, 0], BLUE);
    assert_eq!(holds(&one.after(0), BLUE), None);
    one.desk.passes(50);
    one.closes();
    let half = one.after(0);
    assert!(close_to(half.at((130, 60, 1, 1)), [0, 0, 0x80]));
    assert!(close_to(half.at((99, 60, 1, 1)), [0, 0x80, 0]));
}

#[test]
fn a_copy_that_nobody_needs_any_more_leaves_its_room_to_the_next_window() {
    let mut one = closes([0, 0], |_, _| ());
    one.kept = Textures::with_room_for_copies(3000);
    one.draws_with_the_card(BY_THE_CARD);
    let next = one.adds(BLUE);
    let first = std::mem::replace(&mut one.desk.opened, next);
    one.draws_with_the_card(BY_THE_CARD);
    one.after(500);
    one.desk.opened = first;
    one.closes();
    one.turns();
    assert_eq!(one.kept.room(), 62 * 42);
    one.desk.passes(100);
    one.desk.opened = next;
    one.closes();
    one.turns();
    one.desk.drawn = 1;
    assert!(holds(&one.after(0), YELLOW).is_some());
}

#[test]
fn the_last_picture_of_a_window_kept_on_another_screen_counts_against_the_room_for_copies() {
    let rooms = [3000, 30_000].map(|most| {
        let mut one = closes([0, 0], |_, _| ());
        one.kept = Textures::with_room_for_copies(most);
        let both = [lit(1, "DP-1", 0), lit(2, "DP-2", WIDE)].map(|lit| lit.spot());
        one.desk.server.screens(&both);
        one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
        let kept = words(&[one.desk.output]);
        one.desk.wm.wire.send(one.window, KEEP_ON_OUTPUT, &kept);
        one.desk.places(10, 10);
        one.draws_with_the_card(BY_THE_CARD);
        let next = one.adds(BLUE);
        one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
        one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
        let there = words(&[WIDE.cast_unsigned() + 10, 50]);
        one.desk.wm.wire.send(one.next_node, SET_POSITION, &there);
        one.desk.places(10, 10);
        one.desk.passes(500);
        one.desk.drawn = 2;
        one.seen();
        one.closes();
        one.turns();
        assert_eq!(one.kept.room(), 62 * 42);
        let (studio, server) = (&mut one.desk.studio, &mut one.desk.server);
        let looks = view(&mut studio.desk, server, next);
        part(&mut studio.desk, looks, [1.0, 1.0, 39.0, 19.0]);
        sized(&mut studio.desk, looks, 60, 40);
        let picture = studio.painted(60, 40, BLUE);
        studio.gives(next, picture);
        studio.settles(server);
        let onto = Onto::upright(WIDE, HIGH);
        let right = Point { x: WIDE, y: 0 };
        let (renderer, server) = (one.gpu.renderer(), &mut one.desk.server);
        onto_screen_at::<_, GlesTexture>(right, renderer, server, onto, &mut one.kept);
        one.kept.room()
    });
    assert_eq!(rooms[0], 62 * 42);
    assert!(rooms[1] > 3000, "{rooms:?}");
}

fn closes_on_the_way(
    red: (u32, u32),
    before: impl Fn(&mut Desk, u32),
    change: impl Fn(&mut Desk, u32),
) -> Onscreen {
    let [unseen, seen] = [false, true].map(|looks| {
        let mut one = closes([0, 0], &before);
        let desk = &mut one.desk;
        desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
        desk.wm.wire.send(desk.seat, CLEAR_FOCUS, &[]);
        desk.wm.finish(&mut desk.server, MANAGE_FINISH);
        for kind in [FADE, BORDER_COLOR] {
            let line = words(&[kind, 100, 0, 0, 1000, 1000]);
            desk.wm.wire.send(desk.wm.manager, CURVE, &line);
        }
        desk.places(10, 10);
        one.after(500);
        let (desk, window) = (&mut one.desk, one.window);
        desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
        change(desk, window);
        desk.wm.wire.send(desk.wm.manager, NOT, &words(&[MOVE]));
        desk.places(red.0, red.1);
        one.desk.passes(50);
        if looks {
            one.seen();
        }
        one.closes();
        one.after(0)
    });
    for (x, y) in (60..190).flat_map(|x| (10..100).map(move |y| (x, y))) {
        let [one, other] = [&unseen, &seen].map(|all| channels(all.at((x, y, 1, 1))));
        let far = one.iter().zip(&other).any(|(a, b)| (a - b).abs() > 1);
        assert!(!far, "{x} {y}: {one:x?} {other:x?}");
    }
    seen
}

#[test]
fn a_window_that_closes_while_its_looks_change_goes_on_from_that_moment() {
    let seen = closes_on_the_way(
        (10, 10),
        |_, _| (),
        |desk, window| {
            desk.wm.finish(&mut desk.server, MANAGE_FINISH);
            let wire = &mut desk.wm.wire;
            wire.send(window, SET_BORDER, &words(&[2, RED, RED]));
            wire.send(window, SET_OPACITY, &words(&[0, 0]));
        },
    );
    assert!(close_to(seen.at((130, 60, 1, 1)), [0, 0, 0x80]));
    assert!(close_to(seen.at((99, 60, 1, 1)), [0x80, 0x80, 0]));
}

#[test]
fn a_window_without_alpha_that_closes_while_it_turns_clear_keeps_its_blur() {
    closes_on_the_way(
        (110, 50),
        |desk, window| {
            let solid = desk.studio.laid_out(60, 40, 240, XRGB, BLUE);
            desk.studio.gives(desk.opened, solid);
            wallpaper(&mut desk.studio, &mut desk.server, [GREEN, GREEN]);
            desk.drawn += 2;
            desk.wm.wire.send(window, SET_WALLPAPER_BLUR, &words(&[8]));
        },
        |desk, window| {
            desk.wm.finish(&mut desk.server, MANAGE_FINISH);
            desk.wm.wire.send(window, SET_OPACITY, &words(&[0, 0]));
        },
    );
}

#[test]
fn a_glow_that_comes_with_the_keyboard_is_there_when_the_window_closes_on_the_way() {
    for shadow in [None, Some([10, 0xffff_0000, 0, 0])] {
        let seen = closes_on_the_way(
            (10, 10),
            |desk, window| {
                let wire = &mut desk.wm.wire;
                wire.send(window, SET_GLOW, &words(&[20, BLUE]));
                if let Some(shadow) = shadow {
                    wire.send(window, SHADOW, &words(&shadow));
                }
            },
            |desk, window| {
                desk.wm.wire.send(desk.seat, FOCUS, &words(&[window]));
                desk.wm.finish(&mut desk.server, MANAGE_FINISH);
            },
        );
        assert!(channels(seen.at((130, 88, 1, 1)))[2] > 0x10);
    }
}

#[test]
fn the_shadow_at_the_corners_goes_with_a_border_that_turns_clear() {
    closes_on_the_way(
        (10, 10),
        |desk, window| {
            let wire = &mut desk.wm.wire;
            wire.send(window, SET_CORNERS, &words(&[12]));
            wire.send(window, SHADOW, &words(&[10, 0xffff_0000, 0, 0]));
        },
        |desk, window| {
            desk.wm.finish(&mut desk.server, MANAGE_FINISH);
            let border = words(&[2, 0, 0]);
            desk.wm.wire.send(window, SET_BORDER, &border);
        },
    );
}

#[test]
fn a_closed_window_keeps_its_picture_while_the_app_goes_on_changing_a_part_of_it() {
    for seen_first in [false, true] {
        let mut one = closes([0, 0], |_, _| ());
        let surface = one.desk.opened;
        let part = one.desk.studio.child(surface, 0, 0, false);
        let yellow = one.desk.studio.painted(10, 10, YELLOW);
        one.desk.studio.gives(part, yellow);
        one.desk.studio.desk.wire.send(surface, COMMIT, &[]);
        one.desk.studio.settles(&mut one.desk.server);
        one.desk.drawn += 1;
        assert_eq!(holds(&one.after(0), YELLOW), Some((100, 40, 10, 10)));
        one.desk.studio.gives(surface, 0);
        one.desk.studio.settles(&mut one.desk.server);
        one.desk.drawn -= 2;
        if seen_first {
            one.after(0);
        }
        let green = one.desk.studio.painted(10, 10, GREEN);
        let changed = words(&[0, 0, 5, 10]);
        let wire = &mut one.desk.studio.desk.wire;
        wire.send(part, DAMAGE_BUFFER, &changed);
        one.desk.studio.gives(part, green);
        one.desk.studio.desk.wire.send(surface, COMMIT, &[]);
        one.desk.studio.settles(&mut one.desk.server);
        for _ in 0..2 {
            assert_eq!(holds(&one.after(0), YELLOW), Some((100, 40, 10, 10)));
        }
        assert!(one.desk.server.moving());
    }
}

#[test]
fn a_part_that_moves_on_to_another_window_leaves_its_picture_to_the_closed_one() {
    let mut one = closes([0, 0], |_, _| ());
    let (surface, other) = (one.desk.opened, one.desk.win.surface);
    let part = one.desk.studio.child(surface, 0, 0, false);
    let yellow = one.desk.studio.painted(10, 10, YELLOW);
    one.desk.studio.gives(part, yellow);
    one.desk.studio.desk.wire.send(surface, COMMIT, &[]);
    one.desk.studio.settles(&mut one.desk.server);
    one.desk.drawn += 1;
    assert_eq!(holds(&one.after(0), YELLOW), Some((100, 40, 10, 10)));
    one.kept.takes_loaded();
    one.desk.studio.gives(surface, 0);
    one.desk.studio.desk.wire.send(part + 1, DESTROY, &[]);
    one.desk.studio.joins((part, other), 0, 0, false);
    one.desk.drawn -= 1;
    for (color, area, bytes) in [
        (0xff00_ffff, (10, 10, 10, 10), 10 * 10 * 4),
        (0xffff_00ff, (10, 10, 5, 10), 5 * 10 * 4),
    ] {
        let picture = one.desk.studio.painted(10, 10, color);
        let wire = &mut one.desk.studio.desk.wire;
        wire.send(part, DAMAGE_BUFFER, &words(&[0, 0, 5, 10]));
        one.desk.studio.gives(part, picture);
        one.desk.studio.desk.wire.send(other, COMMIT, &[]);
        one.desk.studio.settles(&mut one.desk.server);
        for _ in 0..2 {
            let seen = one.after(0);
            assert_eq!(holds(&seen, YELLOW), Some((100, 40, 10, 10)));
            assert_eq!(holds(&seen, color), Some(area));
        }
        assert_eq!(one.kept.takes_loaded().bytes, bytes);
    }
    assert!(one.desk.server.moving());
}
