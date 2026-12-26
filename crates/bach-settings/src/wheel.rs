const ROW: f64 = 30.0;
const NOTCH: i32 = 120;

#[derive(Default)]
pub struct Wheel {
    moved: f64,
    notched: Option<i32>,
    rolled: f64,
    notches: i32,
}

impl Wheel {
    pub fn moves(&mut self, by: f64) {
        self.moved += by;
    }

    pub fn notches(&mut self, by: i32) {
        self.notched = Some(self.notched.unwrap_or(0).saturating_add(by));
    }

    pub fn rows(&mut self) -> isize {
        let moved = std::mem::take(&mut self.moved);
        if let Some(notched) = self.notched.take() {
            self.notches = self.notches.saturating_add(notched);
            let rows = self.notches / NOTCH;
            self.notches %= NOTCH;
            return isize::try_from(rows).unwrap_or(0);
        }
        self.rolled += moved;
        let rows = (self.rolled / ROW).trunc();
        self.rolled -= rows * ROW;
        rows as isize
    }

    pub fn stops(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
