use std::os::fd::AsFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::time::{Duration, Instant};

use calloop::{EventLoop, LoopHandle};

use super::sandbox::{Gate, SANDBOXES};
use super::wire::{Wire, bind, error, globals, text, words};
use super::{Host, Server, watch};
use crate::watchdog::Pulse;

const MANAGER: &str = "wp_security_context_manager_v1";
const NOTIFIER: &str = "ext_idle_notifier_v1";
const LOCKER: &str = "ext_session_lock_manager_v1";
const SCREENS: &str = "zwlr_output_manager_v1";
const BARS: &str = "ext_workspace_manager_v1";
const PANELS: &str = "zwlr_layer_shell_v1";
const SOURCES: &str = "ext_output_image_capture_source_manager_v1";
const HELPERS: &str = "ext_data_control_manager_v1";
const OLDER_HELPERS: &str = "zwlr_data_control_manager_v1";
const CAPTURES: &str = "ext_image_copy_capture_manager_v1";
const WINDOWS: &str = "ext_foreign_toplevel_list_v1";
const WINDOW_SOURCES: &str = "ext_foreign_toplevel_image_capture_source_manager_v1";

fn sandboxed(server: &mut Server) -> Wire {
    let (ours, theirs) = UnixStream::pair().unwrap();
    theirs
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    server.welcome_sandboxed(ours).unwrap();
    Wire {
        socket: theirs,
        next: 2,
    }
}

fn seen(wire: &mut Wire, server: &mut Server) -> (u32, Vec<(u32, String)>) {
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    (registry, globals(&events, registry))
}

fn named(found: &[(u32, String)], wanted: &str) -> Option<u32> {
    found
        .iter()
        .find(|(_, interface)| interface == wanted)
        .map(|(name, _)| *name)
}

fn maker(wire: &mut Wire, server: &mut Server) -> u32 {
    let (registry, found) = seen(wire, server);
    let manager = wire.id();
    wire.send(
        registry,
        0,
        &bind(named(&found, MANAGER).unwrap(), MANAGER, 1, manager),
    );
    manager
}

fn listening(tag: &str) -> (UnixListener, SocketAddr) {
    let address =
        SocketAddr::from_abstract_name(format!("bach-sandbox-{tag}-{}", std::process::id()))
            .unwrap();
    (UnixListener::bind_addr(&address).unwrap(), address)
}

fn context(wire: &mut Wire, manager: u32, listener: &UnixListener, close: &impl AsFd) -> u32 {
    let context = wire.id();
    wire.send_files(
        manager,
        1,
        &words(&[context]),
        &[listener.as_fd(), close.as_fd()],
    );
    context
}

#[test]
fn a_sandboxed_app_sees_neither_the_sandbox_maker_nor_the_idle_watch_nor_the_lock_nor_the_screen_tools_nor_the_workspaces_nor_the_panels_nor_the_captures_nor_the_clipboard_without_the_keyboard()
 {
    let mut server = Server::new().unwrap();
    server.offers_idle();
    server.offers_lock();
    server.offers_heads();
    server.offers_capture();
    let mut own = Wire::new(&mut server);
    let (_, trusted) = seen(&mut own, &mut server);
    assert!(named(&trusted, SCREENS).is_some());
    assert!(named(&trusted, MANAGER).is_some());
    assert!(named(&trusted, NOTIFIER).is_some());
    assert!(named(&trusted, LOCKER).is_some());
    assert!(named(&trusted, BARS).is_some());
    assert!(named(&trusted, PANELS).is_some());
    assert!(named(&trusted, HELPERS).is_some());
    assert!(named(&trusted, OLDER_HELPERS).is_some());
    assert!(named(&trusted, SOURCES).is_some());
    assert!(named(&trusted, CAPTURES).is_some());
    assert!(named(&trusted, WINDOWS).is_some());
    assert!(named(&trusted, WINDOW_SOURCES).is_some());
    let mut boxed = sandboxed(&mut server);
    let (_, found) = seen(&mut boxed, &mut server);
    assert!(named(&found, MANAGER).is_none());
    assert!(named(&found, NOTIFIER).is_none());
    assert!(named(&found, LOCKER).is_none());
    assert!(named(&found, SCREENS).is_none());
    assert!(named(&found, BARS).is_none());
    assert!(named(&found, PANELS).is_none());
    assert!(named(&found, HELPERS).is_none());
    assert!(named(&found, OLDER_HELPERS).is_none());
    assert!(named(&found, SOURCES).is_none());
    assert!(named(&found, CAPTURES).is_none());
    assert!(named(&found, WINDOWS).is_none());
    assert!(named(&found, WINDOW_SOURCES).is_none());
    assert!(named(&found, "wl_compositor").is_some());
    assert!(named(&found, "zwp_idle_inhibit_manager_v1").is_some());
    assert!(named(&found, "xdg_activation_v1").is_some());
}

