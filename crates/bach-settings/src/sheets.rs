use bach_kit::window::{DOT, Dots, Sheet, Sheets};
use tiny_skia::Pixmap;
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_shm::{Format, WlShm};

use crate::program::Program;

pub type Behind = Option<Dots>;

fn fallen(behind: Behind, changed: Dots) -> Behind {
    Some(behind.map_or(changed, |behind| behind.with(changed)))
}

pub fn fall_behind(sheets: &mut Sheets<Behind>, painted: (u32, u32), changed: Dots) {
    for sheet in sheets.all() {
        let holds = sheet.holds.filter(|_| sheet.size() == painted);
        sheet.holds = holds.map(|behind| fallen(behind, changed));
    }
}

pub fn filled<'a>(
    sheets: &'a mut Sheets<Behind>,
    pixmap: &Pixmap,
    shm: &WlShm,
    handle: &QueueHandle<Program>,
) -> Result<Option<&'a mut Sheet<Behind>>, String> {
    let size = (pixmap.width(), pixmap.height());
    let Some(sheet) = sheets.free(size, Format::Xrgb8888, shm, handle)? else {
        return Ok(None);
    };
    let Some(behind) = sheet.holds.unwrap_or(Some(Dots::whole(size))) else {
        return Ok(Some(sheet));
    };
    let across = pixmap.width() as usize * DOT;
    let left = behind.x as usize * DOT;
    let wide = behind.width as usize * DOT;
    let rows = pixmap.data().chunks_exact(across.max(1));
    let rows = rows.skip(behind.y as usize).zip(behind.y..);
    let mut turned = Vec::with_capacity(wide);
    for (row, y) in rows.take(behind.height as usize) {
        let row = row.get(left..left + wide).unwrap_or_default();
        turned.clear();
        let dots = row.as_chunks::<DOT>().0.iter();
        turned.extend(dots.flat_map(|&[red, green, blue, _]| [blue, green, red, u8::MAX]));
        let part = Dots {
            y,
            height: 1,
            ..behind
        };
        sheet.writes(part, &turned)?;
    }
    Ok(Some(sheet))
}

#[cfg(test)]
mod tests;
