use bach_secret::Secret;

pub struct Entry {
    typed: Secret,
    void: bool,
}

impl From<Secret> for Entry {
    fn from(typed: Secret) -> Self {
        Self { typed, void: false }
    }
}

impl Entry {
    pub fn typed(&self) -> &[u8] {
        self.typed.bytes()
    }

    pub fn letters(&self) -> usize {
        self.typed.letters()
    }

    pub fn is_empty(&self) -> bool {
        self.typed.bytes().is_empty()
    }

    pub const fn is_void(&self) -> bool {
        self.void
    }

    pub fn takes(&mut self, letter: char) {
        if !self.void && !self.typed.takes(letter) {
            self.typed.wipe();
            self.void = true;
        }
    }

    pub fn loses_the_last_letter(&mut self) {
        self.typed.loses_the_last_letter();
    }

    pub fn ends(&mut self) {
        self.typed.wipe();
        self.void = false;
    }

    pub fn wipes(&mut self) {
        self.typed.wipe();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(entry: &mut Entry, word: &str) {
        word.chars().for_each(|letter| entry.takes(letter));
    }

    #[test]
    fn an_entry_that_gets_too_long_is_void_until_it_is_ended() {
        for word in ["x".repeat(512), "x".repeat(510) + "ж", "€".repeat(171)] {
            let mut entry = Entry::from(Secret::empty());
            types(&mut entry, &word);
            assert!(entry.is_void() && entry.is_empty());
            types(&mut entry, "the rest of it");
            entry.loses_the_last_letter();
            entry.wipes();
            types(&mut entry, "and more");
            assert!(entry.is_void() && entry.is_empty());
            entry.ends();
            types(&mut entry, "good");
            assert_eq!((entry.typed(), entry.letters()), (&b"good"[..], 4));
            assert!(!entry.is_void());
        }
    }

    #[test]
    fn the_longest_entry_is_good() {
        let mut entry = Entry::from(Secret::empty());
        types(&mut entry, &("x".repeat(509) + "ж"));
        assert_eq!((entry.typed().len(), entry.letters()), (511, 510));
        assert!(!entry.is_void());
    }
}