#[test]
fn a_sandboxed_app_that_binds_a_hidden_global_is_let_go() {
    let mut server = Server::new().unwrap();
    server.offers_idle();
    server.offers_lock();
    server.offers_heads();
    server.offers_capture();
    let mut own = Wire::new(&mut server);
    let (_, trusted) = seen(&mut own, &mut server);
    for wanted in [
        MANAGER,
        NOTIFIER,
        LOCKER,
        SCREENS,
        PANELS,
        SOURCES,
        CAPTURES,
        WINDOWS,
        WINDOW_SOURCES,
        HELPERS,
        OLDER_HELPERS,
    ] {
        let mut boxed = sandboxed(&mut server);
        let registry = boxed.id();
        boxed.send(1, 1, &words(&[registry]));
        let id = boxed.id();
        boxed.send(
            registry,
            0,
            &bind(named(&trusted, wanted).unwrap(), wanted, 1, id),
        );
        let events = boxed.read(&mut server);
        assert!(error(&events).is_some(), "{wanted} was bound");
    }
    assert_eq!(server.clients(), 1);
}

#[test]
fn a_listener_must_be_a_listening_socket() {
    let mut server = Server::new().unwrap();
    let mut own = Wire::new(&mut server);
    let manager = maker(&mut own, &mut server);
    let (plain, close) = UnixStream::pair().unwrap();
    let context = own.id();
    own.send_files(
        manager,
        1,
        &words(&[context]),
        &[plain.as_fd(), close.as_fd()],
    );
    let events = own.read(&mut server);
    assert_eq!(error(&events).map(|(code, _)| code), Some(1));
}

#[test]
fn a_listener_must_be_a_unix_stream_socket() {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let packets = rustix::net::socket(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::SEQPACKET,
        None,
    )
    .unwrap();
    let address =
        SocketAddr::from_abstract_name(format!("bach-sandbox-packets-{}", std::process::id()))
            .unwrap();
    let named = rustix::net::SocketAddrUnix::new_abstract_name(address.as_abstract_name().unwrap())
        .unwrap();
    rustix::net::bind(&packets, &named).unwrap();
    rustix::net::listen(&packets, 1).unwrap();
    for listener in [tcp.as_fd(), packets.as_fd()] {
        let mut server = Server::new().unwrap();
        let mut own = Wire::new(&mut server);
        let manager = maker(&mut own, &mut server);
        let (close, _other) = UnixStream::pair().unwrap();
        let context = own.id();
        own.send_files(manager, 1, &words(&[context]), &[listener, close.as_fd()]);
        let events = own.read(&mut server);
        assert_eq!(error(&events).map(|(code, _)| code), Some(1));
    }
}

#[test]
fn a_context_takes_each_value_once_and_one_commit() {
    let mut server = Server::new().unwrap();
    let (listener, _) = listening("once");
    let (close, _other) = UnixStream::pair().unwrap();

    let mut own = Wire::new(&mut server);
    let manager = maker(&mut own, &mut server);
    let made = context(&mut own, manager, &listener, &close);
    own.send(made, 2, &text("org.example.App"));
    own.send(made, 2, &text("org.example.App"));
    let events = own.read(&mut server);
    assert_eq!(error(&events).map(|(code, _)| code), Some(2));

    let mut again = Wire::new(&mut server);
    let manager = maker(&mut again, &mut server);
    let made = context(&mut again, manager, &listener, &close);
    again.send(made, 1, &text("flatpak"));
    again.send(made, 4, &[]);
    again.send(made, 4, &[]);
    let events = again.read(&mut server);
    assert_eq!(error(&events).map(|(code, _)| code), Some(1));
    assert_eq!(server.sandboxes.live(), 1);
}

#[test]
fn no_more_than_the_limit_of_sandboxes_is_open() {
    let mut server = Server::new().unwrap();
    server.said();
    let (listener, _) = listening("limit");
    let (close, _other) = UnixStream::pair().unwrap();
    let mut own = Wire::new(&mut server);
    let manager = maker(&mut own, &mut server);
    for _ in 0..=SANDBOXES {
        let made = context(&mut own, manager, &listener, &close);
        own.send(made, 4, &[]);
        own.send(made, 0, &[]);
        own.read(&mut server);
    }
    assert_eq!(server.sandboxes.live(), SANDBOXES);
    assert_eq!(server.clients(), 1);
    let said = server.said();
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("already open"), "{said:?}");
}

struct Looped {
    handle: LoopHandle<'static, Looped>,
    server: Option<Server>,
    remarks: Vec<String>,
    pulse: Pulse,
}

impl Host for Looped {
    fn handle(&self) -> &LoopHandle<'static, Looped> {
        &self.handle
    }

    fn pulse(&self) -> Pulse {
        self.pulse.clone()
    }

    fn server(&mut self) -> Option<&mut Server> {
        self.server.as_mut()
    }

    fn remark(&mut self, text: &str) {
        self.remarks.push(text.to_owned());
    }

    fn note(&mut self, text: &str) {
        self.remarks.push(text.to_owned());
    }
}

