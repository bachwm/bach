use std::cell::Cell;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use calloop::generic::Generic;
use calloop::{Interest, LoopHandle, Mode as PollMode, PostAction};
use rustix::fs::{FileType, fstat};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::AddressFamily;
use rustix::net::SocketType;
use rustix::net::sockopt::{socket_acceptconn, socket_domain, socket_type};
use smithay::reexports::wayland_protocols::wp::security_context::v1::server::wp_security_context_manager_v1::{
    self, WpSecurityContextManagerV1,
};
use smithay::reexports::wayland_protocols::wp::security_context::v1::server::wp_security_context_v1::{
    self, WpSecurityContextV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::held::Kind;
use super::{Host, INTAKE_PAUSE, Intake, Server, resume_later, trusted};
use crate::watchdog::Doing;

pub const MANAGER_VERSION: u32 = 1;
pub const SANDBOXES: usize = 64;

pub struct Opened {
    listener: UnixListener,
    close: OwnedFd,
    _alive: Arc<()>,
}

pub(super) struct Sandboxes {
    alive: Arc<()>,
    pub(super) opened: Vec<Opened>,
}

impl Sandboxes {
    pub(super) fn new() -> Sandboxes {
        Sandboxes {
            alive: Arc::new(()),
            opened: Vec::new(),
        }
    }

    pub(super) fn live(&self) -> usize {
        Arc::strong_count(&self.alive) - 1
    }

    fn open(&mut self, listener: UnixListener, close: OwnedFd) -> Result<(), String> {
        if self.live() >= SANDBOXES {
            return Err(format!(
                "a sandbox for apps was refused: {SANDBOXES} are already open"
            ));
        }
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("a sandbox for apps was refused: {e}"))?;
        self.opened.push(Opened {
            listener,
            close,
            _alive: Arc::clone(&self.alive),
        });
        Ok(())
    }

    pub(super) fn take(&mut self) -> Vec<Opened> {
        std::mem::take(&mut self.opened)
    }
}

pub struct Context(Mutex<Option<Waiting>>);

struct Waiting {
    listener: UnixListener,
    close: OwnedFd,
    engine: bool,
    app: bool,
    instance: bool,
}

impl Intake for UnixListener {
    fn accept(&self) -> io::Result<Option<UnixStream>> {
        match UnixListener::accept(self) {
            Ok((stream, _)) => Ok(Some(stream)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        }
    }
}

pub(super) struct Gate {
    pub(super) listener: UnixListener,
    pub(super) close: Rc<OwnedFd>,
}

impl AsFd for Gate {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Intake for Gate {
    fn accept(&self) -> io::Result<Option<UnixStream>> {
        if ended(&*self.close) {
            return Ok(None);
        }
        Intake::accept(&self.listener)
    }
}

fn listens(listen: &OwnedFd) -> bool {
    socket_acceptconn(listen).unwrap_or(false)
        && socket_type(listen).is_ok_and(|kind| kind == SocketType::STREAM)
        && socket_domain(listen).is_ok_and(|family| family == AddressFamily::UNIX)
}

fn ended(close: &impl AsFd) -> bool {
    let mut asked = [PollFd::new(close, PollFlags::empty())];
    let none = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    match poll(&mut asked, Some(&none)) {
        Ok(_) => asked
            .iter()
            .any(|fd| fd.revents().intersects(PollFlags::HUP | PollFlags::ERR)),
        Err(_) => false,
    }
}

fn closes(close: &OwnedFd) -> bool {
    fstat(close).is_ok_and(|stat| {
        matches!(
            FileType::from_raw_mode(stat.st_mode),
            FileType::Fifo | FileType::Socket
        )
    })
}

impl GlobalDispatch<WpSecurityContextManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<WpSecurityContextManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        data_init.init(resource, ());
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        trusted(&client)
    }
}

