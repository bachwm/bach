use std::collections::HashSet;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

use super::lifecycle::{Dice, SEEDS, memory, open_as, server, settles_at, stay};
use super::pictures::{Easel, ends_clean};
use super::wire::{answered, bind, error, hears_all, senders, words};
use super::*;

pub(super) struct Tree {
    pub(super) app: Easel,
    pub(super) subcompositor: u32,
}

impl Tree {
    pub(super) fn new(server: &mut Server, file: &OwnedFd) -> Tree {
        let mut app = Easel::new(server, file);
        let subcompositor = app.desk.wire.id();
        let door = bind(app.desk.names.2, "wl_subcompositor", 1, subcompositor);
        app.desk.wire.send(app.desk.registry, 0, &door);
        Tree { app, subcompositor }
    }

    pub(super) fn under(&mut self, parent: u32) -> (u32, u32) {
        let child = self.app.surface();
        let role = self.join(child, parent);
        (child, role)
    }

    pub(super) fn join(&mut self, child: u32, parent: u32) -> u32 {
        let role = self.app.desk.wire.id();
        self.app
            .desk
            .wire
            .send(self.subcompositor, 1, &words(&[role, child, parent]));
        role
    }

    pub(super) fn alone(&mut self, role: u32) {
        self.app.desk.wire.send(role, 5, &[]);
    }

    pub(super) fn with_parent(&mut self, role: u32) {
        self.app.desk.wire.send(role, 4, &[]);
    }

    fn commits(&mut self, server: &mut Server, surface: u32, times: usize) {
        for round in 0..times {
            self.app.commit(surface);
            if round % 32 == 31 {
                hears_all(server);
            }
        }
    }

    pub(super) fn frame(&mut self, surface: u32) -> u32 {
        let callback = self.app.desk.wire.id();
        self.app.desk.wire.send(surface, 3, &words(&[callback]));
        callback
    }

    fn lost_picture(&mut self, file: &OwnedFd, surface: u32, commits: bool) {
        let wire = &mut self.app.desk.wire;
        let pool = wire.id();
        wire.send_file(self.app.desk.shm, 0, &words(&[pool, 4096]), file.as_fd());
        let buffer = wire.id();
        wire.send(pool, 0, &words(&[buffer, 0, 1, 1, 4, 0]));
        wire.send(surface, 1, &words(&[buffer, 0, 0]));
        if commits {
            wire.send(surface, 6, &[]);
        }
        wire.send(buffer, 0, &[]);
        wire.send(pool, 1, &[]);
    }

    fn commits_lost_pictures(
        &mut self,
        server: &mut Server,
        file: &OwnedFd,
        surface: u32,
        times: usize,
    ) {
        for round in 0..times {
            self.lost_picture(file, surface, true);
            if round % 32 == 31 {
                hears_all(server);
            }
        }
    }

    fn wait(&mut self, server: &mut Server) -> usize {
        assert!(answered(&mut self.app.desk.wire, server));
        assert_eq!(server.said(), Vec::<String>::new());
        assert_eq!(server.waits.now(), 0);
        assert!(server.leaving.is_empty());
        server.joined.len()
    }

    fn answered(&mut self, server: &mut Server, asked: &[u32]) -> Vec<u32> {
        hears_all(server);
        server.tick();
        senders(&self.app.desk.wire.read(server))
            .into_iter()
            .filter(|from| asked.contains(from))
            .collect()
    }
}

fn applied<T>(server: &Server, wanted: u32, read: impl FnOnce(&SurfaceAttributes) -> T) -> T {
    let surface = server
        .surfaces
        .iter()
        .filter_map(|surface| surface.upgrade().ok())
        .find(|surface| surface.id().protocol_id() == wanted)
        .unwrap();
    with_states(&surface, |states| {
        read(states.cached_state.get::<SurfaceAttributes>().current())
    })
}

pub(super) fn scale_of(server: &Server, wanted: u32) -> (i32, bool) {
    applied(server, wanted, |surface| {
        (surface.buffer_scale, surface.opaque_region.is_some())
    })
}

fn files(name: &str, held: usize, when: &str) {
    settles_at(name, (2 + held, 1 + held), when);
}

