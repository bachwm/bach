#[cfg(test)]
mod without_files {
    use std::fs::File;
    use std::io::{IoSlice, Read, Write};
    use std::mem::MaybeUninit;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use bach_core::Server;
    use rustix::io::Errno;
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    use rustix::thread::{CapabilitySet, capabilities, set_capabilities};

    static LIMIT: Mutex<()> = Mutex::new(());
    const FEW_FILES: u64 = 320;
    const TIMES: usize = 13;
    const FILES_AT_ONCE: usize = 28;
    const FILES_THAT_WAIT: usize = 256;
    const WITHIN: Duration = Duration::from_secs(10);
    const DISPLAY: u32 = 1;
    const REGISTRY: u32 = 2;
    const SEAT: u32 = 3;
    const GET_REGISTRY: u32 = 1;
    const BIND: u32 = 0;
    const GET_KEYBOARD: u32 = 1;
    const RELEASE: u32 = 0;

    fn asks(app: &mut UnixStream, server: &mut Server, object: u32, opcode: u32, words: &[u32]) {
        let size = u32::try_from(8 + 4 * words.len()).unwrap();
        let head = [object, size << 16 | opcode];
        let all: Vec<u8> = head
            .iter()
            .chain(words)
            .flat_map(|word| word.to_ne_bytes())
            .collect();
        app.write_all(&all).unwrap();
        server.dispatch().unwrap();
    }

    fn number_of_the_seat(app: &mut UnixStream, server: &mut Server) -> u32 {
        let mut heard = Vec::new();
        let until = Instant::now() + WITHIN;
        app.set_nonblocking(true).unwrap();
        loop {
            assert!(Instant::now() < until, "Bach offers no seat");
            server.flush().unwrap();
            let mut some = [0; 4096];
            if let Ok(count) = app.read(&mut some) {
                heard.extend_from_slice(&some[..count]);
            }
            if let Some(name) = heard.windows(8).position(|name| name == b"wl_seat\0") {
                let number = heard[name - 8..name - 4].try_into().unwrap();
                return u32::from_ne_bytes(number);
            }
        }
    }

    struct Limited {
        before: Rlimit,
        _alone: MutexGuard<'static, ()>,
    }

    impl Limited {
        fn new() -> Limited {
            let alone = LIMIT
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            Limited {
                before: getrlimit(Resource::Nofile),
                _alone: alone,
            }
        }

        fn to(&self, files: u64) {
            let few = Rlimit {
                current: Some(files),
                ..self.before
            };
            setrlimit(Resource::Nofile, few).unwrap();
        }
    }

    impl Drop for Limited {
        fn drop(&mut self) {
            let _ = setrlimit(Resource::Nofile, self.before);
        }
    }

    struct App {
        server: Server,
        socket: UnixStream,
    }

    impl App {
        fn new() -> App {
            let mut server = Server::new().unwrap();
            let (mut socket, bach) = UnixStream::pair().unwrap();
            server.welcome(bach).unwrap();
            asks(&mut socket, &mut server, DISPLAY, GET_REGISTRY, &[REGISTRY]);
            let number = number_of_the_seat(&mut socket, &mut server);
            let name = [*b"wl_s", *b"eat\0"].map(u32::from_ne_bytes);
            let seat = [number, 8, name[0], name[1], 7, SEAT];
            asks(&mut socket, &mut server, REGISTRY, BIND, &seat);
            App { server, socket }
        }

        fn asks_for_keymaps_until_it_is_let_go(&mut self) -> String {
            let App { server, socket } = self;
            (SEAT + 1..)
                .take(FILES_THAT_WAIT + 1)
                .find_map(|keyboard| {
                    asks(socket, server, SEAT, GET_KEYBOARD, &[keyboard]);
                    let gone = server.farewells().pop();
                    if gone.is_none() {
                        asks(socket, server, keyboard, RELEASE, &[]);
                    }
                    gone
                })
                .unwrap()
                .recorded
        }
    }

    fn many_files_on_their_way() -> UnixStream {
        let (from, to) = UnixStream::pair().unwrap();
        let files = [from.as_fd(); FILES_AT_ONCE];
        for _ in 0..TIMES {
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(FILES_AT_ONCE))];
            let mut with = SendAncillaryBuffer::new(&mut space);
            assert!(with.push(SendAncillaryMessage::ScmRights(&files)));
            sendmsg(&from, &[IoSlice::new(b"x")], &mut with, SendFlags::DONTWAIT).unwrap();
        }
        to
    }

    #[test]
    fn an_app_to_which_the_system_hands_no_file_is_not_said_to_be_slow() {
        let limited = Limited::new();
        let mut app = App::new();
        let mut own = capabilities(None).unwrap();
        own.effective
            .remove(CapabilitySet::SYS_RESOURCE | CapabilitySet::SYS_ADMIN);
        set_capabilities(None, own).unwrap();
        let _on_their_way = many_files_on_their_way();
        limited.to(FEW_FILES);
        let recorded = app.asks_for_keymaps_until_it_is_let_go();
        let why = "the system refused to hand it a file";
        assert!(recorded.ends_with(why), "{recorded}");
    }

    #[test]
    fn an_app_for_which_bach_can_open_no_file_is_not_said_to_have_gone_by_itself() {
        let limited = Limited::new();
        let mut app = App::new();
        limited.to(FEW_FILES);
        let nothing = File::open("/dev/null").unwrap();
        let mut open = Vec::new();
        let full = loop {
            match nothing.try_clone() {
                Ok(file) => open.push(file),
                Err(error) => break error,
            }
        };
        assert_eq!(Errno::from_io_error(&full), Some(Errno::MFILE));
        let recorded = app.asks_for_keymaps_until_it_is_let_go();
        let why = "Bach could open no file to send to it";
        assert!(recorded.ends_with(why), "{recorded}");
    }
}
