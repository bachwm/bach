use crate::places::PlaceId;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MainScreen {
    wanted: Vec<PlaceId>,
    by_age: Vec<PlaceId>,
}

impl MainScreen {
    pub fn want(&mut self, wanted: &[PlaceId]) {
        self.wanted = wanted.to_vec();
    }

    pub fn told(&mut self, shown: &[PlaceId], held: &[PlaceId]) {
        self.by_age
            .retain(|place| shown.contains(place) || held.contains(place));
        let mut new: Vec<PlaceId> = shown
            .iter()
            .copied()
            .filter(|place| !self.by_age.contains(place))
            .collect();
        new.sort_unstable();
        new.dedup();
        self.by_age.extend(new);
    }

    pub fn of(&self, shown: &[PlaceId]) -> Option<PlaceId> {
        self.wanted
            .iter()
            .chain(&self.by_age)
            .copied()
            .find(|place| shown.contains(place))
            .or(shown.iter().copied().min())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PlaceId = PlaceId(1);
    const B: PlaceId = PlaceId(2);
    const C: PlaceId = PlaceId(3);

    #[test]
    fn the_first_wanted_screen_that_is_there_is_the_main_one() {
        let mut main = MainScreen::default();
        main.told(&[A, B, C], &[]);
        main.want(&[C, B]);
        assert_eq!(main.of(&[A, B, C]), Some(C));
        assert_eq!(main.of(&[A, B]), Some(B));
        assert_eq!(main.of(&[A]), Some(A));
        assert_eq!(main.of(&[]), None);
        main.want(&[]);
        assert_eq!(main.of(&[A, B, C]), Some(A));
    }

    #[test]
    fn without_a_wish_the_screen_that_is_there_longest_is_the_main_one() {
        let mut main = MainScreen::default();
        assert_eq!(main.of(&[C, B]), Some(B));
        main.told(&[C], &[]);
        main.told(&[A, B, C], &[]);
        assert_eq!(main.of(&[A, B, C]), Some(C));
        assert_eq!(main.of(&[A, B]), Some(A));
        main.told(&[B, C], &[]);
        assert_eq!(main.of(&[A, B, C]), Some(C));
        main.told(&[A, B, C], &[]);
        assert_eq!(main.of(&[A, B]), Some(B));
    }

    #[test]
    fn a_held_screen_keeps_its_age() {
        let mut main = MainScreen::default();
        main.told(&[A], &[]);
        main.told(&[A, B], &[]);
        main.told(&[B], &[A]);
        assert_eq!(main.of(&[B]), Some(B));
        main.told(&[A, B], &[]);
        assert_eq!(main.of(&[A, B]), Some(A));
    }

    #[test]
    fn a_screen_that_is_held_before_it_was_shown_has_no_age() {
        let mut main = MainScreen::default();
        main.told(&[], &[A]);
        main.told(&[B], &[A]);
        main.told(&[A, B], &[]);
        assert_eq!(main.of(&[A, B]), Some(B));
    }

    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn some_places(&mut self) -> Vec<PlaceId> {
            let rolled = self.roll();
            let mut places: Vec<PlaceId> = (0..6)
                .filter(|place| rolled >> (place + 20) & 1 == 1)
                .map(PlaceId)
                .collect();
            if rolled & 1 == 1 {
                places.reverse();
            }
            places
        }
    }

    #[test]
    fn telling_changes_no_answer_and_one_of_the_shown_is_always_the_main_one() {
        for seed in 1..=200u64 {
            let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut main = MainScreen::default();
            for step in 0..40 {
                let (wanted, shown) = (dice.some_places(), dice.some_places());
                let held = dice.some_places();
                main.want(&wanted);
                let before = main.of(&shown);
                let context = format!("seed {seed} step {step}: {main:?} {shown:?}");
                assert_eq!(before.is_some(), !shown.is_empty(), "{context}");
                assert!(before.is_none_or(|on| shown.contains(&on)), "{context}");
                main.told(&shown, &held);
                assert_eq!(main.of(&shown), before, "{context}");
                assert!(main.by_age.len() <= shown.len() + held.len(), "{context}");
            }
        }
    }
}
