#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub use bach_status::Chosen;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::{Format, Fourcc};
use smithay::backend::egl::display::EGLDisplayHandle;
use smithay::backend::egl::fence::EGLFence;
use smithay::backend::egl::native::EGLNativeDisplay;
use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay, ffi};
use smithay::backend::renderer::gles::{
    Capability, GlesFrame, GlesMapping, GlesRenderer, GlesTexture, ffi as gles,
};
use smithay::backend::renderer::sync::SyncPoint;
use smithay::backend::renderer::{Bind, ExportMem, ImportDma, Renderer, Texture};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm::Format as Pixels;
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};
use smithay::wayland::shm::{BufferData, with_buffer_contents};

const TOLD_AT_CREATION: &str = "EGL_EXT_create_context_robustness";
const ASKED_KHR: (&str, &CStr) = ("GL_KHR_robustness", c"glGetGraphicsResetStatusKHR");
const ASKED_EXT: (&str, &CStr) = ("GL_EXT_robustness", c"glGetGraphicsResetStatusEXT");
const GUILTY: u32 = 0x8253;
const INNOCENT: u32 = 0x8254;
const STRATEGY: u32 = 0x8256;
const LOSE_ON_RESET: u32 = 0x8252;

const PIXEL: i32 = 4;

pub const CALM: Duration = Duration::from_secs(60);
pub const PATIENCE: Duration = Duration::from_secs(1);
pub const PATIENCE_WITH_APPS: Duration = Duration::from_secs(12);
const OFFER_AGAIN: Duration = Duration::from_secs(1);
const OFFER_AGAIN_MOST: Duration = Duration::from_secs(60);
pub const EGL_LIBRARY: &str = "libEGL.so.1";
pub const NO_SYNC: &str = "its driver cannot tell when a drawing is done";
pub const AS_ASKED: &str = "as asked";
pub const ONLY_SOFTWARE: &str = "the graphics card's driver would draw with the CPU as well";
pub const UNUSABLE: &str = "GPU drawing cannot be used";
pub const UNFINISHED: &str =
    "the GPU cannot tell the screen when its drawing is done, and Bach does not wait for it";
pub const NO_NOTICE: &str =
    "its driver cannot give a drawing context that is told about a reset of the graphics card";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    None,
    CausedHere,
    CausedElsewhere,
    CauseUnknown,
}

