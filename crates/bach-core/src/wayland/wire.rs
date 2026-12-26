use std::io::{IoSlice, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};

use super::Server;

pub(super) fn hears_all(server: &mut Server) -> usize {
    let watched = server.poll_fd().unwrap();
    for turn in 1..100_000 {
        server.dispatch().unwrap();
        let mut ready = [PollFd::new(&watched, PollFlags::IN)];
        if poll(&mut ready, Some(&Timespec::default())).unwrap() == 0 {
            return turn;
        }
    }
    panic!("the apps never fell silent");
}

thread_local! {
    pub(super) static NARROW: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

pub(super) struct Wire {
    pub(super) socket: UnixStream,
    pub(super) next: u32,
}

impl Wire {
    pub(super) fn new(server: &mut Server) -> Wire {
        let (ours, theirs) = UnixStream::pair().unwrap();
        if let Some(room) = NARROW.get() {
            rustix::net::sockopt::set_socket_send_buffer_size(&ours, room).unwrap();
        }
        server.welcome(ours).unwrap();
        Wire::over(theirs)
    }

    pub(super) fn over(theirs: UnixStream) -> Wire {
        theirs
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        Wire {
            socket: theirs,
            next: 2,
        }
    }

    pub(super) fn id(&mut self) -> u32 {
        let id = self.next;
        self.next += 1;
        id
    }

    pub(super) fn send(&mut self, object: u32, opcode: u32, args: &[u8]) {
        let size = u32::try_from(8 + args.len()).unwrap();
        let mut message = Vec::new();
        message.extend(object.to_ne_bytes());
        message.extend(((size << 16) | opcode).to_ne_bytes());
        message.extend(args);
        self.socket.write_all(&message).unwrap();
    }

    pub(super) fn send_file(
        &mut self,
        object: u32,
        opcode: u32,
        args: &[u8],
        file: BorrowedFd<'_>,
    ) {
        let size = u32::try_from(8 + args.len()).unwrap();
        let mut message = Vec::new();
        message.extend(object.to_ne_bytes());
        message.extend(((size << 16) | opcode).to_ne_bytes());
        message.extend(args);
        assert!(self.try_raw(&message, Some(file)));
    }

    pub(super) fn try_raw(&mut self, bytes: &[u8], file: Option<BorrowedFd<'_>>) -> bool {
        let Some(file) = file else {
            return self.socket.write_all(bytes).is_ok();
        };
        let files = [file];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(SendAncillaryMessage::ScmRights(&files)));
        sendmsg(
            self.socket.as_fd(),
            &[IoSlice::new(bytes)],
            &mut ancillary,
            SendFlags::NOSIGNAL,
        )
        .is_ok_and(|sent| sent == bytes.len())
    }

    pub(super) fn raw_with_files(&mut self, bytes: &[u8], file: BorrowedFd<'_>, copies: usize) {
        let files = vec![file; copies];
        let mut space = vec![MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(copies))];
        let mut ancillary = SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(SendAncillaryMessage::ScmRights(&files)));
        let sent = sendmsg(
            self.socket.as_fd(),
            &[IoSlice::new(bytes)],
            &mut ancillary,
            SendFlags::NOSIGNAL,
        );
        assert_eq!(sent, Ok(bytes.len()));
    }

    pub(super) fn send_files(
        &mut self,
        object: u32,
        opcode: u32,
        args: &[u8],
        files: &[BorrowedFd<'_>],
    ) {
        let size = u32::try_from(8 + args.len()).unwrap();
        let mut message = Vec::new();
        message.extend(object.to_ne_bytes());
        message.extend(((size << 16) | opcode).to_ne_bytes());
        message.extend(args);
        let mut space = vec![MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(files.len()))];
        let mut ancillary = SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(SendAncillaryMessage::ScmRights(files)));
        let sent = sendmsg(
            self.socket.as_fd(),
            &[IoSlice::new(&message)],
            &mut ancillary,
            SendFlags::NOSIGNAL,
        );
        assert_eq!(sent, Ok(message.len()));
    }

    pub(super) fn raw(&mut self, bytes: &[u8]) {
        self.socket.write_all(bytes).unwrap();
    }

    pub(super) fn ended(&mut self) -> (Vec<u8>, bool) {
        let mut all = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            match self.socket.read(&mut chunk) {
                Ok(0) => return (all, true),
                Ok(read) => all.extend(&chunk[..read]),
                Err(error) => {
                    return (all, error.kind() == std::io::ErrorKind::ConnectionReset);
                }
            }
        }
    }

    pub(super) fn read(&mut self, server: &mut Server) -> Vec<u8> {
        hears_all(server);
        server.flush().unwrap();
        self.take()
    }

    pub(super) fn take(&mut self) -> Vec<u8> {
        let mut all = Vec::new();
        let mut chunk = [0u8; 4096];
        while let Ok(read) = self.socket.read(&mut chunk) {
            if read == 0 {
                break;
            }
            all.extend(&chunk[..read]);
            if read < chunk.len() {
                break;
            }
        }
        all
    }
}

pub(super) fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect()
}

pub(super) fn text(value: &str) -> Vec<u8> {
    let mut bytes = words(&[u32::try_from(value.len() + 1).unwrap()]);
    bytes.extend(value.as_bytes());
    bytes.push(0);
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    bytes
}

pub(super) fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub(super) fn globals(events: &[u8], registry: u32) -> Vec<(u32, String)> {
    globals_with_versions(events, registry)
        .into_iter()
        .map(|(name, interface, _)| (name, interface))
        .collect()
}

