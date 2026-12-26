use smithay::input::keyboard::{ModifiersState, xkb::Keysym};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bound {
    Next,
    Close,
    Onward,
    Emergency,
    Restart,
    Lock,
    PutBack,
}

const Q: u32 = 16;

pub(super) fn bound(
    mods: &ModifiersState,
    sym: Option<Keysym>,
    code: u32,
    q_elsewhere: impl FnOnce() -> bool,
) -> Option<Bound> {
    if !mods.logo || mods.ctrl || mods.alt {
        return None;
    }
    let sym = sym?;
    match (sym, mods.shift) {
        (Keysym::Tab, false) => Some(Bound::Next),
        (Keysym::q, true) => Some(Bound::Close),
        (_, true) if code == Q && !latin(sym) && !q_elsewhere() => Some(Bound::Close),
        (Keysym::Right, true) => Some(Bound::Onward),
        _ => None,
    }
}

fn latin(sym: Keysym) -> bool {
    (0x20..=0x7e).contains(&sym.raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(logo: bool, shift: bool, ctrl: bool, alt: bool) -> ModifiersState {
        ModifiersState {
            logo,
            shift,
            ctrl,
            alt,
            ..ModifiersState::default()
        }
    }

    #[test]
    fn super_with_tab_shift_q_and_shift_right_are_bach_s_own_and_nothing_else() {
        let only = held(true, false, false, false);
        let shifted = held(true, true, false, false);
        assert_eq!(
            bound(&only, Some(Keysym::Tab), 0, || false),
            Some(Bound::Next)
        );
        assert_eq!(
            bound(&shifted, Some(Keysym::q), 0, || false),
            Some(Bound::Close)
        );
        assert_eq!(
            bound(&shifted, Some(Keysym::Right), 0, || false),
            Some(Bound::Onward)
        );
        assert_eq!(bound(&shifted, Some(Keysym::Tab), 0, || false), None);
        assert_eq!(bound(&only, Some(Keysym::q), 0, || false), None);
        assert_eq!(bound(&only, Some(Keysym::Right), 0, || false), None);
        assert_eq!(bound(&only, None, 0, || false), None);
        for (sym, mods) in [
            (Keysym::Tab, only),
            (Keysym::q, shifted),
            (Keysym::Right, shifted),
        ] {
            let ctrl = ModifiersState { ctrl: true, ..mods };
            let alt = ModifiersState { alt: true, ..mods };
            let bare = ModifiersState {
                logo: false,
                ..mods
            };
            assert_eq!(bound(&ctrl, Some(sym), 0, || false), None);
            assert_eq!(bound(&alt, Some(sym), 0, || false), None);
            assert_eq!(bound(&bare, Some(sym), 0, || false), None);
        }
        assert_eq!(
            bound(
                &held(false, false, false, false),
                Some(Keysym::a),
                0,
                || false
            ),
            None
        );
    }

    #[test]
    fn the_q_key_of_a_layout_with_no_latin_letter_there_closes_too() {
        let only = held(true, false, false, false);
        let shifted = held(true, true, false, false);
        let shorti = Some(Keysym::Cyrillic_shorti);
        assert_eq!(bound(&shifted, shorti, Q, || false), Some(Bound::Close));
        assert_eq!(bound(&shifted, shorti, Q + 1, || false), None);
        assert_eq!(bound(&only, shorti, Q, || false), None);
        assert_eq!(bound(&shifted, Some(Keysym::a), Q, || false), None);
        assert_eq!(
            bound(&held(false, true, false, false), shorti, Q, || false),
            None
        );
        assert_eq!(
            bound(&held(true, true, true, false), shorti, Q, || false),
            None
        );
        let ogonek = Some(Keysym::aogonek);
        assert_eq!(bound(&shifted, ogonek, Q, || true), None);
        assert_eq!(bound(&shifted, ogonek, Q, || false), Some(Bound::Close));
        assert_eq!(bound(&shifted, shorti, Q, || true), None);
    }
}
