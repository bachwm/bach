use std::ffi::OsStr;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use crate::starter::OWN_SATELLITE;
use bach_config::X11Apps;
use bach_model::{OnDemand, Run};
use rustix::fs::{Access, AtFlags, CWD, Mode, OFlags, accessat, fstat, lstat, open};
use rustix::io::{Errno, ioctl_fionbio};
use rustix::net::{
    AddressFamily, SocketAddrUnix, SocketFlags, SocketType, accept_with, bind, connect, listen,
    socket_with,
};

const PROGRAMS: [&str; 2] = [OWN_SATELLITE, "xwayland-satellite"];
pub(super) const SOCKET_FLAG: &str = "-listenfd";
pub(super) const ONE_SIZE: &str = "XWLS_ONE_SIZE";
const SERVER: &str = "Xwayland";
const NUMBERS: u32 = 64;
const WAITING: i32 = 128;
const SOCKETS: &str = ".X11-unix";
const ANYONE: u32 = 0o1777;
const OTHERS_WRITE: u32 = 0o022;
const STICKY: u32 = 0o1000;
const GATE: &str = "bach-x11-";

pub struct Address {
    listener: OwnedFd,
    pub(super) number: Number,
}

pub(super) struct Number {
    number: u32,
    _socket: Entry,
    _lock: Entry,
    _abstract: OwnedFd,
}

pub(super) struct Gate {
    pub(super) name: String,
    _socket: Entry,
}

struct Entry {
    path: PathBuf,
    held: OwnedFd,
}

pub struct Offer {
    pub(super) program: &'static str,
    pub(super) address: Address,
    pub(super) gate: Gate,
}

pub(super) struct X11 {
    pub(super) offer: Offer,
    pub(super) demand: OnDemand,
    pub(super) running: Option<Running>,
}

pub(super) fn look(wanted: Option<X11Apps>) -> X11Apps {
    wanted.unwrap_or(X11Apps::Sharp)
}

pub(super) struct Running {
    pub(super) run: Run,
    pub(super) id: u64,
    pub(super) pid: Option<u32>,
    pub(super) look: X11Apps,
}

pub fn installed(patience: Duration) -> Result<&'static str, String> {
    let path = std::env::var_os("PATH");
    within(patience, move || chosen(path.as_deref()))
}

fn within(
    patience: Duration,
    look: impl FnOnce() -> Result<&'static str, String> + Send + 'static,
) -> Result<&'static str, String> {
    let (tell, looked) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("bach-x11-look".to_string())
        .spawn(move || {
            let _ = tell.send(look());
        })
        .map_err(|error| {
            format!("cannot start the thread that looks for the X11 program: {error}")
        })?;
    looked.recv_timeout(patience).unwrap_or_else(|_| {
        Err(format!(
            "looking for the X11 program took longer than {} seconds",
            patience.as_secs()
        ))
    })
}

fn chosen(path: Option<&OsStr>) -> Result<&'static str, String> {
    let program = PROGRAMS.into_iter().find(|program| runs(program, path));
    match program {
        Some(program) if runs(SERVER, path) => Ok(program),
        Some(_) => Err(format!("`{SERVER}` is not installed")),
        None => Err("`xwayland-satellite` is not installed".to_string()),
    }
}

fn runs(program: &str, path: Option<&OsStr>) -> bool {
    path.into_iter()
        .flat_map(std::env::split_paths)
        .map(|folder| folder.join(program))
        .any(|file| {
            fs::metadata(&file).is_ok_and(|found| found.is_file())
                && accessat(CWD, &file, Access::EXEC_OK, AtFlags::EACCESS).is_ok()
        })
}

pub fn opened(
    program: &'static str,
    runtime: Option<&Path>,
    wayland: &str,
) -> Result<(Offer, UnixListener), String> {
    let runtime = runtime.ok_or("XDG_RUNTIME_DIR is not set")?;
    let (gate, listener) = Gate::open(runtime, wayland)?;
    let address = Address::open(Path::new("/tmp"))?;
    let offer = Offer {
        program,
        address,
        gate,
    };
    Ok((offer, listener))
}

impl Gate {
    fn open(runtime: &Path, wayland: &str) -> Result<(Gate, UnixListener), String> {
        let name = format!("{GATE}{wayland}");
        let socket = runtime.join(&name);
        match open_to_us(&socket) {
            Ok(Some((listener, _socket))) => Ok((Gate { name, _socket }, listener.into())),
            Ok(None) => Err(format!("{} is taken", socket.display())),
            Err(error) => Err(format!("cannot listen on {}: {error}", socket.display())),
        }
    }
}