#[test]
fn what_a_subsurface_commits_waits_for_its_parent_and_is_then_shown() {
    let file = memory("bach-sub-waits");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, _) = tree.under(window);
    let pictures = [tree.app.buffer(), tree.app.buffer(), tree.app.buffer()];
    for picture in pictures {
        tree.app.gives(part, picture);
    }
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 1, 0]);
    assert_eq!(tree.wait(&mut server), 1);
    assert!(server.shown.is_empty());
    tree.app.commit(window);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0, 0]);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    tree.app.gives(part, pictures[2]);
    tree.app.gives(part, 0);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0, 0]);
    assert_eq!(server.shown.buffers(), 1);
    tree.app.commit(window);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0, 1]);
    assert!(server.shown.is_empty());
    assert_eq!(tree.wait(&mut server), 0);
    ends_clean(tree.app, server);
}

#[test]
fn frames_a_subsurface_asked_for_are_answered_after_its_parent_commits_and_in_order() {
    let file = memory("bach-sub-frames");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, _) = tree.under(window);
    let mut asked = Vec::new();
    for _ in 0..3 {
        asked.push(tree.frame(part));
        asked.push(tree.frame(part));
        tree.app.commit(part);
    }
    let late = tree.frame(part);
    assert_eq!(tree.wait(&mut server), 1);
    assert!(tree.answered(&mut server, &asked).is_empty());
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(
        tree.answered(&mut server, &[asked.clone(), vec![late]].concat()),
        asked
    );
    tree.app.commit(window);
    assert!(tree.answered(&mut server, &[late]).is_empty());
    tree.app.commit(part);
    assert!(tree.answered(&mut server, &[late]).is_empty());
    tree.app.commit(window);
    assert_eq!(tree.answered(&mut server, &[late]), [late]);
    ends_clean(tree.app, server);
}

#[test]
fn a_picture_the_app_has_not_committed_is_not_shown_with_the_parent() {
    let file = memory("bach-sub-uncommitted");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, _) = tree.under(window);
    let (inner, _) = tree.under(part);
    let pictures = [tree.app.buffer(), tree.app.buffer()];
    tree.app.attach(part, pictures[0]);
    tree.app.attach(inner, pictures[1]);
    tree.commits(&mut server, window, 2);
    assert_eq!(tree.wait(&mut server), 0);
    assert!(server.shown.is_empty());
    tree.app.commit(inner);
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    tree.app.commit(part);
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 2);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    ends_clean(tree.app, server);
}

#[test]
fn a_scale_the_app_has_not_committed_is_not_applied_with_the_parent() {
    let file = memory("bach-sub-scale");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, role) = tree.under(window);
    let scale = |tree: &mut Tree, to: u32| tree.app.desk.wire.send(part, 8, &words(&[to]));
    scale(&mut tree, 2);
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(scale_of(&server, part), (1, false));
    tree.app.commit(part);
    assert_eq!(tree.wait(&mut server), 1);
    assert_eq!(scale_of(&server, part), (1, false));
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(scale_of(&server, part), (2, false));
    scale(&mut tree, 3);
    tree.app.commit(part);
    scale(&mut tree, 4);
    let region = tree.app.desk.wire.id();
    let compositor = tree.app.desk.compositor;
    tree.app.desk.wire.send(compositor, 1, &words(&[region]));
    tree.app.desk.wire.send(part, 4, &words(&[region]));
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(scale_of(&server, part), (3, false));
    tree.app.commit(window);
    tree.alone(role);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(scale_of(&server, part), (3, false));
    tree.app.commit(part);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(scale_of(&server, part), (4, true));
    ends_clean(tree.app, server);
}

#[test]
fn moves_that_waited_are_applied_added_up() {
    let file = memory("bach-sub-moves");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, _) = tree.under(window);
    let picture = tree.app.buffer();
    for by in [3, 5] {
        tree.app.desk.wire.send(part, 1, &words(&[picture, by, 1]));
        tree.app.commit(part);
    }
    tree.app
        .desk
        .wire
        .send(part, 1, &words(&[picture, 100, 100]));
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    let moved = applied(&server, part, |surface| surface.buffer_delta);
    assert_eq!(moved.map(|by| (by.x, by.y)), Some((8, 2)));
    assert_eq!(tree.app.freed(&mut server, &[picture]), [0]);
    ends_clean(tree.app, server);
}

