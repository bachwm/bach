#[cfg(test)]
mod seat {
    use std::fs::File;
    use std::io::{ErrorKind, IoSlice, Read, Write};
    use std::mem::MaybeUninit;
    use std::os::fd::AsFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};

    use calloop::EventLoop;
    use rustix::io::Errno;
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use smithay::backend::session::libseat::LibSeatSession;
    use smithay::backend::session::{AsErrno, Event, Session};
    use smithay::reexports::rustix::fs::OFlags;

    const ITSELF: &str = "BACH_TEST_LISTENS_TO_A_SEAT";
    const NAME: &str =
        "seat::what_the_seat_says_together_with_an_answer_is_heard_without_another_request";
    const WITHIN: Duration = Duration::from_secs(5);
    const GOES_ON_WITHIN: Duration = Duration::from_secs(2);
    const ALL_WITHIN: Duration = Duration::from_secs(40);
    const OPEN_SEAT: u16 = 1;
    const CLOSE_SEAT: u16 = 2;
    const OPEN_DEVICE: u16 = 3;
    const CLOSE_DEVICE: u16 = 4;
    const DISABLE_SEAT: u16 = 5;
    const SWITCH_SESSION: u16 = 6;
    const PING: u16 = 7;
    const SAYS: u16 = 1 << 15;
    const SEAT_OPENED: u16 = SAYS | 1;
    const SEAT_CLOSED: u16 = SAYS | 2;
    const DEVICE_OPENED: u16 = SAYS | 3;
    const DEVICE_CLOSED: u16 = SAYS | 4;
    const TAKES: u16 = SAYS | 5;
    const GIVES: u16 = SAYS | 6;
    const PONG: u16 = SAYS | 7;
    const SESSION_SWITCHED: u16 = SAYS | 8;
    const SEAT_DISABLED: u16 = SAYS | 9;
    const REFUSES: u16 = SAYS | 0x7fff;

    fn message(opcode: u16, body: &[u8]) -> Vec<u8> {
        let mut whole = opcode.to_ne_bytes().to_vec();
        whole.extend(u16::try_from(body.len()).unwrap().to_ne_bytes());
        whole.extend(body);
        whole
    }

    fn asked(from: &mut UnixStream) -> Option<u16> {
        let mut header = [0; 4];
        from.read_exact(&mut header).ok()?;
        let size = u16::from_ne_bytes([header[2], header[3]]);
        let mut body = vec![0; usize::from(size)];
        from.read_exact(&mut body).ok()?;
        Some(u16::from_ne_bytes([header[0], header[1]]))
    }

    fn hand_over_a_device(client: &UnixStream) {
        let device = File::open("/dev/null").unwrap();
        let devices = [device.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut with = SendAncillaryBuffer::new(&mut space);
        assert!(with.push(SendAncillaryMessage::ScmRights(&devices)));
        sendmsg(
            client,
            &[IoSlice::new(&message(DEVICE_OPENED, &1i32.to_ne_bytes()))],
            &mut with,
            SendFlags::empty(),
        )
        .unwrap();
    }

    fn a_seat_that_says_two_things_at_once(listener: &UnixListener, went_on: &Receiver<()>) {
        let (mut client, _) = listener.accept().unwrap();
        let mut opened = false;
        let mut switched = false;
        let mut answers_all = None;
        while let Some(opcode) = asked(&mut client) {
            let mut answer = Vec::new();
            match opcode {
                OPEN_SEAT => {
                    let name = [&5u16.to_ne_bytes()[..], b"seat0"].concat();
                    answer.extend(message(SEAT_OPENED, &name));
                    answer.extend(message(GIVES, &[]));
                }
                OPEN_DEVICE if !opened => {
                    opened = true;
                    hand_over_a_device(&client);
                }
                CLOSE_DEVICE => {
                    answer.extend(message(DEVICE_CLOSED, &[]));
                    answer.extend(message(TAKES, &[]));
                }
                OPEN_DEVICE => {
                    let why = Errno::PERM.raw_os_error();
                    answer.extend(message(REFUSES, &why.to_ne_bytes()));
                    answer.extend(message(GIVES, &[]));
                }
                SWITCH_SESSION if answers_all.is_none() => {
                    let waits = went_on.recv_timeout(GOES_ON_WITHIN).is_err();
                    answers_all = Some(waits);
                    if waits {
                        answer.extend(message(SESSION_SWITCHED, &[]));
                    }
                }
                SWITCH_SESSION => {
                    switched = true;
                    if answers_all == Some(true) {
                        answer.extend(message(SESSION_SWITCHED, &[]));
                    }
                    answer.extend(message(TAKES, &[]));
                }
                DISABLE_SEAT => {
                    if answers_all == Some(true) {
                        answer.extend(message(SEAT_DISABLED, &[]));
                    }
                    if switched {
                        answer.extend(message(GIVES, &[]));
                    }
                }
                PING => answer.extend(message(PONG, &[])),
                CLOSE_SEAT => {
                    client.write_all(&message(SEAT_CLOSED, &[])).unwrap();
                    return;
                }
                other => panic!("the seat was sent {other}"),
            }
            client.write_all(&answer).unwrap();
        }
        panic!("the seat was left without a word");
    }

    fn hears(events: &mut EventLoop<'static, Vec<bool>>, wanted: &[bool], with: &str) {
        let mut heard = Vec::new();
        let end = Instant::now() + WITHIN;
        while heard.len() < wanted.len() && Instant::now() < end {
            events
                .dispatch(Some(Duration::from_millis(20)), &mut heard)
                .unwrap();
        }
        assert_eq!(heard, wanted, "with {with}");
    }

    fn listens_to_that_seat() {
        std::thread::spawn(|| {
            std::thread::sleep(ALL_WITHIN);
            eprintln!("the seat was waited for longer than {ALL_WITHIN:?}");
            std::process::exit(1);
        });
        let listener = UnixListener::bind(std::env::var_os("SEATD_SOCK").unwrap()).unwrap();
        let (goes_on, went_on) = channel();
        let stand_in = std::thread::spawn(move || {
            a_seat_that_says_two_things_at_once(&listener, &went_on);
        });
        let (mut session, seat) = LibSeatSession::new().unwrap();
        assert!(session.is_active());
        let mut events: EventLoop<'static, Vec<bool>> = EventLoop::try_new().unwrap();
        events
            .handle()
            .insert_source(seat, |event, (), heard| {
                heard.push(matches!(event, Event::ActivateSession));
            })
            .unwrap();
        session.change_vt(1).unwrap();
        let _ = goes_on.send(());
        let device = session.open(Path::new("/dev/null"), OFlags::RDWR).unwrap();
        session.close(device).unwrap();
        hears(&mut events, &[false], "a closed device");
        let refused = session.open(Path::new("/dev/null"), OFlags::RDWR);
        assert_eq!(
            refused.unwrap_err().as_errno(),
            Some(Errno::PERM.raw_os_error())
        );
        hears(&mut events, &[true], "a refused device");
        session.change_vt(2).unwrap();
        hears(&mut events, &[false, true], "a switch and its pause");
        assert!(session.is_active());
        drop(events);
        stand_in.join().unwrap();
    }

    fn a_folder_of_its_own() -> PathBuf {
        for number in 0..100 {
            let folder =
                std::env::temp_dir().join(format!("bach-seat-{}-{number}", std::process::id()));
            match std::fs::create_dir(&folder) {
                Ok(()) => return folder,
                Err(why) if why.kind() == ErrorKind::AlreadyExists => {}
                Err(why) => panic!("{}: {why}", folder.display()),
            }
        }
        panic!("every name for the folder is taken");
    }

    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "libseat reads where the seat is from the environment, so this test runs itself in a process of its own"
    )]
    fn what_the_seat_says_together_with_an_answer_is_heard_without_another_request() {
        if std::env::var_os(ITSELF).is_some() {
            listens_to_that_seat();
            return;
        }
        let folder = a_folder_of_its_own();
        let socket = folder.join("seat");
        let ran = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture", NAME])
            .env(ITSELF, "1")
            .env("LIBSEAT_BACKEND", "seatd")
            .env("SEATD_SOCK", &socket)
            .stdin(Stdio::null())
            .output();
        let _ = std::fs::remove_file(&socket);
        std::fs::remove_dir(&folder).unwrap();
        let ran = ran.unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && said.contains("1 passed"),
            "{said}\n{}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}
