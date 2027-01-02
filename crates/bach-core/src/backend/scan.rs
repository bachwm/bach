use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Duration;

use bach_model::Mode;
use calloop::channel::Channel;
use smithay::backend::drm::DrmDeviceFd;
use smithay::reexports::drm::control::{
    Device as ControlDevice, Mode as DrmMode, ModeTypeFlags, connector, property,
};

use crate::adapter::{
    Answer, Connectors, Named, Properties, Reading, Request, Said, look, patient, preferred_first,
    refresh_mhz,
};
use crate::backend::tty::handle;

const ATTEMPTS: u32 = 3;
const ANSWERS_QUEUED: usize = 8;
const BETWEEN_ATTEMPTS: Duration = Duration::from_millis(100);

pub fn answers() -> (
    calloop::channel::SyncSender<Answer<DrmMode>>,
    Channel<Answer<DrmMode>>,
) {
    calloop::channel::sync_channel::<Answer<DrmMode>>(ANSWERS_QUEUED)
}

pub fn start(
    fd: DrmDeviceFd,
    card: String,
    tell: calloop::channel::SyncSender<Answer<DrmMode>>,
    retired: Arc<AtomicBool>,
) -> Result<SyncSender<Request>, String> {
    let (ask, asked) = sync_channel::<Request>(1);
    std::thread::Builder::new()
        .name("bach-scan".to_string())
        .spawn(move || serve(&fd, &card, &asked, &tell, &retired))
        .map_err(|e| format!("cannot start the thread that looks for monitors: {e}"))?;
    Ok(ask)
}

fn serve(
    fd: &DrmDeviceFd,
    card: &str,
    asked: &Receiver<Request>,
    tell: &calloop::channel::SyncSender<Answer<DrmMode>>,
    retired: &AtomicBool,
) {
    let mut named = Named::default();
    while let Ok(request) = asked.recv() {
        if retired.load(Ordering::Acquire) {
            return;
        }
        let picture = patient(
            ATTEMPTS,
            || std::thread::sleep(BETWEEN_ATTEMPTS),
            || {
                let mut sockets = Sockets {
                    fd,
                    card,
                    named: &mut named,
                };
                look(&mut sockets, request.probe_all, &request.probe)
            },
        );
        let answer = Answer {
            card: request.card,
            scan: request.scan,
            asked: request.asked,
            probed_all: request.probe_all,
            picture,
        };
        if retired.load(Ordering::Acquire) || tell.send(answer).is_err() {
            return;
        }
    }
}

struct Sockets<'a> {
    fd: &'a DrmDeviceFd,
    card: &'a str,
    named: &'a mut Named,
}

struct Told<'a>(&'a DrmDeviceFd);

impl Properties for Told<'_> {
    fn of(&self, connector: u32) -> Result<Vec<(u32, u64)>, String> {
        let handle: connector::Handle = handle(connector).ok_or("a connector without a number")?;
        let set = self
            .0
            .get_properties(handle)
            .map_err(|e| format!("cannot read what connector {connector} says: {e}"))?;
        Ok(set
            .iter()
            .map(|(property, value)| (u32::from(*property), *value))
            .collect())
    }

    fn name(&self, property: u32) -> Result<String, String> {
        let handle: property::Handle = handle(property).ok_or("a property without a number")?;
        let info = self
            .0
            .get_property(handle)
            .map_err(|e| format!("cannot read the name of property {property}: {e}"))?;
        Ok(info.name().to_string_lossy().into_owned())
    }

    fn blob(&self, blob: u64) -> Result<Vec<u8>, String> {
        self.0
            .get_property_blob(blob)
            .map_err(|e| format!("cannot read what a monitor says about itself: {e}"))
    }
}

impl Connectors<DrmMode> for Sockets<'_> {
    fn card(&self) -> String {
        self.card.to_string()
    }

    fn list(&self) -> Result<(Vec<u32>, Vec<u32>), String> {
        let resources = self
            .fd
            .resource_handles()
            .map_err(|e| format!("cannot list the display hardware: {e}"))?;
        Ok((
            resources.crtcs().iter().copied().map(u32::from).collect(),
            resources
                .connectors()
                .iter()
                .copied()
                .map(u32::from)
                .collect(),
        ))
    }

    fn read(&mut self, connector: u32, probe: bool) -> Result<Reading<DrmMode>, String> {
        let handle: connector::Handle = handle(connector).ok_or("a connector without a number")?;
        let info = self
            .fd
            .get_connector(handle, probe)
            .map_err(|e| format!("cannot read connector {connector}: {e}"))?;
        let resources = self
            .fd
            .resource_handles()
            .map_err(|e| format!("cannot list the display hardware: {e}"))?;
        let mut crtcs = Vec::new();
        for encoder in info.encoders() {
            let encoder = self
                .fd
                .get_encoder(*encoder)
                .map_err(|e| format!("cannot read an encoder of connector {connector}: {e}"))?;
            crtcs.extend(
                resources
                    .filter_crtcs(encoder.possible_crtcs())
                    .into_iter()
                    .map(u32::from),
            );
        }
        crtcs.sort_unstable();
        crtcs.dedup();
        Ok(Reading {
            connected: info.state() == connector::State::Connected,
            crtcs,
            modes: preferred_first(info.modes(), |mode| {
                mode.mode_type().contains(ModeTypeFlags::PREFERRED)
            }),
            kind: u32::from(info.interface()),
            number: info.interface_id(),
            millimetres: info.size(),
        })
    }

    fn says(&mut self, connector: u32) -> Result<Said, String> {
        self.named.read(&Told(self.fd), connector)
    }

    fn stamp(&mut self, connector: u32) -> Result<(u64, u64), String> {
        self.named.stamp(&Told(self.fd), connector)
    }
}

pub fn describe(mode: &DrmMode) -> Mode {
    let (width, height) = mode.size();
    let (_, _, htotal) = mode.hsync();
    let (_, _, vtotal) = mode.vsync();
    Mode {
        width: u32::from(width),
        height: u32::from(height),
        refresh_mhz: refresh_mhz(
            mode.clock(),
            u32::from(htotal),
            u32::from(vtotal),
            mode.vrefresh(),
        ),
    }
}