impl Address {
    fn open(tmp: &Path) -> Result<Address, String> {
        let sockets = tmp.join(SOCKETS);
        trusted(&sockets)?;
        for number in 0..NUMBERS {
            let lock = tmp.join(format!(".X{number}-lock"));
            let Some(lock) = locked(&lock)? else {
                continue;
            };
            let socket = sockets.join(format!("X{number}"));
            match listening(&socket) {
                Ok(Some((listener, socket, hidden))) => {
                    return Ok(Address {
                        listener,
                        number: Number {
                            number,
                            _socket: socket,
                            _lock: lock,
                            _abstract: hidden,
                        },
                    });
                }
                Ok(None) => {}
                Err(error) => {
                    return Err(format!("cannot listen on {}: {error}", socket.display()));
                }
            }
        }
        Err(format!("the first {NUMBERS} X11 displays are all taken"))
    }

    pub fn name(&self) -> String {
        format!(":{}", self.number.number)
    }

    pub(super) fn refuses_who_waits(&self) -> Result<(), String> {
        self.emptied()
            .map_err(|error| format!("cannot refuse the X11 apps that wait: {error}"))
    }

    fn emptied(&self) -> Result<(), Errno> {
        ioctl_fionbio(&self.listener, true)?;
        for _ in 0..=WAITING {
            match accept_with(&self.listener, SocketFlags::CLOEXEC) {
                Ok(_) | Err(Errno::INTR | Errno::CONNABORTED) => {}
                Err(Errno::AGAIN) => break,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

impl AsFd for Address {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Entry {
    fn of(path: &Path) -> Result<Entry, Errno> {
        let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let held = open(path, flags, Mode::empty())?;
        let path = path.to_path_buf();
        Ok(Entry { path, held })
    }

    fn still_there(&self) -> bool {
        let both = fstat(&self.held).and_then(|made| Ok((made, lstat(&self.path)?)));
        both.is_ok_and(|(made, there)| (made.st_dev, made.st_ino) == (there.st_dev, there.st_ino))
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if self.still_there() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn trusted(sockets: &Path) -> Result<(), String> {
    let shown = sockets.display();
    match fs::DirBuilder::new().mode(ANYONE).create(sockets) {
        Ok(()) => fs::set_permissions(sockets, Permissions::from_mode(ANYONE))
            .map_err(|error| format!("cannot open {shown} to all: {error}"))?,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("cannot make {shown}: {error}")),
    }
    let found = fs::symlink_metadata(sockets)
        .map_err(|error| format!("cannot look at {shown}: {error}"))?;
    let ours = [0, rustix::process::geteuid().as_raw()].contains(&found.uid());
    let safe = found.mode() & OTHERS_WRITE == 0 || found.mode() & STICKY != 0;
    if found.is_dir() && ours && safe {
        Ok(())
    } else {
        Err(format!(
            "another user could put a socket of theirs into {shown}"
        ))
    }
}

fn locked(lock: &Path) -> Result<Option<Entry>, String> {
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o444)
        .open(lock);
    let mut file = match made {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(None),
        Err(error) => return Err(format!("cannot make {}: {error}", lock.display())),
    };
    let written = writeln!(file, "{:>10}", std::process::id());
    let entry = Entry {
        path: lock.to_path_buf(),
        held: file.into(),
    };
    written
        .map(|()| Some(entry))
        .map_err(|error| format!("cannot write {}: {error}", lock.display()))
}

fn listening(socket: &Path) -> Result<Option<(OwnedFd, Entry, OwnedFd)>, Errno> {
    let name = SocketAddrUnix::new_abstract_name(socket.as_os_str().as_bytes())?;
    let Some(hidden) = bound(&name)? else {
        return Ok(None);
    };
    let opened = open_to_us(socket)?;
    Ok(opened.map(|(listener, entry)| (listener, entry, hidden)))
}

fn open_to_us(socket: &Path) -> Result<Option<(OwnedFd, Entry)>, Errno> {
    let address = SocketAddrUnix::new(socket)?;
    if !free(socket, &address)? {
        return Ok(None);
    }
    let Some(listener) = bound(&address)? else {
        return Ok(None);
    };
    let entry = Entry::of(socket).inspect_err(|_| {
        let _ = fs::remove_file(socket);
    })?;
    fs::set_permissions(socket, Permissions::from_mode(0o700))
        .map_err(|error| Errno::from_io_error(&error).unwrap_or(Errno::IO))?;
    listen(&listener, WAITING)?;
    Ok(Some((listener, entry)))
}

fn free(socket: &Path, address: &SocketAddrUnix) -> Result<bool, Errno> {
    let left = match fs::symlink_metadata(socket) {
        Ok(left) => left,
        Err(error) => return Ok(error.kind() == ErrorKind::NotFound),
    };
    let ours = left.uid() == rustix::process::geteuid().as_raw();
    if !left.file_type().is_socket() || !ours {
        return Ok(false);
    }
    let dead = connect(made()?, address) == Err(Errno::CONNREFUSED);
    Ok(dead && fs::remove_file(socket).is_ok())
}

fn bound(address: &SocketAddrUnix) -> Result<Option<OwnedFd>, Errno> {
    let socket = made()?;
    match bind(&socket, address) {
        Ok(()) => Ok(Some(socket)),
        Err(Errno::ADDRINUSE) => Ok(None),
        Err(error) => Err(error),
    }
}

fn made() -> Result<OwnedFd, Errno> {
    socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::wayland::Intake;
    use std::io::Read;
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixStream};
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    #[test]
    fn the_template_of_the_settings_file_says_how_x11_apps_look() {
        assert_eq!(crate::settings::template().x11_apps, Some(look(None)));
    }

    pub(in crate::wayland) struct Tmp(PathBuf);

    impl Tmp {
        pub(in crate::wayland) fn new() -> Tmp {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let tmp = std::env::temp_dir().join(format!("bach-x11-{}-{next}", std::process::id()));
            fs::create_dir(&tmp).unwrap();
            Tmp(tmp)
        }

        pub(in crate::wayland) fn folder(&self) -> &Path {
            &self.0
        }

        pub(in crate::wayland) fn deaf(&self) -> Offer {
            let number = self.address().number;
            let listener = made().unwrap();
            Offer {
                program: PROGRAMS[1],
                address: Address { listener, number },
                gate: self.gate().0,
            }
        }

        fn gate(&self) -> (Gate, UnixListener) {
            Gate::open(&self.0, "wayland-9").unwrap()
        }

        fn address(&self) -> Address {
            Address::open(&self.0).unwrap()
        }

        pub(in crate::wayland) fn offer(&self) -> Offer {
            self.offer_with_gate().0
        }

        pub(in crate::wayland) fn offer_with_gate(&self) -> (Offer, UnixListener) {
            let (gate, listener) = self.gate();
            let offer = Offer {
                program: "bach-xwayland-satellite",
                address: self.address(),
                gate,
            };
            (offer, listener)
        }

        pub(in crate::wayland) fn through_the_gate(&self) -> std::io::Result<UnixStream> {
            UnixStream::connect(self.0.join("bach-x11-wayland-9"))
        }

        pub(in crate::wayland) fn app(&self, number: u32) -> std::io::Result<UnixStream> {
            UnixStream::connect(self.0.join(SOCKETS).join(format!("X{number}")))
        }

        pub(in crate::wayland) fn left(&self) -> Vec<String> {
            let mut left: Vec<String> = [self.0.clone(), self.0.join(SOCKETS)]
                .iter()
                .flat_map(|folder| fs::read_dir(folder).unwrap())
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .filter(|name| name != SOCKETS)
                .collect();
            left.sort();
            left
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_first_free_number_is_taken_for_this_user_alone_and_given_back() {
        let tmp = Tmp::new();
        let first = tmp.address();
        let second = tmp.address();
        assert_eq!((first.name(), second.name()), (":0".into(), ":1".into()));
        assert_eq!(tmp.left(), [".X0-lock", ".X1-lock", "X0", "X1"]);
        let sockets = tmp.0.join(SOCKETS);
        let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o7777;
        assert_eq!(mode(&sockets), ANYONE);
        assert_eq!(mode(&sockets.join("X0")), 0o700);
        let lock = fs::read_to_string(tmp.0.join(".X0-lock")).unwrap();
        assert_eq!(lock, format!("{:>10}\n", std::process::id()));
        drop(first);
        assert_eq!(tmp.left(), [".X1-lock", "X1"]);
        assert_eq!(tmp.address().name(), ":0");
    }

    #[test]
    fn a_socket_someone_listens_on_is_left_alone_and_a_dead_one_is_replaced() {
        let tmp = Tmp::new();
        drop(tmp.address());
        let sockets = tmp.0.join(SOCKETS);
        let _theirs = UnixListener::bind(sockets.join("X0")).unwrap();
        drop(UnixListener::bind(sockets.join("X1")).unwrap());
        let ours = tmp.address();
        assert_eq!(ours.name(), ":1");
        assert_eq!(tmp.left(), [".X1-lock", "X0", "X1"]);
        assert!(tmp.app(1).is_ok());
    }

    #[test]
    fn only_a_dead_socket_makes_room_for_another() {
        let tmp = Tmp::new();
        drop(tmp.address());
        let sockets = tmp.0.join(SOCKETS);
        fs::write(sockets.join("X0"), "a file of the user").unwrap();
        drop(UnixListener::bind(sockets.join("dead")).unwrap());
        std::os::unix::fs::symlink(sockets.join("dead"), sockets.join("X1")).unwrap();
        fs::create_dir(sockets.join("X2")).unwrap();
        assert_eq!(tmp.address().name(), ":3");
        let kept = fs::read_to_string(sockets.join("X0")).unwrap();
        assert_eq!(kept, "a file of the user");
        assert!(fs::symlink_metadata(sockets.join("X1")).is_ok());
    }

    #[test]
    fn what_took_the_place_of_the_address_stays_when_bach_gives_it_back() {
        let tmp = Tmp::new();
        let entries = [tmp.0.join(".X0-lock"), tmp.0.join(SOCKETS).join("X0")];
        let Address { listener, number } = tmp.address();
        drop(listener);
        for entry in &entries {
            fs::remove_file(entry).unwrap();
            fs::write(entry, "theirs").unwrap();
        }
        drop(number);
        for entry in &entries {
            assert_eq!(fs::read_to_string(entry).unwrap(), "theirs");
            fs::remove_file(entry).unwrap();
        }
        let ours = tmp.address();
        fs::remove_file(&entries[1]).unwrap();
        let theirs = UnixListener::bind(&entries[1]).unwrap();
        drop(ours);
        assert_eq!(tmp.left(), ["X0"]);
        assert!(tmp.app(0).is_ok());
        drop(theirs);
    }

    #[test]
    fn the_hidden_name_of_the_address_is_held_and_leads_nobody_anywhere() {
        let tmp = Tmp::new();
        let sockets = tmp.0.join(SOCKETS);
        let hidden = |number: u32| {
            let path = sockets.join(format!("X{number}"));
            SocketAddr::from_abstract_name(path.as_os_str().as_bytes()).unwrap()
        };
        let theirs = UnixListener::bind_addr(&hidden(0)).unwrap();
        let ours = tmp.address();
        assert_eq!(ours.name(), ":1");
        assert_eq!(tmp.left(), [".X1-lock", "X1"]);
        let taken = UnixListener::bind_addr(&hidden(1)).unwrap_err();
        assert_eq!(taken.kind(), ErrorKind::AddrInUse);
        let led = UnixStream::connect_addr(&hidden(1)).unwrap_err();
        assert_eq!(led.kind(), ErrorKind::ConnectionRefused);
        assert!(tmp.app(1).is_ok());
        drop((theirs, ours));
        assert!(UnixListener::bind_addr(&hidden(1)).is_ok());
    }

    #[test]
    fn a_socket_that_was_made_to_wait_holds_nobody_up_when_the_apps_are_refused() {
        let tmp = Tmp::new();
        let address = tmp.address();
        ioctl_fionbio(&address, false).unwrap();
        let mut app = tmp.app(0).unwrap();
        let (tell, done) = mpsc::channel();
        std::thread::spawn(move || {
            tell.send(address.refuses_who_waits()).unwrap();
            address
        });
        assert_eq!(done.recv_timeout(Duration::from_secs(5)), Ok(Ok(())));
        assert!(matches!(app.read(&mut [0]), Ok(0) | Err(_)));
    }

    #[test]
    fn the_program_gets_a_way_into_bach_that_goes_with_it() {
        let tmp = Tmp::new();
        fs::create_dir(tmp.0.join(SOCKETS)).unwrap();
        let gate = || Gate::open(&tmp.0, "wayland-9");
        let refused = |why: &str| {
            let shown = tmp.0.join("bach-x11-wayland-9");
            assert_eq!(gate().err(), Some(format!("{} {why}", shown.display())));
        };
        let (ours, listener) = gate().unwrap();
        assert_eq!(ours.name, "bach-x11-wayland-9");
        assert_eq!(tmp.left(), ["bach-x11-wayland-9"]);
        let mode = fs::metadata(tmp.0.join(&ours.name)).unwrap().mode();
        assert_eq!(mode & 0o7777, 0o700);
        let _app = tmp.through_the_gate().unwrap();
        assert!(Intake::accept(&listener).unwrap().is_some());
        assert!(Intake::accept(&listener).unwrap().is_none());
        refused("is taken");
        drop(ours);
        assert_eq!(tmp.left(), Vec::<String>::new());
        drop(UnixListener::bind(tmp.0.join("bach-x11-wayland-9")).unwrap());
        assert!(gate().is_ok());
        fs::write(tmp.0.join("bach-x11-wayland-9"), "a file of the user").unwrap();
        refused("is taken");
        assert_eq!(tmp.left(), ["bach-x11-wayland-9"]);
    }

    #[test]
    fn a_look_that_hangs_is_given_up() {
        let (_never, hangs) = mpsc::channel::<()>();
        let look = move || {
            let _ = hangs.recv();
            Ok("found")
        };
        assert_eq!(
            within(Duration::from_millis(20), look),
            Err("looking for the X11 program took longer than 0 seconds".to_string())
        );
        assert_eq!(within(Duration::from_secs(60), || Ok("found")), Ok("found"));
    }

    #[test]
    fn a_folder_another_user_could_change_is_not_used() {
        let tmp = Tmp::new();
        let sockets = tmp.0.join(SOCKETS);
        fs::create_dir(&sockets).unwrap();
        fs::set_permissions(&sockets, Permissions::from_mode(0o777)).unwrap();
        assert!(Address::open(&tmp.0).is_err());
        fs::remove_dir(&sockets).unwrap();
        std::os::unix::fs::symlink(std::env::temp_dir(), &sockets).unwrap();
        assert!(Address::open(&tmp.0).is_err());
        fs::remove_file(&sockets).unwrap();
        fs::create_dir(&sockets).unwrap();
        assert_eq!(tmp.left(), Vec::<String>::new());
    }

    #[test]
    fn a_program_is_installed_when_the_path_holds_a_file_that_can_be_run() {
        let tmp = Tmp::new();
        let file = tmp.0.join("Xwayland");
        let first = tmp.0.join("first");
        fs::create_dir(&first).unwrap();
        fs::write(first.join("Xwayland"), "").unwrap();
        fs::set_permissions(first.join("Xwayland"), Permissions::from_mode(0o644)).unwrap();
        let path = std::env::join_paths([Path::new("/nowhere"), &first, &tmp.0]).unwrap();
        assert!(!runs("Xwayland", Some(&path)));
        fs::write(&file, "").unwrap();
        fs::set_permissions(&file, Permissions::from_mode(0o644)).unwrap();
        assert!(!runs("Xwayland", Some(&path)));
        fs::set_permissions(&file, Permissions::from_mode(0o755)).unwrap();
        assert!(runs("Xwayland", Some(&path)));
        assert!(!runs("Xwayland", None));
    }

    #[test]
    fn a_build_of_our_own_is_chosen_before_the_one_that_is_installed() {
        let tmp = Tmp::new();
        let path = tmp.0.clone().into_os_string();
        let puts = |name: &str| {
            fs::write(tmp.0.join(name), "").unwrap();
            fs::set_permissions(tmp.0.join(name), Permissions::from_mode(0o755)).unwrap();
        };
        let missing = |program: &str| Err(format!("`{program}` is not installed"));
        assert_eq!(chosen(Some(&path)), missing("xwayland-satellite"));
        puts("xwayland-satellite");
        assert_eq!(chosen(Some(&path)), missing("Xwayland"));
        puts("Xwayland");
        assert_eq!(chosen(Some(&path)), Ok("xwayland-satellite"));
        puts("bach-xwayland-satellite");
        assert_eq!(chosen(Some(&path)), Ok("bach-xwayland-satellite"));
        fs::remove_file(tmp.0.join("xwayland-satellite")).unwrap();
        assert_eq!(chosen(Some(&path)), Ok("bach-xwayland-satellite"));
        assert_eq!(chosen(None), missing("xwayland-satellite"));
    }
}
