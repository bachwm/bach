use smithay::utils::{Buffer, Physical, Point, Rectangle, Transform};

use super::drawn::{Given, Key};
use super::edged::{Blurred, Edges, Piece};

const MOST: usize = 8;
const DRAWS_IT_WAITS: u32 = 16;

type Seen = (
    Key,
    Option<Rectangle<f64, Buffer>>,
    Rectangle<i32, Physical>,
    Transform,
);

struct Blur<T> {
    of: Vec<Seen>,
    given: Vec<u64>,
    area: Rectangle<i32, Physical>,
    spread: f64,
    made: Option<Blurred<T>>,
    waited: u32,
}

pub(super) struct Wallpaper<T> {
    of: Vec<Seen>,
    given: Vec<u64>,
    pieces: Vec<Piece<T>>,
    area: Rectangle<i32, Physical>,
    whole: Option<T>,
    pub(super) read: bool,
}

impl<T: Clone> Wallpaper<T> {
    pub(super) fn of(
        pieces: impl Iterator<Item = (Given, Piece<T>)>,
        area: Rectangle<i32, Physical>,
    ) -> Wallpaper<T> {
        let mut wallpaper = Wallpaper {
            of: Vec::new(),
            given: Vec::new(),
            pieces: Vec::new(),
            area,
            whole: None,
            read: false,
        };
        for (from, piece) in pieces {
            wallpaper
                .of
                .push((from.key, from.part, piece.dst, piece.turn));
            wallpaper.given.push(from.given);
            wallpaper.pieces.push(piece);
        }
        wallpaper
    }

    pub(super) fn is_empty(&self) -> bool {
        self.of.is_empty() || self.area.is_empty()
    }

    fn blurred<R>(&mut self, renderer: &mut R, spread: f64) -> Result<Blurred<T>, String>
    where
        R: Edges<TextureId = T>,
    {
        let whole = match self.whole.take() {
            Some(whole) => whole,
            None => renderer.joined(None, self.area, &self.pieces, &mut self.read)?,
        };
        let blurred = renderer.blurred(&whole, Point::default(), self.area, spread);
        self.whole = Some(whole);
        blurred
    }

    #[cfg(test)]
    pub(super) fn whole(&self) -> Option<&T> {
        self.whole.as_ref()
    }
}

pub(super) struct Blurs<T> {
    all: Vec<Blur<T>>,
    most: usize,
}

impl<T> Default for Blurs<T> {
    fn default() -> Blurs<T> {
        Blurs::holding(MOST)
    }
}

impl<T: Clone> Blurs<T> {
    pub(super) fn of<R>(
        &mut self,
        renderer: &mut R,
        wallpaper: &mut Wallpaper<T>,
        spread: f64,
    ) -> Option<Blurred<T>>
    where
        R: Edges<TextureId = T>,
    {
        if wallpaper.is_empty() {
            return None;
        }
        let Wallpaper { of, area, .. } = &*wallpaper;
        let same = |blur: &Blur<T>| blur.of == *of && blur.area == *area && blur.spread == spread;
        if let Some(at) = self.all.iter().position(same) {
            if let Some(blur) = self.all.get_mut(at)
                && blur.given == wallpaper.given
            {
                blur.waited = 0;
                return blur.made.clone();
            }
            self.all.swap_remove(at);
        }
        if self.all.len() >= self.most {
            let waits = self.all.iter().enumerate();
            let oldest = waits
                .filter(|(_, blur)| blur.waited > 0)
                .max_by_key(|(_, blur)| blur.waited)
                .map(|(at, _)| at)?;
            self.all.swap_remove(oldest);
        }
        let made = wallpaper.blurred(renderer, spread).ok();
        self.all.push(Blur {
            of: wallpaper.of.clone(),
            given: wallpaper.given.clone(),
            area: wallpaper.area,
            spread,
            made: made.clone(),
            waited: 0,
        });
        made
    }
}

impl<T> Blurs<T> {
    pub(super) fn holding(most: usize) -> Blurs<T> {
        Blurs {
            all: Vec::new(),
            most,
        }
    }

    pub(super) fn next_draw(&mut self) {
        for blur in &mut self.all {
            blur.waited += 1;
        }
        self.all.retain(|blur| blur.waited <= DRAWS_IT_WAITS);
    }

    #[cfg(test)]
    pub(super) fn textures(&self) -> impl Iterator<Item = &T> {
        let made = self.all.iter().filter_map(|blur| blur.made.as_ref());
        made.map(|made| &made.texture)
    }
}
