use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::inside::name;
use crate::run::{Limits, Run};

pub(crate) const TMUX: &str = "tmux";
const PATIENCE: Duration = Duration::from_millis(500);
const MOST_TOLD: usize = 64 << 10;
const FOLDER: &str = "TMUX_TMPDIR";
const USUAL_FOLDER: &str = "/tmp";
const USUAL_LABEL: &str = "default";
const ASKS: [&str; 3] = ["list-clients", "-F", "#{client_pid} #{pane_pid}"];
const WITH_VALUES: [char; 5] = ['c', 'f', 'L', 'S', 'T'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Client {
    process: u32,
    pane: u32,
}

type Clients = Vec<(Server, Vec<Client>)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Server {
    At(String),
    Called { label: String, folder: String },
}

pub trait Panes {
    fn pane(&mut self, client: u32, server: Server) -> Option<u32>;
}

struct Program {
    words: Vec<String>,
    patience: Duration,
}

impl Default for Program {
    fn default() -> Program {
        Program::of(vec![TMUX.to_string()])
    }
}

#[derive(Default)]
pub struct Waits {
    program: Program,
    until: Option<Instant>,
    told: Clients,
}

impl Panes for Waits {
    fn pane(&mut self, client: u32, server: Server) -> Option<u32> {
        if !self.told.iter().any(|(one, _)| *one == server) {
            let until = self
                .until
                .get_or_insert_with(|| Instant::now() + self.program.patience);
            let left = until.saturating_duration_since(Instant::now());
            let clients = self.program.clients(&server, left, None);
            self.told
                .push((server.clone(), clients.unwrap_or_default()));
        }
        pane(&self.told, client, &server)
    }
}

#[derive(Default)]
struct Board {
    wanted: Option<Vec<Server>>,
    told: Clients,
}

#[derive(Default)]
pub struct Beside {
    program: Option<Program>,
    met: Vec<Server>,
    board: Arc<Mutex<Board>>,
    asker: Option<Asker>,
}

struct Asker {
    ours: Option<UnixStream>,
    thread: Option<JoinHandle<()>>,
}

impl Beside {
    pub fn of(program: Vec<String>) -> Beside {
        Beside {
            program: Some(Program::of(program)),
            ..Beside::default()
        }
    }

    pub fn asks(&mut self) -> bool {
        let met = std::mem::take(&mut self.met);
        if met.is_empty() {
            return false;
        }
        if self.asker.is_none() {
            let program = self.program.take().unwrap_or_default();
            self.asker = Asker::starts(program, Arc::clone(&self.board));
        }
        let ours = self.asker.as_mut().and_then(|asker| asker.ours.as_mut());
        let Some(ours) = ours else {
            return false;
        };
        now(&self.board).wanted = Some(met);
        let _ = ours.write(b"?");
        true
    }

    pub fn rests(&mut self) {
        self.met.clear();
    }
}

impl Panes for Beside {
    fn pane(&mut self, client: u32, server: Server) -> Option<u32> {
        let pane = pane(&now(&self.board).told, client, &server);
        if !self.met.contains(&server) {
            self.met.push(server);
        }
        pane
    }
}

impl Asker {
    fn starts(program: Program, board: Arc<Mutex<Board>>) -> Option<Asker> {
        let (ours, theirs) = UnixStream::pair().ok()?;
        ours.set_nonblocking(true).ok()?;
        let thread = thread::Builder::new()
            .name("bach-tmux".to_string())
            .spawn(move || answers(&program, theirs, &board))
            .ok()?;
        Some(Asker {
            ours: Some(ours),
            thread: Some(thread),
        })
    }
}

impl Drop for Asker {
    fn drop(&mut self) {
        self.ours = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn answers(program: &Program, mut other_end: UnixStream, board: &Mutex<Board>) {
    let mut asked = [0; 64];
    loop {
        match other_end.read(&mut asked) {
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) | Ok(0) => return,
            Ok(_) => {}
        }
        let Some(wanted) = now(board).wanted.take() else {
            continue;
        };
        now(board).told.retain(|(one, _)| wanted.contains(one));
        for server in wanted {
            let clients = program.clients(&server, program.patience, Some(other_end.as_fd()));
            let mut board = now(board);
            board.told.retain(|(one, _)| *one != server);
            board.told.push((server, clients.unwrap_or_default()));
        }
    }
}

fn now(board: &Mutex<Board>) -> MutexGuard<'_, Board> {
    board.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Program {
    fn of(words: Vec<String>) -> Program {
        Program {
            words,
            patience: PATIENCE,
        }
    }

    fn clients(
        &self,
        server: &Server,
        patience: Duration,
        other_end: Option<BorrowedFd<'_>>,
    ) -> Option<Vec<Client>> {
        let (program, first) = self.words.split_first()?;
        let mut command = Command::new(program);
        command
            .args(first)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("TMUX");
        match server {
            Server::At(path) => command.args(["-S", path]),
            Server::Called { label, folder } => command.args(["-L", label]).env(FOLDER, folder),
        };
        command.args(ASKS);
        if patience.is_zero() {
            return None;
        }
        let limits = Limits {
            patience,
            bytes: MOST_TOLD,
            other_end,
        };
        clients(&Run::answer(&mut command, limits)?)
    }
}

impl Server {
    pub(crate) fn of(words: &[u8], environment: &[u8]) -> Server {
        let words: Vec<String> = parts(words).collect();
        let mut words = words.iter().skip_while(|word| name(word) != TMUX).skip(1);
        let mut label = USUAL_LABEL.to_string();
        let mut path = None;
        while let Some(letters) = words.next().and_then(|word| word.strip_prefix('-')) {
            let Some(at) = letters.find(WITH_VALUES) else {
                continue;
            };
            let mut rest = letters.chars().skip(at);
            let letter = rest.next();
            let rest: String = rest.collect();
            let value = Some(rest).filter(|rest| !rest.is_empty());
            let value = value.or_else(|| words.next().cloned());
            match (letter, value) {
                (Some('L'), Some(value)) => label = value,
                (Some('S'), Some(value)) => path = Some(value),
                _ => {}
            }
        }
        if let Some(path) = path {
            return Server::At(path);
        }
        let mut variables = parts(environment);
        let folder = variables.find_map(|variable| {
            let (name, value) = variable.split_once('=')?;
            (name == FOLDER && !value.is_empty()).then(|| value.to_string())
        });
        let folder = folder.unwrap_or_else(|| USUAL_FOLDER.to_string());
        Server::Called { label, folder }
    }
}

fn pane(told: &Clients, client: u32, server: &Server) -> Option<u32> {
    let (_, clients) = told.iter().find(|(one, _)| one == server)?;
    let client = clients.iter().find(|one| one.process == client);
    client.map(|client| client.pane)
}

fn parts(written: &[u8]) -> impl Iterator<Item = String> {
    let parts = written.split(|byte| *byte == 0);
    parts
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
}

fn clients(told: &[u8]) -> Option<Vec<Client>> {
    let told = std::str::from_utf8(told).ok()?;
    if !told.is_empty() && !told.ends_with('\n') {
        return None;
    }
    let client = |line: &str| {
        let (process, pane) = line.split_once(' ')?;
        Some(Client {
            process: process.parse().ok()?,
            pane: pane.parse().ok()?,
        })
    };
    told.lines().map(client).collect()
}

#[cfg(test)]
mod tests;
