use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, TrySendError};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use bach_core::{Canvas, Host, Pulse, Server, watch};
use bach_model::{PlaceId, Point, Size, Spot};
use calloop::channel::{self, Event, SyncSender};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, LoopHandle, LoopSignal};

const WAITING_CLIENTS: usize = 16;
const FRAME: Duration = Duration::from_millis(16);
const SCREEN: Spot = Spot {
    place: PlaceId(1),
    at: Point { x: 0, y: 0 },
    size: Size {
        width: 800,
        height: 600,
    },
};

enum Asked {
    Client(UnixStream),
    Stop,
}

struct Running {
    asks: SyncSender<Asked>,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub struct Compositor {
    running: Mutex<Option<Running>>,
}

impl Compositor {
    pub fn start(&self) -> Result<(), String> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running.is_some() {
            return Ok(());
        }
        let (ready, readied) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("bach-wlcs".to_string())
            .spawn(move || fatal_on_panic(|| serve(&ready)))
            .map_err(|e| format!("cannot start Bach's thread: {e}"))?;
        match readied.recv() {
            Ok(Ok(asks)) => {
                *running = Some(Running { asks, thread });
                Ok(())
            }
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err("Bach's thread ended before it was ready".to_string())
            }
        }
    }

    pub fn stop(&self) {
        let running = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(running) = running {
            let _ = running.asks.send(Asked::Stop);
            if running.thread.join().is_err() {
                fatal("Bach's thread panicked");
            }
        }
    }

    pub fn client(&self) -> io::Result<OwnedFd> {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(running) = running.as_ref() else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "Bach is not running",
            ));
        };
        let (app, bach) = UnixStream::pair()?;
        match running.asks.try_send(Asked::Client(bach)) {
            Ok(()) => Ok(OwnedFd::from(app)),
            Err(TrySendError::Full(_)) => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                format!("{WAITING_CLIENTS} clients already wait for Bach"),
            )),
            Err(TrySendError::Disconnected(_)) => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "Bach's thread has ended",
            )),
        }
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        self.stop();
    }
}

struct State {
    handle: LoopHandle<'static, State>,
    signal: LoopSignal,
    server: Option<Server>,
    canvas: Canvas,
    pulse: Pulse,
}

impl Host for State {
    fn handle(&self) -> &LoopHandle<'static, State> {
        &self.handle
    }

    fn pulse(&self) -> Pulse {
        self.pulse.clone()
    }

    fn server(&mut self) -> Option<&mut Server> {
        self.server.as_mut()
    }

    fn remark(&mut self, text: &str) {
        eprintln!("bach-wlcs: {text}");
    }

    fn note(&mut self, text: &str) {
        eprintln!("bach-wlcs: {text}");
    }
}

impl State {
    fn heard(&mut self, event: Event<Asked>) {
        match event {
            Event::Msg(Asked::Client(stream)) => {
                let welcomed = self.server.as_mut().map(|server| server.welcome(stream));
                if let Some(Err(error)) = welcomed {
                    self.remark(&error);
                }
            }
            Event::Msg(Asked::Stop) | Event::Closed => self.signal.stop(),
        }
    }

    fn frame(&mut self) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let drawn = self.canvas.draw(server, SCREEN.at);
        server.tick();
        match drawn {
            Ok(None) => {}
            Ok(Some(failed)) => self.remark(&format!("{failed}; such pictures are left out")),
            Err(error) => self.note(&error),
        }
    }

    fn flush(&mut self) {
        let flushed = self.server.as_mut().map(Server::flush);
        if let Some(Err(error)) = flushed {
            self.remark(&error);
        }
    }
}

fn fatal_on_panic(work: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
        fatal("Bach's thread panicked");
    }
}

fn ended<E: std::fmt::Display>(result: Result<(), E>) {
    if let Err(error) = result {
        fatal(&format!("Bach's loop stopped: {error}"));
    }
}

fn fatal(why: &str) {
    eprintln!("bach-wlcs: {why}, so the whole run stops here");
    std::process::abort();
}

type Ready = mpsc::Sender<Result<SyncSender<Asked>, String>>;