pub fn reset(status: u32) -> Reset {
    match status {
        0 => Reset::None,
        GUILTY => Reset::CausedHere,
        INNOCENT => Reset::CausedElsewhere,
        _ => Reset::CauseUnknown,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wish {
    #[default]
    Auto,
    Cpu,
    Gpu,
}

impl Wish {
    pub fn written(word: &str) -> Option<Wish> {
        match word {
            "auto" => Some(Wish::Auto),
            "cpu" => Some(Wish::Cpu),
            "gpu" => Some(Wish::Gpu),
            _ => None,
        }
    }
}

pub fn choice(wish: Wish, found: Result<(&str, bool), &str>) -> Chosen {
    match (wish, found) {
        (Wish::Cpu, _) => Chosen::Cpu(AS_ASKED.to_string()),
        (Wish::Auto, Ok((name, true))) => Chosen::Cpu(format!("{ONLY_SOFTWARE} ({name})")),
        (_, Ok((name, _))) => Chosen::Gpu(name.to_string()),
        (_, Err(why)) => Chosen::CpuInstead(format!("{UNUSABLE}: {why}")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Anew,
    Cpu,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    last: Option<Instant>,
}

impl Recovery {
    pub fn lost(&mut self, now: Instant) -> Next {
        let next = match self.last {
            Some(last) if now.saturating_duration_since(last) < CALM => Next::Cpu,
            _ => Next::Anew,
        };
        self.last = Some(now);
        next
    }
}

pub enum Drawn {
    Fenced(OwnedFd),
    Done,
    Later,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handover {
    Flip { takes_fences: bool },
    Modeset,
}

fn done(sync: &SyncPoint) -> bool {
    sync.is_reached()
}

pub fn drawn(sync: &SyncPoint, handover: Handover) -> Drawn {
    if done(sync) {
        return Drawn::Done;
    }
    let fenced = matches!(handover, Handover::Flip { takes_fences: true });
    match fenced.then(|| sync.export()).flatten() {
        Some(fence) => Drawn::Fenced(fence),
        None => Drawn::Later,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waited {
    Done,
    Still,
    TooLong,
}

pub fn waited(sync: &SyncPoint, since: Instant, now: Instant, patience: Duration) -> Waited {
    if done(sync) {
        Waited::Done
    } else if now.saturating_duration_since(since) > patience {
        Waited::TooLong
    } else {
        Waited::Still
    }
}

#[derive(Debug, Default)]
pub struct Offered {
    made: bool,
    failures: u32,
    again: Option<Instant>,
}

impl Offered {
    pub fn is_made(&self) -> bool {
        self.made
    }

    pub fn due(&self, now: Instant) -> bool {
        self.again.is_none_or(|again| now >= again)
    }

    pub fn made(&mut self) {
        *self = Offered {
            made: true,
            ..Offered::default()
        };
    }

    pub fn failed(&mut self, now: Instant) -> bool {
        let pause = OFFER_AGAIN
            .saturating_mul(1 << self.failures.min(10))
            .min(OFFER_AGAIN_MOST);
        let first = self.failures == 0;
        self.made = false;
        self.failures = self.failures.saturating_add(1);
        self.again = Some(now + pause);
        first
    }
}

#[derive(Clone)]
pub struct Lent {
    drawing: SyncPoint,
    since: Instant,
}

impl Lent {
    pub fn new(drawing: SyncPoint, since: Instant) -> Lent {
        Lent { drawing, since }
    }

    pub fn follow(
        latest: &mut Option<Lent>,
        read_an_app: bool,
        drawing: &SyncPoint,
        now: Instant,
    ) -> Option<Lent> {
        let own = Lent::new(drawing.clone(), now);
        if read_an_app {
            *latest = Some(own.clone());
        } else if !latest.as_ref().is_some_and(|lent| lent.holds(now)) {
            *latest = None;
        }
        latest.is_some().then_some(own)
    }

    pub fn holds(&self, now: Instant) -> bool {
        waited(&self.drawing, self.since, now, PATIENCE_WITH_APPS) == Waited::Still
    }
}

pub fn fence(display: &EGLDisplay) -> Option<EGLFence> {
    EGLFence::create(display).ok()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Unpainted {
    Failed(String),
    NoFence,
}

pub fn painted<T>(
    renderer: &mut GlesRenderer,
    buffer: &mut T,
    size: Size<i32, Physical>,
    paint: impl FnOnce(&mut GlesFrame<'_, '_>) -> Result<(), String>,
    fence: impl FnOnce(&EGLDisplay) -> Option<EGLFence>,
) -> Result<SyncPoint, Unpainted>
where
    GlesRenderer: Bind<T>,
{
    begun(renderer, buffer, size, paint, fence).map(SyncPoint::from)
}

pub fn painted_ahead<T>(
    renderer: &mut GlesRenderer,
    buffer: &mut T,
    size: Size<i32, Physical>,
    paint: impl FnOnce(&mut GlesFrame<'_, '_>) -> Result<(), String>,
) -> Result<(), String>
where
    GlesRenderer: Bind<T>,
{
    begun(renderer, buffer, size, paint, |_| Some(())).map_err(|unpainted| match unpainted {
        Unpainted::Failed(why) => why,
        Unpainted::NoFence => NO_SYNC.to_string(),
    })
}

fn begun<T, F>(
    renderer: &mut GlesRenderer,
    buffer: &mut T,
    size: Size<i32, Physical>,
    paint: impl FnOnce(&mut GlesFrame<'_, '_>) -> Result<(), String>,
    fence: impl FnOnce(&EGLDisplay) -> Option<F>,
) -> Result<F, Unpainted>
where
    GlesRenderer: Bind<T>,
{
    let display = renderer.egl_context().display().clone();
    let mut target = renderer
        .bind(buffer)
        .map_err(|e| Unpainted::Failed(format!("cannot bind a buffer: {e}")))?;
    let mut frame = renderer
        .render(&mut target, size, Transform::Normal)
        .map_err(|e| Unpainted::Failed(format!("cannot start a frame: {e}")))?;
    if let Err(why) = paint(&mut frame) {
        std::mem::forget(frame);
        return Err(Unpainted::Failed(why));
    }
    let Some(fence) = fence(&display) else {
        std::mem::forget(frame);
        return Err(Unpainted::NoFence);
    };
    let flushed = frame.with_context(|gl| unsafe {
        gl.Disable(gles::SCISSOR_TEST);
        gl.Disable(gles::BLEND);
        gl.Flush();
    });
    std::mem::forget(frame);
    drop(target);
    flushed.map_err(|e| Unpainted::Failed(format!("cannot end a frame: {e}")))?;
    renderer
        .cleanup_texture_cache()
        .map_err(|e| Unpainted::Failed(format!("cannot tidy up after a frame: {e}")))?;
    Ok(fence)
}

pub fn loaded_in_part(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
    picture: &WlBuffer,
    parts: &[Rectangle<i32, Buffer>],
) -> bool {
    let room = Rectangle::from_size(texture.size());
    let fits = |data: &BufferData, bytes: usize| {
        let known = matches!(data.format, Pixels::Argb8888 | Pixels::Xrgb8888);
        let whole = data.stride % PIXEL == 0 && data.stride / PIXEL >= data.width;
        let last = i64::from(data.offset) + i64::from(data.stride) * i64::from(data.height);
        let inside = data.offset >= 0 && usize::try_from(last).is_ok_and(|last| last <= bytes);
        let same = room.size == Size::from((data.width, data.height));
        known && whole && inside && same && parts.iter().all(|part| room.contains_rect(*part))
    };
    let loaded = with_buffer_contents(picture, |pixels, bytes, data| {
        if !fits(&data, bytes) {
            return false;
        }
        let Ok(offset) = usize::try_from(data.offset) else {
            return false;
        };
        let name = texture.tex_id();
        let loaded = renderer.with_context(|gl| unsafe {
            gl.GetError();
            gl.BindTexture(gles::TEXTURE_2D, name);
            gl.PixelStorei(gles::UNPACK_ROW_LENGTH, data.stride / PIXEL);
            for part in parts {
                gl.PixelStorei(gles::UNPACK_SKIP_PIXELS, part.loc.x);
                gl.PixelStorei(gles::UNPACK_SKIP_ROWS, part.loc.y);
                gl.TexSubImage2D(
                    gles::TEXTURE_2D,
                    0,
                    part.loc.x,
                    part.loc.y,
                    part.size.w,
                    part.size.h,
                    gles::BGRA_EXT,
                    gles::UNSIGNED_BYTE,
                    pixels.add(offset).cast(),
                );
            }
            gl.PixelStorei(gles::UNPACK_SKIP_PIXELS, 0);
            gl.PixelStorei(gles::UNPACK_SKIP_ROWS, 0);
            gl.PixelStorei(gles::UNPACK_ROW_LENGTH, 0);
            gl.BindTexture(gles::TEXTURE_2D, 0);
            gl.GetError() == gles::NO_ERROR
        });
        loaded.unwrap_or(false)
    });
    loaded.unwrap_or(false)
}

#[cfg(test)]
pub fn loses_its_room(renderer: &mut GlesRenderer, texture: &GlesTexture) {
    let name = texture.tex_id();
    let (format, kind) = (gles::RGBA, gles::UNSIGNED_BYTE);
    let done = renderer.with_context(|gl| unsafe {
        gl.BindTexture(gles::TEXTURE_2D, name);
        let nothing = std::ptr::null();
        let inside = i32::try_from(format).unwrap();
        gl.TexImage2D(gles::TEXTURE_2D, 0, inside, 1, 1, 0, format, kind, nothing);
        gl.BindTexture(gles::TEXTURE_2D, 0);
    });
    assert!(done.is_ok());
}

pub fn copy_asked<T>(
    renderer: &mut GlesRenderer,
    buffer: &mut T,
    size: Size<i32, Buffer>,
    code: Fourcc,
) -> Result<GlesMapping, String>
where
    GlesRenderer: Bind<T>,
{
    let target = renderer
        .bind(buffer)
        .map_err(|e| format!("cannot read its last picture: {e}"))?;
    renderer
        .copy_framebuffer(&target, Rectangle::from_size(size), code)
        .map_err(|e| format!("cannot copy its last picture: {e}"))
}

pub fn asked_until(
    renderer: &mut GlesRenderer,
    fence: impl FnOnce(&EGLDisplay) -> Option<EGLFence>,
) -> Result<SyncPoint, Unpainted> {
    let display = renderer.egl_context().display().clone();
    let fence = renderer
        .with_context(|gl| {
            let fence = fence(&display);
            unsafe {
                gl.Flush();
            }
            fence
        })
        .map_err(|e| Unpainted::Failed(format!("cannot reach the GPU drawing: {e}")))?;
    fence.map(SyncPoint::from).ok_or(Unpainted::NoFence)
}

pub fn tells_when_read(renderer: &mut GlesRenderer) -> bool {
    asked_until(renderer, fence).is_ok_and(|done| done.export().is_some())
}

pub fn read(renderer: &mut GlesRenderer) -> Drawn {
    let handover = Handover::Flip { takes_fences: true };
    asked_until(renderer, fence).map_or(Drawn::Later, |done| drawn(&done, handover))
}

pub struct Copies {
    pictures: Vec<(u64, GlesMapping)>,
    done: SyncPoint,
    since: Instant,
}

impl Copies {
    pub fn new(pictures: Vec<(u64, GlesMapping)>, done: SyncPoint, since: Instant) -> Self {
        Self {
            pictures,
            done,
            since,
        }
    }

    pub fn waited(&self, now: Instant) -> Waited {
        if now.saturating_duration_since(self.since) > PATIENCE {
            Waited::TooLong
        } else if done(&self.done) {
            Waited::Done
        } else {
            Waited::Still
        }
    }

    pub fn written(self, renderer: &mut GlesRenderer, file: &std::fs::File) -> Result<(), String> {
        use std::os::unix::fs::FileExt;
        if !done(&self.done) {
            return Err("the GPU has not finished copying the pictures".to_string());
        }
        for (at, picture) in &self.pictures {
            let pixels = renderer
                .map_texture(picture)
                .map_err(|e| format!("cannot read the copy of a picture: {e}"))?;
            file.write_all_at(pixels, *at)
                .map_err(|e| format!("no room for a picture: {e}"))?;
        }
        Ok(())
    }
}

pub fn loads(library: &str) -> Result<libloading::Library, String> {
    unsafe { libloading::Library::new(library) }
        .map_err(|e| format!("the drawing library {library} cannot be loaded: {e}"))
}

pub fn asked_by<'a>(extensions: &str) -> Option<&'a CStr> {
    [ASKED_KHR, ASKED_EXT]
        .into_iter()
        .find(|(extension, _)| extensions.split(' ').any(|name| name == *extension))
        .map(|(_, function)| function)
}

struct Context {
    display: Arc<EGLDisplayHandle>,
    raw: ffi::egl::types::EGLContext,
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            ffi::egl::MakeCurrent(
                self.display.handle,
                ffi::egl::NO_SURFACE,
                ffi::egl::NO_SURFACE,
                ffi::egl::NO_CONTEXT,
            );
            ffi::egl::DestroyContext(self.display.handle, self.raw);
        }
    }
}

pub struct Drawing {
    renderer: GlesRenderer,
    ask: extern "system" fn() -> u32,
    name: String,
    software: bool,
    plain: Option<String>,
    _context: Context,
    display: EGLDisplay,
}

impl Drawing {
    pub fn on<N>(native: N) -> Result<Drawing, String>
    where
        N: EGLNativeDisplay + 'static,
    {
        Drawing::with(native, crate::wayland::rounds_corners)
    }

    pub(crate) fn with<N>(
        native: N,
        shaders: impl FnOnce(&mut GlesRenderer) -> Result<(), String>,
    ) -> Result<Drawing, String>
    where
        N: EGLNativeDisplay + 'static,
    {
        let library = loads(EGL_LIBRARY)?;
        let display = unsafe { EGLDisplay::new(native) }
            .map_err(|e| format!("cannot reach the graphics card's drawing library: {e}"));
        drop(library);
        let display = display?;
        if !display
            .extensions()
            .iter()
            .any(|name| name == TOLD_AT_CREATION)
        {
            return Err(NO_NOTICE.to_string());
        }
        let handle = display.get_display_handle();
        let config = config(&handle)?;
        let context = context(handle, config)?;
        let wrapped = unsafe {
            EGLContext::from_raw(
                context.display.handle,
                config.cast::<c_void>(),
                context.raw.cast::<c_void>(),
            )
        }
        .map_err(|e| format!("cannot use the drawing context: {e}"))?;
        let mut renderer = unsafe { GlesRenderer::new(wrapped) }
            .map_err(|e| format!("cannot start the GPU renderer: {e}"))?;
        let told = renderer
            .with_context(|gl| unsafe {
                let mut strategy = 0;
                gl.GetIntegerv(STRATEGY, &mut strategy);
                (
                    u32::try_from(strategy).ok(),
                    text(gl.GetString(gles::RENDERER)),
                    text(gl.GetString(gles::EXTENSIONS)),
                    fence(&display).is_some(),
                )
            })
            .map_err(|e| format!("cannot ask the GPU renderer about itself: {e}"));
        let (strategy, name, extensions, fences) = match told {
            Ok(told) => told,
            Err(error) => {
                drop(renderer);
                return Err(error);
            }
        };
        let ask = (strategy == Some(LOSE_ON_RESET))
            .then(|| asked_by(&extensions))
            .flatten()
            .and_then(function);
        let Some(ask) = ask else {
            drop(renderer);
            return Err(NO_NOTICE.to_string());
        };
        if !fences || !renderer.capabilities().contains(&Capability::ExportFence) {
            drop(renderer);
            return Err(NO_SYNC.to_string());
        }
        let software =
            EGLDevice::device_for_display(&display).is_ok_and(|device| device.is_software());
        let plain = shaders(&mut renderer).err();
        Ok(Drawing {
            renderer,
            ask,
            name,
            software,
            plain,
            _context: context,
            display,
        })
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        &mut self.renderer
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn plain(&self) -> Option<&str> {
        self.plain.as_deref()
    }

    pub fn formats(&self) -> FormatSet {
        self.renderer.egl_context().dmabuf_render_formats().clone()
    }

    #[cfg(test)]
    pub fn has_texture(&mut self, name: u32) -> bool {
        self.renderer
            .with_context(|gl| unsafe { gl.IsTexture(name) } == gles::TRUE)
            .unwrap()
    }

    pub fn readable(&self) -> Vec<Format> {
        self.renderer.dmabuf_formats().iter().copied().collect()
    }

    pub fn device(&self) -> Option<u64> {
        let device = EGLDevice::device_for_display(&self.display).ok()?;
        Some(device.try_get_render_node().ok()??.dev_id())
    }

    pub fn software(&self) -> bool {
        self.software
    }

    pub fn reset(&mut self) -> Result<Reset, String> {
        let ask = self.ask;
        self.renderer
            .with_context(|_| reset(ask()))
            .map_err(|e| format!("the drawing context cannot be used: {e}"))
    }
}

fn config(display: &EGLDisplayHandle) -> Result<ffi::egl::types::EGLConfig, String> {
    let wanted = [
        ffi::egl::SURFACE_TYPE as ffi::egl::types::EGLint,
        0,
        ffi::egl::RENDERABLE_TYPE as ffi::egl::types::EGLint,
        ffi::egl::OPENGL_ES2_BIT as ffi::egl::types::EGLint,
        ffi::egl::NONE as ffi::egl::types::EGLint,
    ];
    let mut config: ffi::egl::types::EGLConfig = std::ptr::null();
    let mut found = 0;
    let chosen = unsafe {
        ffi::egl::ChooseConfig(display.handle, wanted.as_ptr(), &mut config, 1, &mut found)
    };
    if chosen == ffi::egl::TRUE && found > 0 && !config.is_null() {
        Ok(config)
    } else {
        Err("the graphics card's drawing library offers no way to draw with OpenGL ES".to_string())
    }
}

fn context(
    display: Arc<EGLDisplayHandle>,
    config: ffi::egl::types::EGLConfig,
) -> Result<Context, String> {
    let wanted = [
        ffi::egl::CONTEXT_CLIENT_VERSION as ffi::egl::types::EGLint,
        2,
        ffi::egl::CONTEXT_OPENGL_RESET_NOTIFICATION_STRATEGY_EXT as ffi::egl::types::EGLint,
        ffi::egl::LOSE_CONTEXT_ON_RESET_EXT as ffi::egl::types::EGLint,
        ffi::egl::NONE as ffi::egl::types::EGLint,
    ];
    let raw = unsafe {
        ffi::egl::CreateContext(
            display.handle,
            config,
            ffi::egl::NO_CONTEXT,
            wanted.as_ptr(),
        )
    };
    if raw.is_null() {
        let code = unsafe { ffi::egl::GetError() };
        Err(format!(
            "the graphics card's drawing library gave no drawing context (EGL error {code:#x})"
        ))
    } else {
        Ok(Context { display, raw })
    }
}

fn function(name: &CStr) -> Option<extern "system" fn() -> u32> {
    let found = unsafe { ffi::egl::GetProcAddress(name.as_ptr()) } as *const c_void;
    if found.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute::<*const c_void, extern "system" fn() -> u32>(found) })
    }
}

unsafe fn text(told: *const u8) -> String {
    if told.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(told.cast()) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(test)]
static SHARED: std::sync::OnceLock<Arc<EGLDisplayHandle>> = std::sync::OnceLock::new();

#[cfg(test)]
pub(crate) fn on_software_with(
    shaders: impl FnOnce(&mut GlesRenderer) -> Result<(), String>,
) -> Drawing {
    let device = || {
        EGLDevice::enumerate()
            .expect("this test needs Mesa's EGL (libegl1, libegl-mesa0, libgles2)")
            .find(EGLDevice::is_software)
            .expect("this test needs Mesa's software renderer")
    };
    let made = "a drawing context on Mesa's software renderer";
    SHARED.get_or_init(|| {
        let first = Drawing::with(device(), |_| Ok(())).expect(made);
        first.display.get_display_handle()
    });
    Drawing::with(device(), shaders).expect(made)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::backend::{Ground, Shown, paint};
    use bach_model::Turn;
    use smithay::backend::allocator::Fourcc;
    use smithay::backend::renderer::gles::GlesTexture;
    use smithay::backend::renderer::pixman::PixmanRenderer;
    use smithay::backend::renderer::sync::{Fence, Interrupted};
    use smithay::backend::renderer::{Bind, ExportMem, Frame, Offscreen, Renderer};
    use smithay::reexports::pixman::Image;
    use smithay::utils::{Rectangle, Size, Transform};

    const WIDTH: i32 = 640;
    const HEIGHT: i32 = 360;

    #[test]
    fn the_wish_is_one_of_three_words() {
        assert_eq!(Wish::written("auto"), Some(Wish::Auto));
        assert_eq!(Wish::written("cpu"), Some(Wish::Cpu));
        assert_eq!(Wish::written("gpu"), Some(Wish::Gpu));
        assert_eq!(Wish::written("GPU"), None);
        assert_eq!(Wish::written(""), None);
        assert_eq!(Wish::default(), Wish::Auto);
    }

    #[test]
    fn bach_draws_with_the_gpu_unless_it_is_software_or_cannot_be_used() {
        let real = Ok(("Mesa Intel", false));
        let software = Ok(("llvmpipe", true));
        let broken = Err("no notice");
        assert_eq!(
            choice(Wish::Auto, real),
            Chosen::Gpu("Mesa Intel".to_string())
        );
        assert_eq!(
            choice(Wish::Auto, software),
            Chosen::Cpu(format!("{ONLY_SOFTWARE} (llvmpipe)"))
        );
        assert_eq!(
            choice(Wish::Gpu, software),
            Chosen::Gpu("llvmpipe".to_string())
        );
        for found in [real, software, broken] {
            assert_eq!(choice(Wish::Cpu, found), Chosen::Cpu(AS_ASKED.to_string()));
        }
        for wish in [Wish::Auto, Wish::Gpu] {
            assert_eq!(
                choice(wish, broken),
                Chosen::CpuInstead(format!("{UNUSABLE}: no notice"))
            );
        }
        assert_eq!(
            Chosen::Gpu("Mesa Intel".to_string()).said(),
            "the GPU (Mesa Intel)"
        );
        assert_eq!(choice(Wish::Cpu, real).said(), "the CPU; as asked");
        assert!(
            choice(Wish::Gpu, broken)
                .said()
                .starts_with("the CPU; degraded: ")
        );
        assert!(!choice(Wish::Auto, software).said().contains("degraded"));
    }

    #[test]
    fn a_restart_is_recovered_once_and_a_second_one_soon_after_ends_gpu_drawing() {
        let start = Instant::now();
        let mut recovery = Recovery::default();
        assert_eq!(recovery.lost(start), Next::Anew);
        assert_eq!(recovery.lost(start + CALM), Next::Anew);
        assert_eq!(
            recovery.lost(start + CALM + CALM - Duration::from_millis(1)),
            Next::Cpu
        );
        let mut calm = Recovery::default();
        assert_eq!(calm.lost(start), Next::Anew);
        assert_eq!(calm.lost(start + 10 * CALM), Next::Anew);
    }

    const HANDOVERS: [Handover; 3] = [
        Handover::Flip { takes_fences: true },
        Handover::Flip {
            takes_fences: false,
        },
        Handover::Modeset,
    ];

    #[test]
    fn a_frame_that_is_done_needs_no_fence() {
        for handover in HANDOVERS {
            assert!(matches!(
                drawn(&SyncPoint::signaled(), handover),
                Drawn::Done
            ));
        }
    }

    #[derive(Debug)]
    struct Busy {
        exportable: bool,
    }

    impl Fence for Busy {
        fn is_signaled(&self) -> bool {
            false
        }

        fn wait(&self) -> Result<(), Interrupted> {
            panic!("Bach must never wait for a frame");
        }

        fn is_exportable(&self) -> bool {
            self.exportable
        }

        fn export(&self) -> Option<OwnedFd> {
            self.exportable
                .then(|| std::fs::File::open("/dev/null").unwrap().into())
        }
    }

    #[derive(Debug)]
    struct Until(Arc<AtomicBool>);

    impl Fence for Until {
        fn is_signaled(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }

        fn wait(&self) -> Result<(), Interrupted> {
            panic!("a frame that is still being drawn was waited for")
        }

        fn is_exportable(&self) -> bool {
            false
        }

        fn export(&self) -> Option<OwnedFd> {
            None
        }
    }

    fn until(done: &Arc<AtomicBool>) -> SyncPoint {
        SyncPoint::from(Until(Arc::clone(done)))
    }

    fn busy(exportable: bool) -> SyncPoint {
        SyncPoint::from(Busy { exportable })
    }

    #[test]
    fn a_frame_still_being_drawn_goes_into_a_page_flip_with_its_fence_or_is_kept_for_later() {
        let with = Handover::Flip { takes_fences: true };
        let without = Handover::Flip {
            takes_fences: false,
        };
        assert!(matches!(drawn(&busy(true), with), Drawn::Fenced(_)));
        assert!(matches!(drawn(&busy(true), without), Drawn::Later));
        assert!(matches!(drawn(&busy(false), with), Drawn::Later));
        assert!(matches!(drawn(&busy(false), without), Drawn::Later));
    }

    #[test]
    fn a_frame_that_comes_with_a_change_of_mode_never_takes_a_fence() {
        for exportable in [true, false] {
            assert!(matches!(
                drawn(&busy(exportable), Handover::Modeset),
                Drawn::Later
            ));
        }
    }

    #[test]
    fn a_frame_kept_for_later_is_looked_at_and_never_waited_for() {
        let since = Instant::now();
        let kept = busy(false);
        assert_eq!(waited(&kept, since, since, PATIENCE), Waited::Still);
        assert_eq!(
            waited(&kept, since, since + PATIENCE, PATIENCE),
            Waited::Still
        );
        assert_eq!(
            waited(
                &kept,
                since,
                since + PATIENCE + Duration::from_millis(1),
                PATIENCE
            ),
            Waited::TooLong
        );
        assert_eq!(
            waited(
                &SyncPoint::signaled(),
                since,
                since + 10 * PATIENCE,
                PATIENCE
            ),
            Waited::Done
        );
        assert!(PATIENCE <= Duration::from_secs(1));
    }

    #[test]
    fn a_frame_with_pictures_of_the_card_may_wait_longer_than_the_kernel_lets_an_app_draw() {
        const KERNEL: Duration = Duration::from_secs(10);
        let since = Instant::now();
        let stuck = Lent::new(busy(true), since);
        assert!(stuck.holds(since + KERNEL));
        assert!(!stuck.holds(since + PATIENCE_WITH_APPS + Duration::from_millis(1)));
        let done = Lent::new(SyncPoint::signaled(), since);
        assert!(!done.holds(since));
    }

    #[test]
    fn a_frame_drawn_behind_one_that_waits_for_an_app_may_wait_as_long() {
        let now = Instant::now();
        let mut latest = None;
        assert!(Lent::follow(&mut latest, false, &busy(true), now).is_none());
        assert!(latest.is_none());
        assert!(Lent::follow(&mut latest, true, &busy(true), now).is_some());
        let second = now + Duration::from_secs(5);
        let behind = Lent::follow(&mut latest, false, &busy(true), second);
        assert!(behind.is_some_and(|lent| lent.holds(second + PATIENCE_WITH_APPS)));
        let too_late = now + PATIENCE_WITH_APPS + Duration::from_millis(1);
        assert!(Lent::follow(&mut latest, false, &busy(true), too_late).is_none());
    }

    #[test]
    fn the_longer_wait_ends_with_the_frame_that_read_an_app() {
        let now = Instant::now();
        let done = Arc::new(AtomicBool::new(false));
        let mut latest = None;
        let first = Lent::follow(&mut latest, true, &until(&done), now);
        assert!(first.is_some_and(|lent| lent.holds(now)));
        let second = Lent::follow(&mut latest, false, &busy(true), now);
        assert!(second.is_some_and(|lent| lent.holds(now)));
        done.store(true, Ordering::Relaxed);
        assert!(Lent::follow(&mut latest, false, &busy(true), now).is_none());
        assert!(latest.is_none());
    }

    #[test]
    fn an_offer_that_failed_is_made_again_after_a_pause_that_grows() {
        let start = Instant::now();
        let mut offered = Offered::default();
        assert!(offered.due(start) && !offered.is_made());
        assert!(offered.failed(start), "the first failure is said");
        assert!(!offered.due(start));
        assert!(offered.due(start + OFFER_AGAIN));
        let second = start + OFFER_AGAIN;
        assert!(!offered.failed(second), "the next one is not");
        assert!(!offered.due(second + OFFER_AGAIN));
        assert!(offered.due(second + OFFER_AGAIN * 2));
        let mut now = second;
        for _ in 0..40 {
            now += OFFER_AGAIN_MOST;
            assert!(offered.due(now));
            offered.failed(now);
        }
        offered.made();
        assert!(offered.is_made() && offered.due(now));
        assert!(
            offered.failed(now),
            "after a success a failure is said again"
        );
        assert!(offered.due(now + OFFER_AGAIN));
    }

    fn drawn_on(gpu: &mut Drawing, frames: u64, fenced: bool) -> Result<SyncPoint, Unpainted> {
        let renderer = gpu.renderer();
        let mut texture: GlesTexture = renderer
            .create_buffer(Fourcc::Abgr8888, Size::from((WIDTH, HEIGHT)))
            .expect("a texture");
        let size = Size::from((WIDTH, HEIGHT));
        painted(
            renderer,
            &mut texture,
            size,
            |frame| paint(frame, frames, shown(), size),
            |display| fenced.then(|| fence(display)).flatten(),
        )
    }

    #[test]
    fn a_frame_of_the_software_driver_is_done_a_moment_later_without_anyone_waiting_for_it() {
        let mut gpu = on_software();
        assert!(gpu.software());
        assert!(
            gpu.renderer()
                .capabilities()
                .contains(&Capability::ExportFence)
        );
        for frames in 0..16 {
            let sync = drawn_on(&mut gpu, frames, true).expect("a frame");
            let since = Instant::now();
            loop {
                match waited(&sync, since, Instant::now(), PATIENCE) {
                    Waited::Done => break,
                    Waited::Still => std::thread::sleep(Duration::from_millis(1)),
                    Waited::TooLong => panic!("frame {frames} was not done within {PATIENCE:?}"),
                }
            }
        }
    }

    #[test]
    fn a_frame_bach_ends_itself_holds_the_picture_a_frame_smithay_ends_holds() {
        let mut gpu = on_software();
        for frames in [0, 7, 90] {
            let renderer = gpu.renderer();
            let mut texture: GlesTexture = renderer
                .create_buffer(Fourcc::Abgr8888, Size::from((WIDTH, HEIGHT)))
                .expect("a texture");
            let size = Size::from((WIDTH, HEIGHT));
            let sync = painted(
                renderer,
                &mut texture,
                size,
                |frame| paint(frame, frames, shown(), size),
                fence,
            )
            .expect("a frame");
            let since = Instant::now();
            while waited(&sync, since, Instant::now(), PATIENCE) != Waited::Done {
                assert!(since.elapsed() < PATIENCE, "frame {frames} was not done");
                std::thread::sleep(Duration::from_millis(1));
            }
            let target = renderer.bind(&mut texture).expect("bound");
            let mapping = renderer
                .copy_framebuffer(
                    &target,
                    Rectangle::from_size(Size::from((WIDTH, HEIGHT))),
                    Fourcc::Abgr8888,
                )
                .expect("copied");
            let bytes = renderer.map_texture(&mapping).expect("mapped").to_vec();
            assert_eq!(rows(&bytes), by_the_gpu(&mut gpu, frames), "frame {frames}");
        }
    }

    #[test]
    fn a_copy_of_a_picture_is_looked_at_until_the_gpu_is_done_and_never_read_before() {
        use std::io::Read;
        let mut gpu = on_software();
        let size = Size::from((WIDTH, HEIGHT));
        let bytes = (WIDTH * HEIGHT * 4) as u64;
        let mut textures = Vec::new();
        for frames in [7, 90] {
            let renderer = gpu.renderer();
            let mut texture: GlesTexture = renderer
                .create_buffer(Fourcc::Abgr8888, size)
                .expect("a texture");
            let sync = painted(
                renderer,
                &mut texture,
                Size::from((WIDTH, HEIGHT)),
                |frame| paint(frame, frames, shown(), Size::from((WIDTH, HEIGHT))),
                fence,
            )
            .expect("a frame");
            let since = Instant::now();
            while waited(&sync, since, Instant::now(), PATIENCE) != Waited::Done {
                assert!(since.elapsed() < PATIENCE, "frame {frames} was not done");
                std::thread::sleep(Duration::from_millis(1));
            }
            textures.push(texture);
        }
        let asked = |gpu: &mut Drawing, textures: &mut [GlesTexture]| -> Vec<(u64, GlesMapping)> {
            textures
                .iter_mut()
                .zip([bytes, 0])
                .map(|(texture, at)| {
                    (
                        at,
                        copy_asked(gpu.renderer(), texture, size, Fourcc::Abgr8888).expect("asked"),
                    )
                })
                .collect()
        };

        let since = Instant::now();
        let stuck = Copies::new(asked(&mut gpu, &mut textures), busy(false), since);
        assert_eq!(stuck.waited(since), Waited::Still);
        assert_eq!(stuck.waited(since + PATIENCE), Waited::Still);
        assert_eq!(
            stuck.waited(since + PATIENCE + Duration::from_millis(1)),
            Waited::TooLong
        );
        let file = tempfile();
        assert!(stuck.written(gpu.renderer(), &file).is_err());
        assert_eq!(file.metadata().expect("its size").len(), 0);

        let pictures = asked(&mut gpu, &mut textures);
        let done = asked_until(gpu.renderer(), fence).expect("a fence");
        let copies = Copies::new(pictures, done, Instant::now());
        let since = Instant::now();
        while copies.waited(Instant::now()) != Waited::Done {
            assert!(since.elapsed() < PATIENCE, "the copies were not done");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            copies.waited(Instant::now() + PATIENCE + Duration::from_millis(1)),
            Waited::TooLong,
            "copies that are done are still too late after the wait"
        );
        copies.written(gpu.renderer(), &file).expect("written");
        let mut read = Vec::new();
        (&file).read_to_end(&mut read).expect("read");
        assert_eq!(read.len() as u64, 2 * bytes);
        let (second, first) = read.split_at(bytes as usize);
        assert_eq!(rows(first), by_the_gpu(&mut gpu, 7));
        assert_eq!(rows(second), by_the_gpu(&mut gpu, 90));
        assert!(matches!(
            asked_until(gpu.renderer(), |_| None),
            Err(Unpainted::NoFence)
        ));
    }

    fn tempfile() -> std::fs::File {
        std::fs::File::from(
            rustix::fs::memfd_create("bach-test-copies", rustix::fs::MemfdFlags::CLOEXEC)
                .expect("a file in memory"),
        )
    }

    #[test]
    fn a_frame_that_cannot_get_a_fence_is_left_unfinished_and_the_drawing_can_go_on() {
        let mut gpu = on_software();
        let before = by_the_gpu(&mut gpu, 7);
        assert_eq!(
            drawn_on(&mut gpu, 8, false).unwrap_err(),
            Unpainted::NoFence
        );
        assert_eq!(by_the_gpu(&mut gpu, 7), before);
        assert_eq!(gpu.reset(), Ok(Reset::None));
    }

    #[test]
    fn a_picture_painted_ahead_that_fails_is_left_unfinished_and_the_drawing_can_go_on() {
        let mut gpu = on_software();
        let before = by_the_gpu(&mut gpu, 7);
        let mut copy: GlesTexture = gpu
            .renderer()
            .create_buffer(Fourcc::Abgr8888, Size::from((8, 8)))
            .unwrap();
        let failed = painted_ahead(gpu.renderer(), &mut copy, Size::from((8, 8)), |_| {
            Err("the paint ran out".to_string())
        });
        assert_eq!(failed, Err("the paint ran out".to_string()));
        assert_eq!(
            painted_ahead(gpu.renderer(), &mut copy, Size::from((8, 8)), |_| Ok(())),
            Ok(())
        );
        assert_eq!(by_the_gpu(&mut gpu, 7), before);
        assert_eq!(gpu.reset(), Ok(Reset::None));
    }

    #[test]
    fn a_drawing_library_that_is_not_there_is_an_answer_and_not_the_end_of_bach() {
        assert!(loads(EGL_LIBRARY).is_ok());
        let missing = loads("libbach-has-no-such-library.so.1").unwrap_err();
        assert!(
            missing.starts_with(
                "the drawing library libbach-has-no-such-library.so.1 cannot be loaded: "
            ),
            "{missing}"
        );
        let chosen = choice(Wish::Auto, Err(&missing));
        assert!(chosen.said().starts_with("the CPU; degraded: "));
    }

    fn on_software() -> Drawing {
        on_software_with(crate::wayland::rounds_corners)
    }

    #[test]
    fn the_display_the_tests_share_stays_open_between_them() {
        let display = Arc::downgrade(&on_software().display.get_display_handle());
        let held = SHARED.get().expect("a display that is held");
        assert!(Arc::ptr_eq(held, &display.upgrade().expect("still open")));
    }

    fn shown() -> Shown {
        Shown {
            place: Some(3),
            turn: Turn::default(),
            flipped: false,
            copied: None,
            ground: Ground::Numbered,
            padlock: 0,
            help: None,
            dim: 0,
        }
    }

    fn rows(bytes: &[u8]) -> Vec<Vec<u8>> {
        bytes
            .chunks((WIDTH * 4) as usize)
            .map(<[u8]>::to_vec)
            .collect()
    }

    fn by_the_gpu(gpu: &mut Drawing, frames: u64) -> Vec<Vec<u8>> {
        let renderer = gpu.renderer();
        let mut texture: GlesTexture = renderer
            .create_buffer(Fourcc::Abgr8888, Size::from((WIDTH, HEIGHT)))
            .expect("a texture");
        let mut target = renderer.bind(&mut texture).expect("bound");
        let size = Size::from((WIDTH, HEIGHT));
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .expect("a frame");
        paint(&mut frame, frames, shown(), size).expect("painted");
        let _ = frame.finish().expect("finished");
        let mapping = renderer
            .copy_framebuffer(
                &target,
                Rectangle::from_size(Size::from((WIDTH, HEIGHT))),
                Fourcc::Abgr8888,
            )
            .expect("copied");
        let bytes = renderer.map_texture(&mapping).expect("mapped").to_vec();
        rows(&bytes)
    }

    fn by_the_cpu(frames: u64) -> Vec<Vec<u8>> {
        let mut renderer = PixmanRenderer::new().expect("the CPU renderer");
        let mut image: Image<'static, 'static> = renderer
            .create_buffer(Fourcc::Abgr8888, Size::from((WIDTH, HEIGHT)))
            .expect("an image");
        let mut target = renderer.bind(&mut image).expect("bound");
        let size = Size::from((WIDTH, HEIGHT));
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .expect("a frame");
        paint(&mut frame, frames, shown(), size).expect("painted");
        let _ = frame.finish().expect("finished");
        let mapping = renderer
            .copy_framebuffer(
                &target,
                Rectangle::from_size(Size::from((WIDTH, HEIGHT))),
                Fourcc::Abgr8888,
            )
            .expect("copied");
        let bytes = renderer.map_texture(&mapping).expect("mapped").to_vec();
        rows(&bytes)
    }

    #[test]
    fn the_kinds_of_reset_are_told_apart() {
        assert_eq!(reset(0), Reset::None);
        assert_eq!(reset(0x8253), Reset::CausedHere);
        assert_eq!(reset(0x8254), Reset::CausedElsewhere);
        assert_eq!(reset(0x8255), Reset::CauseUnknown);
        assert_eq!(reset(0x0507), Reset::CauseUnknown);
    }

    #[test]
    fn the_question_about_a_reset_is_asked_the_way_the_driver_offers() {
        assert_eq!(
            asked_by("GL_OES_x GL_KHR_robustness GL_EXT_robustness"),
            Some(c"glGetGraphicsResetStatusKHR")
        );
        assert_eq!(
            asked_by("GL_EXT_robustness GL_OES_x"),
            Some(c"glGetGraphicsResetStatusEXT")
        );
        assert_eq!(asked_by("GL_OES_x GL_KHR_robustness_more"), None);
        assert_eq!(asked_by(""), None);
    }

    #[test]
    fn a_drawing_context_is_told_about_a_reset_and_none_has_happened() {
        let mut gpu = on_software();
        assert!(gpu.software());
        assert!(!gpu.name().is_empty());
        assert_eq!(gpu.reset(), Ok(Reset::None));
        let strategy = gpu
            .renderer()
            .with_context(|gl| unsafe {
                let mut strategy = 0;
                gl.GetIntegerv(STRATEGY, &mut strategy);
                strategy
            })
            .expect("asked");
        assert_eq!(u32::try_from(strategy), Ok(LOSE_ON_RESET));
    }

    #[test]
    fn the_gpu_paints_what_the_cpu_paints() {
        let mut gpu = on_software();
        for frames in [0, 7, 123_456] {
            let gpu_rows = by_the_gpu(&mut gpu, frames);
            let cpu_rows = by_the_cpu(frames);
            assert_eq!(gpu_rows.len(), HEIGHT as usize);
            assert_eq!(cpu_rows.len(), HEIGHT as usize);
            let apart = gpu_rows
                .iter()
                .flatten()
                .zip(cpu_rows.iter().flatten())
                .filter(|(gpu, cpu)| gpu.abs_diff(**cpu) > 1)
                .count();
            assert_eq!(apart, 0, "frame {frames}");
            let inked = cpu_rows
                .iter()
                .flatten()
                .filter(|byte| **byte > 200)
                .count();
            assert!(inked > 1000, "frame {frames}: only {inked} bright bytes");
        }
        assert_ne!(by_the_gpu(&mut gpu, 7), by_the_gpu(&mut gpu, 8));
    }

    #[test]
    fn a_drawing_context_can_be_let_go_and_made_anew() {
        for _ in 0..8 {
            let mut gpu = on_software();
            assert_eq!(gpu.reset(), Ok(Reset::None));
            let _ = by_the_gpu(&mut gpu, 1);
        }
    }
}
