pub mod picture;
mod session;
mod sheets;
mod shot;

pub use session::{flushed, listens, lost, waits};
pub use sheets::{Sheet, Sheets};
pub use shot::{Camera, Shot};

pub const DOT: usize = 4;
pub const ONE: u32 = 120;
const LONGEST_SIDE: u32 = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dots {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Dots {
    pub fn whole((width, height): (u32, u32)) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    pub fn with(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

pub fn in_dots(side: u32, scale: u32) -> Option<u32> {
    let dots = (u64::from(side) * u64::from(scale) + u64::from(ONE / 2)) / u64::from(ONE);
    let dots = u32::try_from(dots).ok()?;
    (1..=LONGEST_SIDE).contains(&dots).then_some(dots)
}

pub fn signed(side: u32) -> i32 {
    i32::try_from(side).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_in_dots_is_rounded_as_the_protocol_says() {
        let sides = [
            (1920, 120, Some(1920)),
            (1536, 150, Some(1920)),
            (1707, 180, Some(2561)),
            (3, 180, Some(5)),
            (0, 120, None),
            (16_384, 120, Some(16_384)),
            (16_385, 120, None),
            (u32::MAX, u32::MAX, None),
        ];
        for (side, scale, dots) in sides {
            assert_eq!(in_dots(side, scale), dots, "{side} {scale}");
        }
    }
}