fn serve(ready: &Ready) {
    match prepared() {
        Ok((mut event_loop, mut state, asks)) => {
            if ready.send(Ok(asks)).is_err() {
                return;
            }
            ended(event_loop.run(None, &mut state, State::flush));
        }
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
}

fn prepared() -> Result<(EventLoop<'static, State>, State, SyncSender<Asked>), String> {
    let event_loop: EventLoop<'static, State> =
        EventLoop::try_new().map_err(|e| format!("cannot make Bach's loop: {e}"))?;
    let handle = event_loop.handle();
    let mut server = Server::new()?;
    server.screens(&[SCREEN]);
    watch(&handle, &mut server)?;
    let (asks, heard) = channel::sync_channel(WAITING_CLIENTS);
    handle
        .insert_source(heard, |event, (), state: &mut State| state.heard(event))
        .map_err(|e| format!("cannot hear WLCS: {}", e.error))?;
    handle
        .insert_source(Timer::from_duration(FRAME), |_, (), state: &mut State| {
            state.frame();
            TimeoutAction::ToDuration(FRAME)
        })
        .map_err(|e| format!("cannot keep time: {}", e.error))?;
    let state = State {
        handle,
        signal: event_loop.get_signal(),
        server: Some(server),
        canvas: Canvas::new(SCREEN.size.width, SCREEN.size.height)?,
        pulse: Pulse::default(),
    };
    Ok((event_loop, state, asks))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::time::Duration;

    use super::*;

    fn answered(fd: OwnedFd) -> bool {
        let mut stream = UnixStream::from(fd);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut sync = Vec::new();
        for word in [1u32, (12 << 16), 2] {
            sync.extend_from_slice(&word.to_ne_bytes());
        }
        stream.write_all(&sync).unwrap();
        let mut heard = Vec::new();
        let mut buffer = [0u8; 256];
        while heard.len() < 8 {
            let read = stream.read(&mut buffer).unwrap();
            if read == 0 {
                return false;
            }
            heard.extend_from_slice(&buffer[..read]);
        }
        let object = u32::from_ne_bytes(heard[0..4].try_into().unwrap());
        let opcode = u32::from_ne_bytes(heard[4..8].try_into().unwrap()) & 0xffff;
        object == 2 && opcode == 0
    }

    #[test]
    fn a_started_bach_answers_a_client_on_the_socket_it_gave() {
        let compositor = Compositor::default();
        compositor.start().unwrap();
        assert!(answered(compositor.client().unwrap()));
        assert!(answered(compositor.client().unwrap()));
        compositor.stop();
    }

    const PLANTED: &str = "BACH_WLCS_PLANTED";

    fn aborted_alone(test: &str) -> String {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("running::tests::{test}"), "--nocapture"])
            .env(PLANTED, "1")
            .output()
            .unwrap();
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&run.status),
            Some(6)
        );
        String::from_utf8_lossy(&run.stderr).into_owned()
    }

    #[test]
    fn a_panic_on_bach_s_thread_ends_the_whole_process() {
        if std::env::var_os(PLANTED).is_some() {
            fatal_on_panic(|| std::panic::panic_any("planted"));
            return;
        }
        let said = aborted_alone("a_panic_on_bach_s_thread_ends_the_whole_process");
        assert!(
            said.contains("Bach's thread panicked, so the whole run stops here"),
            "{said}"
        );
    }

    #[test]
    fn an_error_of_bach_s_loop_ends_the_whole_process() {
        ended(Ok::<(), String>(()));
        if std::env::var_os(PLANTED).is_some() {
            ended(Err("planted"));
            return;
        }
        let said = aborted_alone("an_error_of_bach_s_loop_ends_the_whole_process");
        assert!(
            said.contains("Bach's loop stopped: planted, so the whole run stops here"),
            "{said}"
        );
    }

    #[test]
    fn a_stopped_bach_gives_no_socket() {
        let compositor = Compositor::default();
        assert_eq!(
            compositor.client().unwrap_err().kind(),
            io::ErrorKind::NotConnected
        );
        compositor.start().unwrap();
        compositor.stop();
        compositor.stop();
        assert_eq!(
            compositor.client().unwrap_err().kind(),
            io::ErrorKind::NotConnected
        );
    }

    #[test]
    fn a_second_start_keeps_the_running_bach() {
        let compositor = Compositor::default();
        compositor.start().unwrap();
        let first = compositor.client().unwrap();
        compositor.start().unwrap();
        assert!(answered(first));
        compositor.stop();
        compositor.start().unwrap();
        assert!(answered(compositor.client().unwrap()));
    }
}