#[test]
fn a_picture_that_moves_between_siblings_in_one_commit_is_not_free_in_between() {
    let file = memory("bach-sub-siblings");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (older, _) = tree.under(window);
    let (younger, _) = tree.under(window);
    let picture = [tree.app.buffer()];
    for (from, to) in [(older, younger), (younger, older)] {
        tree.app.gives(from, picture[0]);
        tree.app.commit(window);
        assert_eq!(tree.app.freed(&mut server, &picture), [0]);
        tree.app.gives(from, 0);
        tree.app.gives(to, picture[0]);
        assert_eq!(tree.app.freed(&mut server, &picture), [0]);
        tree.app.commit(window);
        assert_eq!(tree.app.freed(&mut server, &picture), [0]);
        assert_eq!(tree.wait(&mut server), 0);
        assert_eq!(server.shown.buffers(), 1);
        tree.app.gives(to, 0);
        tree.app.commit(window);
        assert_eq!(tree.app.freed(&mut server, &picture), [1]);
        assert!(server.shown.is_empty());
    }
    ends_clean(tree.app, server);
}

#[test]
fn a_picture_attached_again_and_not_committed_is_free_once_when_its_surface_goes() {
    let file = memory("bach-sub-attached-again");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, role) = tree.under(window);
    let picture = [tree.app.buffer()];
    tree.app.gives(part, picture[0]);
    tree.app.attach(part, picture[0]);
    assert_eq!(tree.wait(&mut server), 1);
    tree.app.destroy(part);
    tree.app.destroy(role);
    assert_eq!(tree.app.freed(&mut server, &picture), [1]);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(tree.app.freed(&mut server, &picture), [0]);
    ends_clean(tree.app, server);
}

#[test]
fn a_picture_let_go_twice_in_one_commit_is_free_once() {
    let file = memory("bach-sub-twice");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (middle, _) = tree.under(window);
    let (inner, role) = tree.under(middle);
    tree.alone(role);
    let (leaf, _) = tree.under(inner);
    let pictures = [tree.app.buffer(), tree.app.buffer()];
    tree.app.gives(leaf, pictures[0]);
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    tree.app.gives(inner, pictures[0]);
    tree.app.gives(leaf, 0);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    assert_eq!(tree.wait(&mut server), 2);
    tree.app.destroy(middle);
    tree.app.gives(inner, pictures[1]);
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 0]);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    tree.app.gives(inner, 0);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 1]);
    ends_clean(tree.app, server);
}

#[test]
fn a_picture_that_still_waits_somewhere_is_not_free_yet() {
    let file = memory("bach-sub-still-waits");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let (window, lone) = (tree.app.surface(), tree.app.surface());
    let (part, _) = tree.under(window);
    let (other, role) = tree.under(window);
    let pictures = [tree.app.buffer(), tree.app.buffer()];
    tree.app.gives(lone, pictures[0]);
    tree.app.gives(part, pictures[0]);
    tree.app.gives(other, pictures[0]);
    tree.app.gives(lone, pictures[1]);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    tree.app.gives(part, pictures[1]);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    assert_eq!(tree.wait(&mut server), 2);
    tree.app.destroy(other);
    tree.app.destroy(role);
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 0]);
    tree.app.gives(lone, 0);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    assert_eq!(tree.wait(&mut server), 1);
    tree.app.commit(window);
    tree.app.gives(part, 0);
    tree.app.commit(window);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 1]);
    assert!(server.shown.is_empty());
    ends_clean(tree.app, server);
}

#[test]
fn a_subsurface_told_to_show_by_itself_shows_at_once_what_waited() {
    let file = memory("bach-sub-alone");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, role) = tree.under(window);
    let pictures = [tree.app.buffer(), tree.app.buffer()];
    let asked = tree.frame(part);
    tree.app.gives(part, pictures[0]);
    let later = tree.frame(part);
    tree.app.attach(part, pictures[1]);
    assert_eq!(tree.wait(&mut server), 1);
    assert!(tree.answered(&mut server, &[asked, later]).is_empty());
    assert!(server.shown.is_empty());
    tree.alone(role);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    assert_eq!(tree.answered(&mut server, &[asked, later]), [asked]);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    tree.alone(role);
    assert!(tree.answered(&mut server, &[later]).is_empty());
    tree.app.commit(part);
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 0]);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(tree.answered(&mut server, &[later]), [later]);
    tree.app.gives(part, 0);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 1]);
    assert!(server.shown.is_empty());
    ends_clean(tree.app, server);
}

