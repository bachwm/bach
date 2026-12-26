use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

pub const BYTES: u32 = 4;

pub fn connected() -> Result<Connection, String> {
    Connection::connect_to_env().map_err(|e| format!("cannot reach a compositor: {e}"))
}

pub fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

pub fn picture<D>(
    shm: &WlShm,
    (width, height): (u32, u32),
    format: Format,
    pixels: &[u8],
    handle: &QueueHandle<D>,
) -> Result<(WlBuffer, File), String>
where
    D: Dispatch<WlBuffer, ()> + Dispatch<WlShmPool, ()> + 'static,
{
    let number = |value: Option<u32>| value.and_then(|value| i32::try_from(value).ok());
    let stride = width.checked_mul(BYTES);
    let bytes = stride.and_then(|stride| stride.checked_mul(height));
    let (Some(wide), Some(high), Some(stride), Some(bytes)) = (
        number(Some(width)),
        number(Some(height)),
        number(stride),
        number(bytes).filter(|bytes| *bytes > 0),
    ) else {
        return Err(format!(
            "the compositor asks for a picture of {width}x{height}"
        ));
    };
    let cannot = |e: std::io::Error| format!("cannot write a picture: {e}");
    let file = memfd_create("picture", MemfdFlags::CLOEXEC);
    let file = file.map(File::from).map_err(|e| cannot(e.into()))?;
    file.set_len(u64::from(bytes.unsigned_abs()))
        .map_err(cannot)?;
    file.write_all_at(pixels, 0).map_err(cannot)?;
    let pool = shm.create_pool(file.as_fd(), bytes, handle, ());
    let buffer = pool.create_buffer(0, wide, high, stride, format, handle, ());
    pool.destroy();
    Ok((buffer, file))
}
