use std::os::fd::BorrowedFd;

use bach_model::{Time, WindowId};
use rustix::event::{PollFd, PollFlags, Timespec};
use rustix::process::Pid;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::life::runner::{Process, Runner};
use super::protocol::x11::bach_x11_v1::{self, BachX11V1, How};
use super::{Guest, Server, from_x11};

const VERSION: u32 = 1;
pub(super) const TO_END_MS: u64 = 3000;
pub(super) const TO_GO_MS: u64 = 1000;

pub(super) struct Opener {
    process: Pid,
    born: u64,
}

impl Opener {
    pub(super) fn behind(stream: BorrowedFd<'_>) -> Option<Opener> {
        Opener::of(rustix::net::sockopt::socket_peercred(stream).ok()?.pid)
    }

    fn of(process: Pid) -> Option<Opener> {
        let born = born(process)?;
        Some(Opener { process, born })
    }

    fn runs(&self) -> Option<Process> {
        if self.process.is_init() || self.process == rustix::process::getpid() {
            return None;
        }
        let runs = Process::numbered(self.process).ok()?;
        (born(self.process) == Some(self.born)).then_some(runs)
    }
}

fn born(process: Pid) -> Option<u64> {
    born_in(&std::fs::read(format!("/proc/{process}/stat")).ok()?)
}

fn born_in(stat: &[u8]) -> Option<u64> {
    let name_ends = stat.iter().rposition(|byte| *byte == b')')?;
    let after = std::str::from_utf8(stat.get(name_ends + 1..)?).ok()?;
    after.split_ascii_whitespace().nth(19)?.parse().ok()
}

#[derive(Clone, Copy)]
enum Stage {
    Asked,
    Told(Time),
    Forced(Time),
}

struct Ending {
    window: WindowId,
    stage: Stage,
    again: bool,
    shown: bool,
    process: Option<Process>,
}

impl Ending {
    fn is_due(&self, now: Time) -> bool {
        match self.stage {
            Stage::Asked => true,
            Stage::Told(until) => self.again || now >= until,
            Stage::Forced(until) => now >= until,
        }
    }
}

pub(super) struct Endings {
    helper: Option<BachX11V1>,
    running: Vec<Ending>,
}

impl Endings {
    pub(super) fn new(handle: &DisplayHandle) -> Endings {
        handle.create_global::<Server, BachX11V1, ()>(VERSION, ());
        Endings {
            helper: None,
            running: Vec::new(),
        }
    }

    fn helper_of(&self, client: &Client) -> Option<&BachX11V1> {
        let helper = self.helper.as_ref()?;
        (helper.client().as_ref() == Some(client)).then_some(helper)
    }
}

impl Server {
    pub(super) fn asks_to_end(&mut self, window: WindowId) {
        let shown = self.shows(window);
        let known = self.endings.running.iter_mut();
        match known.into_iter().find(|one| one.window == window) {
            Some(one) => one.again = true,
            None => self.endings.running.push(Ending {
                window,
                stage: Stage::Asked,
                again: false,
                shown,
                process: None,
            }),
        }
    }

    pub(super) fn ends_apps_once_all_is_read(&mut self) {
        if self.endings.running.is_empty() {
            return;
        }
        let clients = self.unfinished.watched();
        let mut looked = [PollFd::from_borrowed_fd(clients, PollFlags::IN)];
        if nothing_waits(rustix::event::poll(&mut looked, Some(&Timespec::default()))) {
            self.ends_apps();
        }
    }

    pub(super) fn ends_apps(&mut self) {
        let now = self.wm_now();
        'apps: for mut one in std::mem::take(&mut self.endings.running) {
            let surface = self.surface_of(one.window);
            let owned = surface.and_then(|surface| Some((surface.client()?, surface)));
            let Some((client, surface)) = owned else {
                continue;
            };
            let shown = self.shows(one.window);
            if one.shown && !shown {
                continue;
            }
            one.shown |= shown;
            let x11 = from_x11(&client);
            while one.is_due(now) {
                let next = if x11 {
                    self.ends_x11(&one, &client, &surface, now)
                } else {
                    self.ends_process(&mut one, &client, now)
                };
                let Some(stage) = next else {
                    continue 'apps;
                };
                one.stage = stage;
            }
            self.endings.running.push(one);
        }
    }

    fn shows(&self, window: WindowId) -> bool {
        let known = self.shell.windows.get(window);
        known.is_some_and(|window| window.size.is_some())
    }

    fn ends_process(&mut self, one: &mut Ending, client: &Client, now: Time) -> Option<Stage> {
        match one.stage {
            Stage::Asked => {
                let guest = client.get_data::<Guest>();
                let opener = guest.and_then(|guest| guest.opener.as_ref());
                let Some(process) = opener.and_then(Opener::runs) else {
                    self.say(
                        "an app is to end, but its process is gone or not known; its connection is cut"
                            .to_string(),
                    );
                    self.let_go(&client.id());
                    return None;
                };
                self.say(format!(
                    "an app is to end; process {} is told so",
                    process.process()
                ));
                process.is_to_end();
                one.process = Some(process);
                Some(Stage::Told(after(now, TO_END_MS)))
            }
            Stage::Told(_) => {
                if let Some(process) = &one.process {
                    self.say(format!(
                        "process {} did not end and is killed",
                        process.process()
                    ));
                    process.is_killed();
                }
                Some(Stage::Forced(after(now, TO_GO_MS)))
            }
            Stage::Forced(_) => {
                self.say(
                    "an app that was killed still has its window; its connection is cut"
                        .to_string(),
                );
                self.let_go(&client.id());
                None
            }
        }
    }

    fn ends_x11(
        &mut self,
        one: &Ending,
        client: &Client,
        surface: &WlSurface,
        now: Time,
    ) -> Option<Stage> {
        let (how, said, stage) = match one.stage {
            Stage::Asked => (
                How::Asked,
                "an X11 app is to end",
                Stage::Told(after(now, TO_END_MS)),
            ),
            Stage::Told(_) => (
                How::Forced,
                "an X11 app did not end and is killed",
                Stage::Forced(after(now, TO_GO_MS)),
            ),
            Stage::Forced(_) => {
                self.say("an X11 app that was killed still has its window".to_string());
                return None;
            }
        };
        let Some(helper) = self.endings.helper_of(client) else {
            self.say(
                "the program for X11 apps cannot end a single one, so the app is only asked to close its window; `cargo xtask satellite` builds one that can"
                    .to_string(),
            );
            self.asks_to_close(one.window);
            return None;
        };
        helper.end_app(surface, how);
        self.say(said.to_string());
        Some(stage)
    }
}

fn nothing_waits(looked: rustix::io::Result<usize>) -> bool {
    matches!(looked, Ok(0))
}

fn after(now: Time, ms: u64) -> Time {
    Time(now.0.saturating_add(ms))
}

impl GlobalDispatch<BachX11V1, ()> for Server {
    fn bind(
        state: &mut Server,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<BachX11V1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        state.endings.helper = Some(data_init.init(resource, ()));
    }

    fn can_view(client: Client, _data: &()) -> bool {
        from_x11(&client)
    }
}

impl Dispatch<BachX11V1, ()> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &BachX11V1,
        _request: bach_x11_v1::Request,
        _data: &(),
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }
}

#[cfg(test)]
mod tests;
