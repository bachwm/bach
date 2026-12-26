use crate::adapter::Unlit;

pub trait Lit {
    type Mode: Copy;

    fn fits(&mut self, mode: Self::Mode) -> Result<(), Unlit>;
    fn ask(&mut self, mode: Self::Mode) -> Result<(), String>;
    fn show(&mut self) -> Result<(), String>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Changed,
    AsItWas(Unlit),
    Lost(String),
}

pub fn change<L: Lit>(lit: &mut L, old: L::Mode, new: L::Mode) -> Outcome {
    if let Err(unlit) = lit.fits(new) {
        return Outcome::AsItWas(unlit);
    }
    if let Err(why) = lit.ask(new) {
        return Outcome::AsItWas(Unlit::Failed(why));
    }
    let Err(why) = lit.show() else {
        return Outcome::Changed;
    };
    match lit.ask(old) {
        Ok(()) => Outcome::AsItWas(Unlit::Failed(why)),
        Err(worse) => Outcome::Lost(format!(
            "{why}; and the mode it had could not be asked for again: {worse}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const OLD: u32 = 1080;
    const NEW: u32 = 600;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Step {
        Fits(u32),
        Ask(u32),
        Show,
    }

    #[derive(Default)]
    struct Card {
        current: Cell<u32>,
        pending: Cell<u32>,
        own_test: RefCell<Option<Unlit>>,
        not_asked: RefCell<Vec<u32>>,
        not_shown: Cell<bool>,
        steps: RefCell<Vec<Step>>,
    }

    impl Card {
        fn lit() -> Card {
            let card = Card::default();
            card.current.set(OLD);
            card.pending.set(OLD);
            card
        }

        fn steps(&self) -> Vec<Step> {
            self.steps.borrow().clone()
        }
    }

    struct Screen<'a>(&'a Card);

    impl Lit for Screen<'_> {
        type Mode = u32;

        fn fits(&mut self, mode: u32) -> Result<(), Unlit> {
            self.0.steps.borrow_mut().push(Step::Fits(mode));
            match self.0.own_test.borrow().clone() {
                Some(unlit) => Err(unlit),
                None => Ok(()),
            }
        }

        fn ask(&mut self, mode: u32) -> Result<(), String> {
            self.0.steps.borrow_mut().push(Step::Ask(mode));
            if self.0.not_asked.borrow().contains(&mode) {
                return Err(format!("{mode} cannot be asked"));
            }
            self.0.pending.set(mode);
            Ok(())
        }

        fn show(&mut self) -> Result<(), String> {
            self.0.steps.borrow_mut().push(Step::Show);
            if self.0.not_shown.get() {
                return Err("the change itself failed".to_string());
            }
            self.0.current.set(self.0.pending.get());
            Ok(())
        }
    }

    #[test]
    fn a_mode_that_is_taken_is_tested_asked_and_shown_in_that_order() {
        let card = Card::lit();
        let outcome = change(&mut Screen(&card), OLD, NEW);
        assert_eq!(outcome, Outcome::Changed);
        assert_eq!(card.steps(), [Step::Fits(NEW), Step::Ask(NEW), Step::Show]);
        assert_eq!(card.current.get(), NEW);
    }

    #[test]
    fn a_mode_bachs_own_test_refuses_is_asked_of_nothing_else() {
        for unlit in [
            Unlit::Refused("too much".to_string()),
            Unlit::Failed("broken".to_string()),
        ] {
            let card = Card::lit();
            *card.own_test.borrow_mut() = Some(unlit.clone());
            let outcome = change(&mut Screen(&card), OLD, NEW);
            assert_eq!(outcome, Outcome::AsItWas(unlit));
            assert_eq!(card.steps(), [Step::Fits(NEW)]);
            assert_eq!(card.current.get(), OLD);
        }
    }

    #[test]
    fn a_mode_the_surface_cannot_be_asked_changes_nothing() {
        let card = Card::lit();
        card.not_asked.borrow_mut().push(NEW);
        let outcome = change(&mut Screen(&card), OLD, NEW);
        assert_eq!(
            outcome,
            Outcome::AsItWas(Unlit::Failed(format!("{NEW} cannot be asked")))
        );
        assert_eq!(card.steps(), [Step::Fits(NEW), Step::Ask(NEW)]);
        assert_eq!((card.current.get(), card.pending.get()), (OLD, OLD));
    }

    #[test]
    fn a_change_that_fails_puts_the_old_mode_back() {
        let card = Card::lit();
        card.not_shown.set(true);
        let outcome = change(&mut Screen(&card), OLD, NEW);
        let Outcome::AsItWas(Unlit::Failed(why)) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(why.contains("failed"), "{why}");
        assert_eq!(
            card.steps(),
            [Step::Fits(NEW), Step::Ask(NEW), Step::Show, Step::Ask(OLD)]
        );
        assert_eq!((card.current.get(), card.pending.get()), (OLD, OLD));
    }

    #[test]
    fn a_change_that_works_after_one_that_failed_shows_the_new_mode() {
        let card = Card::lit();
        card.not_shown.set(true);
        change(&mut Screen(&card), OLD, NEW);
        card.not_shown.set(false);
        assert_eq!(change(&mut Screen(&card), OLD, NEW), Outcome::Changed);
        assert_eq!(card.current.get(), NEW);
    }

    #[test]
    fn a_screen_whose_old_mode_cannot_be_asked_again_is_lost() {
        let card = Card::lit();
        card.not_shown.set(true);
        card.not_asked.borrow_mut().push(OLD);
        let outcome = change(&mut Screen(&card), OLD, NEW);
        let Outcome::Lost(why) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(why.contains("failed"), "{why}");
        assert!(why.contains(&format!("{OLD} cannot be asked")), "{why}");
    }
}
