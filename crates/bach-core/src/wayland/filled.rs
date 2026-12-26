#![allow(unsafe_code)]

use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::wayland::shm::with_buffer_contents_mut;

const PIXEL: usize = 4;

pub fn filled(buffer: &WlBuffer, pixels: &[u8]) -> Result<(), String> {
    let whole = with_buffer_contents_mut(buffer, |to, length, data| {
        let part = |number: i32| usize::try_from(number).ok();
        let starts = part(data.offset)?;
        let stride = part(data.stride)?;
        let rows = part(data.height)?;
        let row = part(data.width)?.checked_mul(PIXEL)?;
        let ends = stride
            .checked_mul(rows.checked_sub(1)?)?
            .checked_add(starts)?
            .checked_add(row)?;
        let fits = row > 0 && row <= stride && ends <= length;
        if !fits || pixels.len() != row.checked_mul(rows)? {
            return None;
        }
        for (index, from) in pixels.chunks_exact(row).enumerate() {
            unsafe {
                std::ptr::copy_nonoverlapping(from.as_ptr(), to.add(starts + index * stride), row);
            }
        }
        Some(())
    });
    whole
        .map_err(|e| format!("cannot write into the buffer an app gave: {e}"))?
        .ok_or_else(|| "the buffer an app gave does not hold the picture".to_string())
}
