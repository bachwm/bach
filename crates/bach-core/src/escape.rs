#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    SwitchVt(i32),
    Quit,
}

impl Action {
    pub fn works(self, locked: bool, leaves_the_console_keys: bool) -> bool {
        match self {
            Action::Quit => !locked,
            Action::SwitchVt(_) => !locked || leaves_the_console_keys,
        }
    }
}

const LEFT_CTRL: u32 = 29;
const RIGHT_CTRL: u32 = 97;
const LEFT_ALT: u32 = 56;
const RIGHT_ALT: u32 = 100;
pub const CTRLS: [u32; 2] = [LEFT_CTRL, RIGHT_CTRL];
pub const ALTS: [u32; 2] = [LEFT_ALT, RIGHT_ALT];
const BACKSPACE: u32 = 14;
const F1: u32 = 59;
const F10: u32 = 68;
const F11: u32 = 87;
const F12: u32 = 88;

#[derive(Debug, Default, Clone, Copy)]
struct Held {
    left_ctrl: bool,
    right_ctrl: bool,
    left_alt: bool,
    right_alt: bool,
}

impl Held {
    fn set(&mut self, code: u32, pressed: bool) {
        match code {
            LEFT_CTRL => self.left_ctrl = pressed,
            RIGHT_CTRL => self.right_ctrl = pressed,
            LEFT_ALT => self.left_alt = pressed,
            RIGHT_ALT => self.right_alt = pressed,
            _ => {}
        }
    }

    fn ctrl(&self) -> bool {
        self.left_ctrl || self.right_ctrl
    }

    fn alt(&self) -> bool {
        self.left_alt || self.right_alt
    }

    fn any(&self) -> bool {
        self.ctrl() || self.alt()
    }
}

pub fn does(code: u32) -> Option<Action> {
    match code {
        BACKSPACE => Some(Action::Quit),
        F1..=F10 => i32::try_from(code - F1 + 1).ok().map(Action::SwitchVt),
        F11 => Some(Action::SwitchVt(11)),
        F12 => Some(Action::SwitchVt(12)),
        _ => None,
    }
}

#[derive(Debug)]
pub struct EscapeKeys<D> {
    held: Vec<(D, Held)>,
}

impl<D> Default for EscapeKeys<D> {
    fn default() -> Self {
        Self { held: Vec::new() }
    }
}

impl<D: PartialEq> EscapeKeys<D> {
    pub fn key(&mut self, device: D, code: u32, pressed: bool) -> Option<Action> {
        match self.held.iter().position(|(known, _)| *known == device) {
            Some(index) => {
                if let Some((_, held)) = self.held.get_mut(index) {
                    held.set(code, pressed);
                    if !held.any() {
                        self.held.swap_remove(index);
                    }
                }
            }
            None => {
                let mut held = Held::default();
                held.set(code, pressed);
                if held.any() {
                    self.held.push((device, held));
                }
            }
        }
        if !pressed || !self.chord_held() {
            return None;
        }
        does(code)
    }

    pub fn device_removed(&mut self, device: &D) {
        self.held.retain(|(known, _)| known != device);
    }

    pub fn release_all(&mut self) {
        self.held.clear();
    }

