use std::collections::HashMap;
use std::hash::Hash;

#[derive(Debug)]
pub struct Shown<S, B> {
    on: HashMap<S, B>,
    by: HashMap<B, usize>,
}

impl<S: Eq + Hash, B: Clone + Eq + Hash> Shown<S, B> {
    pub fn new() -> Shown<S, B> {
        Shown {
            on: HashMap::new(),
            by: HashMap::new(),
        }
    }

    pub fn show(&mut self, surface: S, buffer: Option<B>) -> Option<B> {
        let before = match buffer {
            Some(buffer) => {
                *self.by.entry(buffer.clone()).or_insert(0) += 1;
                self.on.insert(surface, buffer)
            }
            None => self.on.remove(&surface),
        }?;
        match self.by.get_mut(&before) {
            Some(surfaces) if *surfaces > 1 => {
                *surfaces -= 1;
                None
            }
            _ => {
                self.by.remove(&before);
                Some(before)
            }
        }
    }

    pub fn shows(&self, buffer: &B) -> bool {
        self.by.contains_key(buffer)
    }

    pub fn on(&self, surface: &S) -> Option<&B> {
        self.on.get(surface)
    }

    #[cfg(test)]
    pub fn buffers(&self) -> usize {
        self.by.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.on.is_empty() && self.by.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_is_free_when_the_surface_shows_another() {
        let mut shown = Shown::new();
        assert_eq!(shown.show("window", Some('a')), None);
        assert_eq!(shown.on(&"window"), Some(&'a'));
        assert_eq!(shown.show("window", Some('b')), Some('a'));
        assert_eq!(shown.on(&"window"), Some(&'b'));
    }

    #[test]
    fn a_buffer_is_free_when_the_surface_shows_nothing_or_is_gone() {
        let mut shown = Shown::new();
        assert_eq!(shown.show("window", Some('a')), None);
        assert_eq!(shown.show("window", None), Some('a'));
        assert_eq!(shown.on(&"window"), None);
        assert_eq!(shown.show("window", None), None);
        assert!(shown.is_empty());
    }

    #[test]
    fn the_same_buffer_given_again_is_not_free() {
        let mut shown = Shown::new();
        assert_eq!(shown.show("window", Some('a')), None);
        assert_eq!(shown.show("window", Some('a')), None);
        assert_eq!(shown.show("window", Some('b')), Some('a'));
        assert_eq!(shown.show("window", None), Some('b'));
        assert!(shown.is_empty());
    }

    #[test]
    fn a_buffer_two_surfaces_show_is_free_when_the_last_lets_go() {
        let mut shown = Shown::new();
        assert_eq!(shown.show("window", Some('a')), None);
        assert_eq!(shown.show("panel", Some('a')), None);
        assert_eq!(shown.show("window", Some('b')), None);
        assert_eq!(shown.show("panel", None), Some('a'));
        assert_eq!(shown.show("window", Some('a')), Some('b'));
        assert_eq!(shown.show("window", None), Some('a'));
        assert!(shown.is_empty());
    }

    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % sides
        }
    }

    #[test]
    fn every_buffer_is_free_once_each_time_nobody_shows_it_any_more() {
        for seed in [0x5eed_1e55_0bac_5001u64, 0x5eed_1e55_0bac_5002] {
            let mut dice = Dice(seed);
            let mut shown = Shown::new();
            let mut plain: Vec<Option<u64>> = vec![None; 8];
            for _ in 0..20_000 {
                let surface = usize::try_from(dice.roll(8)).unwrap();
                let buffer = match dice.roll(5) {
                    0 => None,
                    _ => Some(dice.roll(6)),
                };
                let before = plain[surface];
                plain[surface] = buffer;
                let expected = before.filter(|before| !plain.contains(&Some(*before)));
                assert_eq!(shown.show(surface, buffer), expected);
                assert_eq!(shown.on(&surface), buffer.as_ref());
            }
            for surface in 0..8 {
                shown.show(surface, None);
            }
            assert!(shown.is_empty());
        }
    }
}
