#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hangs {
    pub panel: bool,
    pub monitor: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate<K> {
    pub card: K,
    pub hangs: Hangs,
    pub named: bool,
    pub started_with: bool,
}

pub fn who_draws<K: Ord>(mut cards: Vec<Candidate<K>>) -> Vec<K> {
    cards.sort_by(|one, other| {
        let rank = |card: &Candidate<K>| {
            let Hangs { panel, monitor } = card.hangs;
            [card.named, panel, panel || monitor, card.started_with]
        };
        rank(other)
            .cmp(&rank(one))
            .then_with(|| one.card.cmp(&other.card))
    });
    cards.into_iter().map(|found| found.card).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(card: u32, hangs: &str) -> Candidate<u32> {
        Candidate {
            card,
            hangs: Hangs {
                panel: hangs == "panel",
                monitor: hangs == "monitor" || hangs == "panel",
            },
            named: false,
            started_with: false,
        }
    }

    fn named(found: Candidate<u32>) -> Candidate<u32> {
        Candidate {
            named: true,
            ..found
        }
    }

    fn started_with(found: Candidate<u32>) -> Candidate<u32> {
        Candidate {
            started_with: true,
            ..found
        }
    }

    #[test]
    fn the_card_with_the_built_in_panel_draws_also_when_another_has_the_monitors() {
        let cards = [started_with(card(0, "monitor")), card(1, "panel")];
        assert_eq!(who_draws(cards.to_vec()), [1, 0]);
    }

    #[test]
    fn a_card_with_a_monitor_comes_before_one_without_though_the_computer_started_with_that() {
        let cards = [started_with(card(0, "nothing")), card(1, "monitor")];
        assert_eq!(who_draws(cards.to_vec()), [1, 0]);
    }

    #[test]
    fn among_equals_the_one_that_the_computer_started_with_and_then_a_fixed_order() {
        for hangs in ["monitor", "nothing"] {
            let cards = [card(2, hangs), card(0, hangs), started_with(card(1, hangs))];
            assert_eq!(who_draws(cards.to_vec()), [1, 0, 2]);
        }
    }

    #[test]
    fn the_card_that_the_person_named_comes_first_whatever_hangs_on_it() {
        let cards = [
            card(0, "panel"),
            card(1, "monitor"),
            named(card(2, "nothing")),
        ];
        assert_eq!(who_draws(cards.to_vec()), [2, 0, 1]);
    }
}