pub(super) fn globals_with_versions(events: &[u8], registry: u32) -> Vec<(u32, String, u32)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 8 <= events.len() {
        let object = word(events, at);
        let header = word(events, at + 4);
        let size = (header >> 16) as usize;
        if object == registry && header & 0xffff == 0 {
            let name = word(events, at + 8);
            let length = word(events, at + 12) as usize;
            let interface =
                String::from_utf8(events[at + 16..at + 16 + length - 1].to_vec()).unwrap();
            let version = word(events, at + size - 4);
            found.push((name, interface, version));
        }
        at += size;
    }
    found
}

pub(super) fn surface(server: &mut Server) -> (Wire, u32) {
    let (mut wire, compositor) = compositor(server);
    let surface = wire.id();
    wire.send(compositor, 0, &words(&[surface]));
    wire.read(server);
    (wire, surface)
}

pub(super) fn compositor(server: &mut Server) -> (Wire, u32) {
    let mut wire = Wire::new(server);
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    let name = globals(&events, registry)
        .into_iter()
        .find(|(_, interface)| interface == "wl_compositor")
        .unwrap()
        .0;
    let compositor = wire.id();
    let mut bind = words(&[name]);
    bind.extend(text("wl_compositor"));
    bind.extend(words(&[4, compositor]));
    wire.send(registry, 0, &bind);
    (wire, compositor)
}

pub(super) fn live_surfaces(server: &mut Server) -> usize {
    let live = server
        .surfaces
        .iter()
        .filter(|surface| surface.upgrade().is_ok())
        .count();
    assert_eq!(server.surfaces.len(), live);
    live
}

pub(super) fn answers(wire: &mut Wire, server: &mut Server) -> bool {
    let callback = wire.id();
    wire.send(1, 0, &words(&[callback]));
    let reply = wire.read(server);
    reply.len() >= 4 && word(&reply, 0) == callback
}

pub(super) struct Desk {
    pub(super) wire: Wire,
    pub(super) registry: u32,
    pub(super) compositor: u32,
    pub(super) shm: u32,
    pub(super) names: (u32, u32, u32, u32),
}

impl Desk {
    pub(super) fn door(&mut self, server: &mut Server, interface: &str, version: u32) -> u32 {
        let registry = self.wire.id();
        self.wire.send(1, 1, &words(&[registry]));
        let events = self.wire.read(server);
        let name = globals(&events, registry)
            .into_iter()
            .find(|(_, found)| found == interface)
            .unwrap()
            .0;
        let door = self.wire.id();
        self.wire
            .send(registry, 0, &bind(name, interface, version, door));
        door
    }
}

pub(super) fn desk(server: &mut Server) -> Desk {
    let wire = Wire::new(server);
    desk_over(server, wire)
}

pub(super) fn desk_over(server: &mut Server, mut wire: Wire) -> Desk {
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    let found = globals(&events, registry);
    let name = |wanted: &str| {
        found
            .iter()
            .find(|(_, interface)| interface == wanted)
            .unwrap()
            .0
    };
    let names = (
        name("wl_compositor"),
        name("wl_shm"),
        name("wl_subcompositor"),
        name("xdg_wm_base"),
    );
    let compositor = wire.id();
    wire.send(registry, 0, &bind(names.0, "wl_compositor", 4, compositor));
    let shm = wire.id();
    wire.send(registry, 0, &bind(names.1, "wl_shm", 1, shm));
    Desk {
        wire,
        registry,
        compositor,
        shm,
        names,
    }
}

pub(super) fn bind(name: u32, interface: &str, version: u32, id: u32) -> Vec<u8> {
    let mut bytes = words(&[name]);
    bytes.extend(text(interface));
    bytes.extend(words(&[version, id]));
    bytes
}

pub(super) fn error(events: &[u8]) -> Option<(u32, String)> {
    let mut at = 0;
    while at + 8 <= events.len() {
        let object = word(events, at);
        let header = word(events, at + 4);
        let size = (header >> 16) as usize;
        if size < 8 {
            return None;
        }
        if object == 1 && header & 0xffff == 0 && at + 20 <= events.len() {
            let code = word(events, at + 12);
            let length = word(events, at + 16) as usize;
            let said = events.get(at + 20..at + 20 + length.saturating_sub(1))?;
            return Some((code, String::from_utf8_lossy(said).into_owned()));
        }
        at += size;
    }
    None
}

pub(super) fn heard_from(events: &[u8], object: u32) -> bool {
    let mut at = 0;
    while at + 8 <= events.len() {
        if word(events, at) == object {
            return true;
        }
        let size = (word(events, at + 4) >> 16) as usize;
        if size < 8 {
            return false;
        }
        at += size;
    }
    false
}

pub(super) fn times_heard_from(events: &[u8], object: u32) -> usize {
    let (mut at, mut times) = (0, 0);
    while at + 8 <= events.len() {
        if word(events, at) == object {
            times += 1;
        }
        let size = (word(events, at + 4) >> 16) as usize;
        if size < 8 {
            break;
        }
        at += size;
    }
    times
}

pub(super) fn senders(events: &[u8]) -> Vec<u32> {
    let (mut at, mut from) = (0, Vec::new());
    while at + 8 <= events.len() {
        from.push(word(events, at));
        let size = (word(events, at + 4) >> 16) as usize;
        if size < 8 {
            break;
        }
        at += size;
    }
    from
}

pub(super) fn answered(wire: &mut Wire, server: &mut Server) -> bool {
    let callback = wire.id();
    wire.send(1, 0, &words(&[callback]));
    heard_from(&wire.read(server), callback)
}
