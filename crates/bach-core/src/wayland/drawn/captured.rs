use std::fmt::Display;

use smithay::backend::renderer::{Color32F, Frame as _};

use super::super::rounded::Rounds;
use super::{Imported, Onto, Paint, shows};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Capture {
    #[default]
    Shown,
    Black,
    Pointer,
    Never,
}

pub fn captured<R>(
    frame: &mut R::Frame<'_, '_>,
    imported: &[Imported<R::TextureId>],
    onto: Onto,
    pointer: bool,
) -> Result<bool, String>
where
    R: Rounds,
    R::Error: Display,
    R::TextureId: Clone,
{
    let mut read_an_app = false;
    let mut run = Vec::with_capacity(imported.len());
    for picture in imported {
        let seen = match picture.capture {
            Capture::Shown => true,
            Capture::Pointer => pointer,
            Capture::Never => false,
            Capture::Black => !matches!(picture.paint, Paint::Texture(_)),
        };
        if seen {
            run.push(picture.clone());
            continue;
        }
        if picture.capture != Capture::Black {
            continue;
        }
        read_an_app |= shows::<R>(frame, &run, onto)?.read_an_app;
        run.clear();
        if let Some((dst, part)) = picture.stands(&picture.clipped(&onto)) {
            frame
                .draw_solid(dst, &[part], Color32F::BLACK)
                .map_err(|e| format!("cannot black out a hidden window: {e}"))?;
        }
    }
    Ok(read_an_app | shows::<R>(frame, &run, onto)?.read_an_app)
}
