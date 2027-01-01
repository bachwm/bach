use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::{Transform, WlOutput};
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Dispatch, QueueHandle, WEnum};
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{self as frame, ExtImageCopyCaptureFrameV1};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1, Options,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{self as session, ExtImageCopyCaptureSessionV1};

use super::picture::{Picture, Turned};
use super::{Sheet, signed};

pub struct Camera {
    sources: ExtOutputImageCaptureSourceManagerV1,
    copies: ExtImageCopyCaptureManagerV1,
}

pub struct Shot {
    session: ExtImageCopyCaptureSessionV1,
    frame: Option<ExtImageCopyCaptureFrameV1>,
    size: (u32, u32),
    format: Option<Format>,
    sheet: Option<Sheet<()>>,
    turned: Turned,
    ended: Option<bool>,
}

fn turned(transform: Transform) -> Turned {
    let (quarters, flipped) = match transform {
        Transform::_90 => (3, false),
        Transform::_180 => (2, false),
        Transform::_270 => (1, false),
        Transform::Flipped => (0, true),
        Transform::Flipped90 => (3, true),
        Transform::Flipped180 => (2, true),
        Transform::Flipped270 => (1, true),
        _ => (0, false),
    };
    Turned { quarters, flipped }
}

impl Camera {
    pub fn bound<P>(globals: &GlobalList, handle: &QueueHandle<P>) -> Result<Self, BindError>
    where
        P: Dispatch<ExtOutputImageCaptureSourceManagerV1, ()>
            + Dispatch<ExtImageCopyCaptureManagerV1, ()>
            + 'static,
    {
        Ok(Self {
            sources: globals.bind(handle, 1..=1, ())?,
            copies: globals.bind(handle, 1..=1, ())?,
        })
    }

    pub fn takes<P, D>(&self, screen: D, output: &WlOutput, handle: &QueueHandle<P>) -> Shot
    where
        P: Dispatch<ExtImageCaptureSourceV1, ()>
            + Dispatch<ExtImageCopyCaptureSessionV1, D>
            + 'static,
        D: Send + Sync + 'static,
    {
        let source = self.sources.create_source(output, handle, ());
        let copies = &self.copies;
        let session = copies.create_session(&source, Options::empty(), handle, screen);
        source.destroy();
        Shot {
            session,
            frame: None,
            size: (0, 0),
            format: None,
            sheet: None,
            turned: Turned::default(),
            ended: None,
        }
    }
}

impl Shot {
    pub fn has_ended(&self) -> bool {
        self.ended.is_some()
    }

    pub fn hears<P, D>(
        &mut self,
        event: session::Event,
        screen: D,
        shm: &WlShm,
        handle: &QueueHandle<P>,
    ) where
        P: Dispatch<WlShmPool, ()>
            + Dispatch<WlBuffer, ()>
            + Dispatch<ExtImageCopyCaptureFrameV1, D>
            + 'static,
        D: Send + Sync + 'static,
    {
        match event {
            session::Event::BufferSize { width, height } => self.size = (width, height),
            session::Event::ShmFormat {
                format: WEnum::Value(format),
            } => self.can_be(format),
            session::Event::Done => self.begins(screen, shm, handle),
            session::Event::Stopped => self.ends(false),
            _ => {}
        }
    }

    pub fn hears_of_its_frame(&mut self, event: frame::Event) {
        match event {
            frame::Event::Transform {
                transform: WEnum::Value(transform),
            } => self.turned = turned(transform),
            frame::Event::Ready => self.ends(true),
            frame::Event::Failed { .. } => self.ends(false),
            _ => {}
        }
    }

    fn ends(&mut self, well: bool) {
        self.ended.get_or_insert(well);
    }

    fn can_be(&mut self, format: Format) {
        let fits = matches!(format, Format::Xrgb8888 | Format::Argb8888);
        if fits && self.format != Some(Format::Xrgb8888) {
            self.format = Some(format);
        }
    }

    fn begins<P, D>(&mut self, screen: D, shm: &WlShm, handle: &QueueHandle<P>)
    where
        P: Dispatch<WlShmPool, ()>
            + Dispatch<WlBuffer, ()>
            + Dispatch<ExtImageCopyCaptureFrameV1, D>
            + 'static,
        D: Send + Sync + 'static,
    {
        if self.frame.is_some() {
            return;
        }
        let sheet = self
            .format
            .and_then(|format| Sheet::new(self.size, format, shm, handle).ok());
        let Some(sheet) = sheet else {
            self.ends(false);
            return;
        };
        let frame = self.session.create_frame(handle, screen);
        frame.attach_buffer(sheet.buffer());
        frame.damage_buffer(0, 0, signed(self.size.0), signed(self.size.1));
        frame.capture();
        self.sheet = Some(sheet);
        self.frame = Some(frame);
    }

    pub fn picture(self) -> Option<Picture> {
        let sheet = self.sheet.as_ref().filter(|_| self.ended == Some(true))?;
        let picture = Picture::new(self.size.0, self.size.1, sheet.read().ok()?)?;
        Some(picture.upright(self.turned))
    }
}

impl Drop for Shot {
    fn drop(&mut self) {
        if let Some(frame) = &self.frame {
            frame.destroy();
        }
        self.session.destroy();
    }
}