    fn chord_held(&self) -> bool {
        self.held.iter().any(|(_, held)| held.ctrl())
            && self.held.iter().any(|(_, held)| held.alt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u8 = 1;
    const B: u8 = 2;

    fn press(keys: &mut EscapeKeys<u8>, codes: &[u32]) -> Option<Action> {
        press_on(keys, A, codes)
    }

    fn press_on(keys: &mut EscapeKeys<u8>, device: u8, codes: &[u32]) -> Option<Action> {
        codes
            .iter()
            .map(|code| keys.key(device, *code, true))
            .last()
            .flatten()
    }

    #[test]
    fn ctrl_alt_function_keys_switch_to_their_vt() {
        let mut keys = EscapeKeys::default();
        assert_eq!(
            press(&mut keys, &[LEFT_CTRL, LEFT_ALT, F1]),
            Some(Action::SwitchVt(1))
        );
        assert_eq!(press(&mut keys, &[F10]), Some(Action::SwitchVt(10)));
        assert_eq!(press(&mut keys, &[F11]), Some(Action::SwitchVt(11)));
        assert_eq!(press(&mut keys, &[F12]), Some(Action::SwitchVt(12)));
    }

    #[test]
    fn either_side_of_ctrl_and_alt_counts() {
        let mut keys = EscapeKeys::default();
        assert_eq!(
            press(&mut keys, &[RIGHT_CTRL, RIGHT_ALT, F2]),
            Some(Action::SwitchVt(2))
        );
    }

    #[test]
    fn ctrl_alt_backspace_quits() {
        let mut keys = EscapeKeys::default();
        assert_eq!(
            press(&mut keys, &[LEFT_ALT, RIGHT_CTRL, BACKSPACE]),
            Some(Action::Quit)
        );
    }

    #[test]
    fn at_the_lock_nothing_quits_and_the_settings_say_whether_a_console_is_reached() {
        for leaves_the_console_keys in [true, false] {
            for vt in [1, 3, 12] {
                let switch = Action::SwitchVt(vt);
                assert!(switch.works(false, leaves_the_console_keys));
                let works = switch.works(true, leaves_the_console_keys);
                assert_eq!(works, leaves_the_console_keys);
            }
            assert!(Action::Quit.works(false, leaves_the_console_keys));
            assert!(!Action::Quit.works(true, leaves_the_console_keys));
        }
    }

    #[test]
    fn a_missing_modifier_does_nothing() {
        let mut keys = EscapeKeys::default();
        assert_eq!(press(&mut keys, &[LEFT_CTRL, F2]), None);
        keys.key(A, LEFT_CTRL, false);
        assert_eq!(press(&mut keys, &[LEFT_ALT, BACKSPACE]), None);
    }

    #[test]
    fn releasing_a_modifier_ends_the_chord() {
        let mut keys = EscapeKeys::default();
        press(&mut keys, &[LEFT_CTRL, LEFT_ALT]);
        keys.key(A, LEFT_ALT, false);
        assert_eq!(press(&mut keys, &[F2]), None);
    }

    #[test]
    fn key_releases_never_act() {
        let mut keys = EscapeKeys::default();
        press(&mut keys, &[LEFT_CTRL, LEFT_ALT]);
        assert_eq!(keys.key(A, F2, false), None);
        assert_eq!(keys.key(A, BACKSPACE, false), None);
    }

    #[test]
    fn modifiers_are_forgotten_after_a_session_pause() {
        let mut keys = EscapeKeys::default();
        press(&mut keys, &[LEFT_CTRL, LEFT_ALT]);
        keys.release_all();
        assert_eq!(press(&mut keys, &[F2]), None);
    }

    #[test]
    fn a_modifier_still_held_on_another_keyboard_counts() {
        let mut keys = EscapeKeys::default();
        press_on(&mut keys, A, &[LEFT_CTRL]);
        press_on(&mut keys, B, &[LEFT_CTRL, LEFT_ALT]);
        keys.key(A, LEFT_CTRL, false);
        assert_eq!(press_on(&mut keys, B, &[F2]), Some(Action::SwitchVt(2)));
    }

    #[test]
    fn modifiers_can_be_split_across_keyboards() {
        let mut keys = EscapeKeys::default();
        press_on(&mut keys, A, &[LEFT_CTRL]);
        assert_eq!(
            press_on(&mut keys, B, &[LEFT_ALT, BACKSPACE]),
            Some(Action::Quit)
        );
    }

    #[test]
    fn an_unplugged_keyboard_releases_its_modifiers() {
        let mut keys = EscapeKeys::default();
        press_on(&mut keys, A, &[LEFT_CTRL, LEFT_ALT]);
        keys.device_removed(&A);
        assert_eq!(press_on(&mut keys, B, &[F2]), None);
    }

    #[test]
    fn released_keyboards_are_forgotten() {
        let mut keys = EscapeKeys::default();
        for device in 0..50 {
            press_on(&mut keys, device, &[LEFT_CTRL]);
            keys.key(device, LEFT_CTRL, false);
        }
        assert!(keys.held.is_empty());
    }

    const F2: u32 = 60;
}