impl Dispatch<WpSecurityContextManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        manager: &WpSecurityContextManagerV1,
        request: wp_security_context_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let wp_security_context_manager_v1::Request::CreateListener {
            id,
            listen_fd,
            close_fd,
        } = request
        else {
            return;
        };
        if !trusted(client) {
            manager.post_error(
                wp_security_context_manager_v1::Error::Nested,
                "a sandboxed app cannot make sandboxes",
            );
            return;
        }
        if !listens(&listen_fd) {
            manager.post_error(
                wp_security_context_manager_v1::Error::InvalidListenFd,
                "listen_fd is not a listening Unix stream socket",
            );
            return;
        }
        if !closes(&close_fd) {
            manager.post_error(
                wp_security_context_manager_v1::Error::InvalidListenFd,
                "close_fd is neither a pipe nor a socket",
            );
            return;
        }
        data_init.init(
            id,
            Context(Mutex::new(Some(Waiting {
                listener: UnixListener::from(listen_fd),
                close: close_fd,
                engine: false,
                app: false,
                instance: false,
            }))),
        );
        state.made(client, Kind::Device);
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &WpSecurityContextManagerV1,
        _data: &(),
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<WpSecurityContextV1, Context> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        context: &WpSecurityContextV1,
        request: wp_security_context_v1::Request,
        data: &Context,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        let Ok(mut held) = data.0.lock() else {
            return;
        };
        if matches!(request, wp_security_context_v1::Request::Destroy) {
            return;
        }
        let Some(waiting) = held.as_mut() else {
            context.post_error(
                wp_security_context_v1::Error::AlreadyUsed,
                "this security context was already committed",
            );
            return;
        };
        let set = match request {
            wp_security_context_v1::Request::SetSandboxEngine { .. } => &mut waiting.engine,
            wp_security_context_v1::Request::SetAppId { .. } => &mut waiting.app,
            wp_security_context_v1::Request::SetInstanceId { .. } => &mut waiting.instance,
            wp_security_context_v1::Request::Commit => {
                if let Some(waiting) = held.take()
                    && let Err(error) = state.sandboxes.open(waiting.listener, waiting.close)
                {
                    state.say(error);
                }
                return;
            }
            _ => return,
        };
        if std::mem::replace(set, true) {
            context.post_error(
                wp_security_context_v1::Error::AlreadySet,
                "this value of the security context was already set",
            );
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &WpSecurityContextV1,
        _data: &Context,
    ) {
        state.held.gone(&client, Kind::Device);
    }
}

pub fn listen<S: Host>(handle: &LoopHandle<'static, S>, opened: Opened) -> Result<(), String> {
    let Opened {
        listener,
        close,
        _alive,
    } = opened;
    let close = Rc::new(close);
    let watched = Rc::clone(&close);
    let gate = Gate { listener, close };
    let own: Rc<Cell<Option<calloop::RegistrationToken>>> = Rc::default();
    let token = Rc::clone(&own);
    let intake = handle
        .insert_source(
            Generic::new(gate, Interest::READ, PollMode::Level),
            move |_, gate, state: &mut S| {
                let _alive = &_alive;
                if ended(&*gate.close) {
                    return Ok(PostAction::Remove);
                }
                let pulse = state.pulse();
                let _busy = pulse.busy(Doing::Clients);
                let Some(server) = state.server() else {
                    return Ok(PostAction::Continue);
                };
                match server.accept_sandboxed(&**gate) {
                    Ok(refused) => {
                        for error in refused {
                            state.remark(&error);
                        }
                        Ok(PostAction::Continue)
                    }
                    Err(error) => {
                        state.remark(&format!(
                            "{error}; no new sandboxed clients for {} ms",
                            INTAKE_PAUSE.as_millis()
                        ));
                        if let Some(intake) = token.get() {
                            resume_later(state, intake);
                        }
                        Ok(PostAction::Disable)
                    }
                }
            },
        )
        .map_err(|e| format!("cannot take the clients of a sandbox: {e}"))?;
    own.set(Some(intake));
    handle
        .insert_source(
            Generic::new(watched, Interest::EMPTY, PollMode::Level),
            move |_, close, state: &mut S| {
                if !ended(&**close) {
                    return Ok(PostAction::Continue);
                }
                state.handle().remove(intake);
                Ok(PostAction::Remove)
            },
        )
        .map(drop)
        .map_err(|e| {
            handle.remove(intake);
            format!("cannot watch a sandbox for its end: {e}")
        })
}