fn turn_until(
    event_loop: &mut EventLoop<'static, Looped>,
    looped: &mut Looped,
    done: impl Fn(&mut Server) -> bool,
) -> bool {
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        event_loop
            .dispatch(Some(Duration::from_millis(20)), looped)
            .unwrap();
        if done(looped.server.as_mut().unwrap()) {
            return true;
        }
    }
    false
}

#[test]
fn apps_that_come_through_a_sandbox_are_sandboxed_until_it_closes() {
    let mut event_loop = EventLoop::<Looped>::try_new().unwrap();
    let mut server = Server::new().unwrap();
    watch(&event_loop.handle(), &mut server).unwrap();
    server.said();
    let mut own = Wire::new(&mut server);
    let manager = maker(&mut own, &mut server);
    let (listener, address) = listening("through");
    let (close, ending) = UnixStream::pair().unwrap();
    let made = context(&mut own, manager, &listener, &close);
    own.send(made, 1, &text("flatpak"));
    own.send(made, 2, &text("org.example.App"));
    own.send(made, 3, &text("1"));
    own.send(made, 4, &[]);
    own.send(made, 0, &[]);
    drop(close);
    let mut looped = Looped {
        handle: event_loop.handle(),
        server: Some(server),
        remarks: Vec::new(),
        pulse: Pulse::default(),
    };
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.sandboxes.live() == 1 && server.sandboxes.opened.is_empty()
    }));

    let socket = UnixStream::connect_addr(&address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.clients() == 2
    }));
    let mut inside = Wire { socket, next: 2 };
    let server = looped.server.as_mut().unwrap();
    let (_, found) = seen(&mut inside, server);
    assert!(named(&found, "wl_compositor").is_some());
    assert!(named(&found, MANAGER).is_none());
    assert!(named(&found, NOTIFIER).is_none());
    assert!(named(&found, LOCKER).is_none());

    drop(ending);
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.sandboxes.live() == 0
    }));
    let _late = UnixStream::connect_addr(&address).unwrap();
    assert!(!turn_until(&mut event_loop, &mut looped, |server| {
        server.clients() > 2
    }));
    assert!(looped.remarks.is_empty(), "{:?}", looped.remarks);
}

fn committed(
    tag: &str,
    close: &impl AsFd,
) -> (
    EventLoop<'static, Looped>,
    Looped,
    SocketAddr,
    (Wire, UnixListener),
) {
    let event_loop = EventLoop::<Looped>::try_new().unwrap();
    let mut server = Server::new().unwrap();
    watch(&event_loop.handle(), &mut server).unwrap();
    server.said();
    let mut own = Wire::new(&mut server);
    let manager = maker(&mut own, &mut server);
    let (listener, address) = listening(tag);
    let made = context(&mut own, manager, &listener, close);
    own.send(made, 4, &[]);
    let looped = Looped {
        handle: event_loop.handle(),
        server: Some(server),
        remarks: Vec::new(),
        pulse: Pulse::default(),
    };
    (event_loop, looped, address, (own, listener))
}

#[test]
fn a_sandbox_that_ended_takes_no_app_that_was_waiting_at_its_end() {
    let (close, ending) = UnixStream::pair().unwrap();
    let (mut event_loop, mut looped, address, _kept) = committed("ended", &close);
    drop(close);
    let _waiting = UnixStream::connect_addr(&address).unwrap();
    drop(ending);
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.sandboxes.live() == 0 && server.sandboxes.opened.is_empty()
    }));
    assert!(!turn_until(&mut event_loop, &mut looped, |server| {
        server.clients() > 1
    }));
    assert!(looped.remarks.is_empty(), "{:?}", looped.remarks);
}

#[test]
fn a_byte_on_the_end_pipe_is_not_the_end_of_the_sandbox() {
    let (close, mut ending) = std::io::pipe().unwrap();
    let (mut event_loop, mut looped, address, _kept) = committed("byte", &close);
    drop(close);
    std::io::Write::write_all(&mut ending, b"x").unwrap();
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.sandboxes.live() == 1 && server.sandboxes.opened.is_empty()
    }));
    let _inside = UnixStream::connect_addr(&address).unwrap();
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.clients() == 2
    }));
    drop(ending);
    assert!(turn_until(&mut event_loop, &mut looped, |server| {
        server.sandboxes.live() == 0
    }));
    let _late = UnixStream::connect_addr(&address).unwrap();
    assert!(!turn_until(&mut event_loop, &mut looped, |server| {
        server.clients() > 2
    }));
    assert!(looped.remarks.is_empty(), "{:?}", looped.remarks);
}

#[test]
fn a_sandbox_that_ends_between_two_accepts_takes_no_more_apps() {
    let (listener, address) = listening("between");
    listener.set_nonblocking(true).unwrap();
    let (close, ending) = std::io::pipe().unwrap();
    let gate = Gate {
        listener,
        close: std::rc::Rc::new(close.into()),
    };
    let _first = UnixStream::connect_addr(&address).unwrap();
    let _second = UnixStream::connect_addr(&address).unwrap();
    assert!(super::Intake::accept(&gate).unwrap().is_some());
    drop(ending);
    assert!(super::Intake::accept(&gate).unwrap().is_none());
}