#[test]
fn what_waited_below_a_subsurface_that_now_shows_by_itself_is_shown_too() {
    let file = memory("bach-sub-below");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (middle, middle_role) = tree.under(window);
    let (free, free_role) = tree.under(middle);
    tree.alone(free_role);
    let (bound, _) = tree.under(middle);
    let pictures = [tree.app.buffer(), tree.app.buffer(), tree.app.buffer()];
    tree.app.gives(free, pictures[0]);
    tree.app.gives(bound, pictures[1]);
    assert_eq!(tree.wait(&mut server), 2);
    tree.alone(middle_role);
    assert_eq!(tree.wait(&mut server), 1);
    assert_eq!(server.shown.buffers(), 1);
    tree.with_parent(middle_role);
    tree.app.gives(middle, pictures[2]);
    tree.app.gives(free, 0);
    assert_eq!(tree.wait(&mut server), 3);
    assert_eq!(server.shown.buffers(), 1);
    tree.alone(middle_role);
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 0, 0]);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 2);
    ends_clean(tree.app, server);
}

#[test]
fn a_picture_that_waited_is_free_when_its_surface_goes() {
    let file = memory("bach-sub-freed");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, role) = tree.under(window);
    let pictures = [tree.app.buffer(), tree.app.buffer()];
    tree.app.gives(part, pictures[0]);
    assert_eq!(tree.wait(&mut server), 1);
    tree.app.destroy(part);
    tree.app.destroy(role);
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 0]);
    assert_eq!(tree.wait(&mut server), 0);

    let (part, role) = tree.under(window);
    tree.app.gives(window, pictures[1]);
    tree.app.gives(part, pictures[1]);
    assert_eq!(tree.wait(&mut server), 1);
    tree.app.destroy(part);
    tree.app.destroy(role);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 0]);
    assert_eq!(tree.wait(&mut server), 0);
    tree.app.gives(window, 0);
    assert_eq!(tree.app.freed(&mut server, &pictures), [0, 1]);
    ends_clean(tree.app, server);
}

#[test]
fn frames_that_waited_are_answered_when_their_surface_goes_and_nothing_of_them_stays() {
    let file = memory("bach-sub-frames-gone");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    for _ in 0..3 {
        let (part, role) = tree.under(window);
        let asked = [tree.frame(part), tree.frame(part), tree.frame(part)];
        tree.app.commit(part);
        let late = tree.frame(part);
        assert_eq!(tree.wait(&mut server), 1);
        tree.app.destroy(part);
        tree.app.destroy(role);
        let all = [asked[0], asked[1], asked[2], late];
        assert_eq!(tree.answered(&mut server, &all), all);
        assert_eq!(tree.wait(&mut server), 0);
        tree.app.desk.wire.next = part;
    }
    ends_clean(tree.app, server);
}

