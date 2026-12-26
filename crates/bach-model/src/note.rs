pub const NOTE_MOST: usize = 64 * 1024;
pub const NOTE_PART: usize = 4000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    kept: Vec<u8>,
    draft: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong;

impl Note {
    pub fn write(&mut self, part: &[u8]) -> Result<(), TooLong> {
        if self.draft.len().saturating_add(part.len()) > NOTE_MOST {
            self.draft.clear();
            return Err(TooLong);
        }
        self.draft.extend_from_slice(part);
        Ok(())
    }

    pub fn keep(&mut self) {
        self.kept = std::mem::take(&mut self.draft);
    }

    pub fn drop_draft(&mut self) {
        self.draft.clear();
    }

    pub fn kept(&self) -> &[u8] {
        &self.kept
    }

    pub fn parts(&self) -> impl Iterator<Item = &[u8]> {
        self.kept.chunks(NOTE_PART)
    }
}

#[cfg(test)]
mod tests;