#[test]
fn commits_of_a_subsurface_that_wait_are_joined_into_one_and_hold_one_file() {
    let name = format!("bach-sub-files-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, _) = tree.under(window);
    assert_eq!(tree.wait(&mut server), 0);
    files(&name, 0, "before any commit");
    tree.commits_lost_pictures(&mut server, &file, part, 300);
    assert_eq!(tree.wait(&mut server), 1);
    files(&name, 1, "after 300 commits that wait");
    tree.lost_picture(&file, part, false);
    assert_eq!(tree.wait(&mut server), 1);
    files(&name, 2, "with one more picture that waits for a commit");
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    files(&name, 2, "after the parent's commit");
    tree.app.commit(part);
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 0);
    files(&name, 0, "after the last picture was committed too");
    ends_clean(tree.app, server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn commits_to_a_surface_that_nothing_can_show_do_not_pile_up() {
    let name = format!("bach-sub-orphan-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, role) = tree.under(window);
    tree.app.destroy(role);
    for _ in 0..10 {
        tree.commits_lost_pictures(&mut server, &file, part, 100);
        assert_eq!(tree.wait(&mut server), 1);
    }
    files(&name, 1, "after 1,000 commits of a surface with no parent");
    let (orphan, _) = tree.under(window);
    tree.app.destroy(window);
    for _ in 0..10 {
        tree.commits_lost_pictures(&mut server, &file, orphan, 100);
        assert_eq!(tree.wait(&mut server), 2);
    }
    files(
        &name,
        2,
        "after 1,000 commits of a subsurface whose parent is gone",
    );
    let window = tree.app.surface();
    tree.join(part, window);
    tree.app.commit(window);
    assert_eq!(tree.wait(&mut server), 1);
    assert_eq!(server.shown.buffers(), 1);
    files(
        &name,
        2,
        "after the first surface got a parent again that committed",
    );
    tree.app.destroy(orphan);
    assert_eq!(tree.wait(&mut server), 0);
    files(&name, 1, "after the other was destroyed");
    tree.app.destroy(part);
    assert_eq!(tree.wait(&mut server), 0);
    files(&name, 0, "after both were destroyed");
    ends_clean(tree.app, server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn commits_wait_for_the_nearest_surface_above_that_shows_by_itself() {
    let name = format!("bach-sub-shapes-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (free, role) = tree.under(window);
    tree.alone(role);
    let (inner, _) = tree.under(free);
    tree.commits_lost_pictures(&mut server, &file, inner, 3);
    assert_eq!(tree.wait(&mut server), 1);
    tree.commits(&mut server, window, 2);
    assert_eq!(tree.wait(&mut server), 1);
    files(
        &name,
        1,
        "after a commit of a surface that is not the one waited for",
    );
    tree.commits(&mut server, free, 1);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    files(
        &name,
        1,
        "after the commit of the parent that shows by itself",
    );

    let (bound, _) = tree.under(window);
    let (loose, role) = tree.under(bound);
    tree.alone(role);
    let (deep, _) = tree.under(loose);
    tree.commits_lost_pictures(&mut server, &file, deep, 2);
    tree.commits_lost_pictures(&mut server, &file, loose, 2);
    tree.commits_lost_pictures(&mut server, &file, bound, 2);
    assert_eq!(tree.wait(&mut server), 3);
    files(&name, 4, "while three levels wait for the window");
    tree.commits(&mut server, free, 1);
    assert_eq!(tree.wait(&mut server), 3);
    tree.commits(&mut server, window, 1);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 4);
    files(&name, 4, "after the window's commit");
    ends_clean(tree.app, server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn what_waited_is_shown_with_the_next_commit_of_a_surface_that_lost_its_parent() {
    let file = memory("bach-sub-leftover");
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (middle, _) = tree.under(window);
    let (inner, role) = tree.under(middle);
    tree.alone(role);
    let pictures = [tree.app.buffer(), tree.app.buffer()];
    let asked = [tree.frame(inner), tree.frame(inner)];
    tree.app.gives(inner, pictures[0]);
    assert_eq!(tree.wait(&mut server), 1);
    tree.app.destroy(middle);
    assert_eq!(tree.wait(&mut server), 1);
    assert!(tree.answered(&mut server, &asked).is_empty());
    let (elsewhere, other_role) = tree.under(window);
    tree.app.gives(elsewhere, 0);
    tree.alone(other_role);
    assert_eq!(tree.wait(&mut server), 1);
    assert!(tree.answered(&mut server, &asked).is_empty());
    assert!(server.shown.is_empty());
    let last = tree.frame(inner);
    tree.app.gives(inner, pictures[1]);
    assert_eq!(tree.app.freed(&mut server, &pictures), [1, 0]);
    assert_eq!(tree.wait(&mut server), 0);
    assert_eq!(server.shown.buffers(), 1);
    let all = [asked[0], asked[1], last];
    assert_eq!(tree.answered(&mut server, &all), all);
    ends_clean(tree.app, server);
}

#[test]
fn an_app_that_asks_a_waiting_subsurface_for_too_many_frames_is_told_why() {
    let file = memory("bach-sub-frames-many");
    let mut server = server();
    let mut neighbour = Tree::new(&mut server, &file);
    let mut greedy = Tree::new(&mut server, &file);
    let window = greedy.app.surface();
    let (part, _) = greedy.under(window);
    for _ in 0..UNCOMMITTED {
        greedy.frame(part);
        greedy.app.commit(part);
    }
    assert_eq!(greedy.wait(&mut server), 1);
    greedy.app.commit(window);
    assert_eq!(greedy.wait(&mut server), 0);
    for _ in 0..=UNCOMMITTED {
        greedy.frame(part);
        greedy.app.commit(part);
    }
    hears_all(&mut server);
    server.flush().unwrap();
    let (events, closed) = greedy.app.desk.wire.ended();
    let (code, why) = error(&events).unwrap();
    assert!(closed);
    assert_eq!(code, NO_MEMORY);
    assert!(why.contains("more than 64 frames"), "{why}");
    assert_eq!(server.farewells().len(), 1);
    stay(&mut server, 1, "after the greedy app was let go");
    assert_eq!(neighbour.wait(&mut server), 0);
    drop(greedy);
    ends_clean(neighbour.app, server);
}

#[test]
fn commits_left_waiting_inside_the_library_are_counted_and_have_a_limit() {
    let name = format!("bach-sub-net-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    server.apart = true;
    let most = server.held.limits().commits;
    let mut neighbour = Tree::new(&mut server, &file);
    let window = neighbour.app.surface();
    let (part, _) = neighbour.under(window);
    neighbour.commits(&mut server, part, 2);
    let mut greedy = Tree::new(&mut server, &file);
    let window = greedy.app.surface();
    let (part, _) = greedy.under(window);
    let (other, _) = greedy.under(part);
    greedy.commits_lost_pictures(&mut server, &file, part, most / 2);
    greedy.commits(&mut server, other, most - most / 2);
    assert!(answered(&mut greedy.app.desk.wire, &mut server));
    assert_eq!(server.said(), Vec::<String>::new());
    assert_eq!(server.waits.now(), most + 2);
    settles_at(
        &name,
        (3 + most / 2, 2 + most / 2),
        "while the library holds them",
    );
    greedy.commits(&mut server, window, 1);
    assert!(answered(&mut greedy.app.desk.wire, &mut server));
    assert_eq!(server.waits.now(), 2);
    greedy.commits(&mut server, part, most);
    assert!(answered(&mut greedy.app.desk.wire, &mut server));
    assert_eq!(server.said(), Vec::<String>::new());
    assert_eq!(server.waits.now(), most + 2);
    greedy.commits(&mut server, other, 1);
    hears_all(&mut server);
    server.flush().unwrap();
    let (events, closed) = greedy.app.desk.wire.ended();
    let (code, why) = error(&events).unwrap();
    assert!(closed);
    assert_eq!(code, NO_MEMORY);
    assert!(
        why.contains(&format!(
            "more than {most} of its commits were left waiting"
        )),
        "{why}"
    );
    let gone = server.farewells();
    assert_eq!(gone.len(), 1);
    assert!(gone[0].recorded.contains("was disconnected: "));
    assert!(gone[0].recorded.contains("commits"));
    stay(&mut server, 1, "after the greedy app was let go");
    assert_eq!(server.waits.now(), 2);
    assert!(answered(&mut neighbour.app.desk.wire, &mut server));
    drop((greedy, neighbour));
    stay(&mut server, 0, "at the end");
    assert_eq!(server.waits.now(), 0);
    assert!(server.held.is_empty());
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn an_app_that_leaves_takes_what_waited_with_it() {
    let name = format!("bach-sub-left-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut tree = Tree::new(&mut server, &file);
    let window = tree.app.surface();
    let (part, _) = tree.under(window);
    let (inner, _) = tree.under(part);
    tree.commits_lost_pictures(&mut server, &file, part, 10);
    tree.commits_lost_pictures(&mut server, &file, inner, 10);
    tree.lost_picture(&file, inner, false);
    assert_eq!(tree.wait(&mut server), 2);
    files(&name, 3, "while the app is there");
    drop(tree);
    stay(&mut server, 0, "after the app left");
    assert!(server.joined.is_empty());
    assert_eq!(server.waits.now(), 0);
    assert!(server.held.is_empty());
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn random_trees_of_subsurfaces_never_hold_more_than_bach_counts_and_leave_nothing_in_the_library() {
    for seed in SEEDS {
        random_trees(seed);
    }
}

fn below(dice: &mut Dice, most: usize) -> usize {
    dice.below(u32::try_from(most).unwrap()) as usize
}

fn random_trees(seed: u64) {
    let name = format!("bach-sub-random-{}-{seed}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut dice = Dice(seed);
    let (mut let_go, mut waited, mut steps) = (0, 0, 0);
    let mut kept = 0;
    for _ in 0..60 {
        let mut tree = Tree::new(&mut server, &file);
        let mut surfaces = vec![tree.app.surface()];
        let mut roles: Vec<(u32, u32, u32)> = Vec::new();
        let mut attached = HashSet::new();
        for _ in 0..150 {
            let surface = surfaces[below(&mut dice, surfaces.len())];
            let other = surfaces[below(&mut dice, surfaces.len())];
            let role = (!roles.is_empty()).then(|| roles[below(&mut dice, roles.len())]);
            match (dice.below(16), role) {
                (0..=2, _) => surfaces.push(tree.app.surface()),
                (3..=5, _) => {
                    let mut above = vec![surface];
                    while let Some((_, _, parent)) = roles
                        .iter()
                        .find(|(_, child, _)| *child != 0 && above.last() == Some(child))
                    {
                        above.push(*parent);
                    }
                    let orphans: Vec<u32> = surfaces
                        .iter()
                        .copied()
                        .filter(|orphan| !above.contains(orphan))
                        .filter(|orphan| roles.iter().all(|(_, child, _)| child != orphan))
                        .collect();
                    let wild = dice.below(40) == 0;
                    if wild || !orphans.is_empty() {
                        let child = if wild {
                            other
                        } else {
                            orphans[below(&mut dice, orphans.len())]
                        };
                        let role = tree.app.desk.wire.id();
                        let join = words(&[role, child, surface]);
                        tree.app.desk.wire.send(tree.subcompositor, 1, &join);
                        roles.push((role, child, surface));
                    }
                }
                (6, Some((role, _, _))) => tree.with_parent(role),
                (7, Some((role, _, _))) => tree.alone(role),
                (8, Some((role, child, parent))) if child != 0 && parent != 0 => {
                    let siblings: Vec<u32> = roles
                        .iter()
                        .filter(|(_, other, of)| *of == parent && *other != child)
                        .map(|(_, other, _)| *other)
                        .chain([parent])
                        .collect();
                    let beside = if dice.below(40) == 0 {
                        other
                    } else {
                        siblings[below(&mut dice, siblings.len())]
                    };
                    let opcode = 2 + dice.below(2);
                    tree.app.desk.wire.send(role, opcode, &words(&[beside]));
                }
                (9, Some((role, _, _))) => {
                    tree.app.desk.wire.send(role, 1, &words(&[dice.roll(), 7]));
                }
                (10, Some((role, _, _))) => {
                    tree.app.destroy(role);
                    roles.retain(|(known, _, _)| *known != role);
                }
                (11, _) if surfaces.len() > 1 => {
                    tree.app.destroy(surface);
                    attached.remove(&surface);
                    surfaces.retain(|known| *known != surface);
                    for (_, child, parent) in &mut roles {
                        if *child == surface {
                            *child = 0;
                        }
                        if *parent == surface {
                            *parent = 0;
                        }
                    }
                }
                (12, _) => {
                    tree.frame(surface);
                    if dice.below(4) != 0 {
                        tree.app.commit(surface);
                        attached.remove(&surface);
                    }
                }
                (13, _) => {
                    tree.lost_picture(&file, surface, false);
                    attached.insert(surface);
                }
                _ => {
                    let times = 1 + below(&mut dice, 3);
                    tree.commits_lost_pictures(&mut server, &file, surface, times);
                    attached.remove(&surface);
                }
            }
            hears_all(&mut server);
            server.tick();
            server.flush().unwrap();
            steps += 1;
            if server.clients() == 0 {
                let_go += 1;
                break;
            }
            assert_eq!(server.waits.now(), 0, "with seed {seed}");
            assert!(server.leaving.is_empty(), "with seed {seed}");
            let waiting = server
                .joined
                .values()
                .filter(|(_, update)| matches!(update.picture, Some(Some(_))))
                .count();
            waited += server.joined.len();
            kept += attached.len();
            let most = 2 + server.shown.buffers() + waiting + attached.len();
            let until = Instant::now() + Duration::from_secs(5);
            while open_as(&name) > most && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            let open = open_as(&name);
            assert!(
                open <= most,
                "{open} files are open where Bach counts {most}, with seed {seed}"
            );
        }
        drop(tree);
        stay(&mut server, 0, "after a random tree");
        assert_eq!(server.waits.now(), 0, "with seed {seed}");
        assert!(server.joined.is_empty(), "with seed {seed}");
        assert!(server.held.is_empty(), "with seed {seed}");
        assert!(server.shown.is_empty(), "with seed {seed}");
        settles_at(&name, (1, 0), "after a random tree");
    }
    assert!(steps > 5000, "{steps} steps with seed {seed}");
    assert!(waited > 3000, "{waited} with seed {seed}");
    assert!(kept > 1000, "{kept} with seed {seed}");
    assert!(let_go > 10, "{let_go} with seed {seed}");
    assert_eq!(server.said(), Vec::<String>::new(), "with seed {seed}");
}
