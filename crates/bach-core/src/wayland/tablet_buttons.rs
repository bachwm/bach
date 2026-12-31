use bach_config::Tablet;
use bach_model::DeviceId;

use super::Server;

impl Server {
    pub fn tablet(&mut self, block: Option<&Tablet>) {
        let block = block.cloned().unwrap_or_default();
        if block == self.hands.tablet && self.hands.grip.knows_the_board() {
            return;
        }
        for (button, keys) in &block.buttons {
            if self.codes_of(*keys).is_none() {
                self.tell(format!(
                    "button {button} of the drawing tablet does nothing: the keyboard has no such key, or only together with Shift or AltGr"
                ));
            }
        }
        self.hands.tablet = block;
    }

    pub fn tablet_button(&mut self, device: DeviceId, index: u32, down: bool) {
        let button = index.saturating_add(1);
        let codes = if down {
            let keys = self.hands.tablet.buttons.get(&button).copied();
            let codes = keys.and_then(|keys| self.codes_of(keys));
            let codes = codes.unwrap_or_default();
            let held = &mut self.hands.grip.tablet_buttons;
            held.insert((device, button), codes.clone());
            codes
        } else {
            let held = &mut self.hands.grip.tablet_buttons;
            let mut codes = held.remove(&(device, button)).unwrap_or_default();
            let others = held.iter().filter(|((other, _), _)| *other == device);
            let others: Vec<u32> = others.flat_map(|(_, codes)| codes).copied().collect();
            codes.retain(|code| !others.contains(code));
            codes.reverse();
            codes
        };
        for code in codes {
            self.key_from(device, code, down);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::hands::{FOCUSED, Hand, keys, screen};
    use super::super::lifecycle::server;
    use super::super::lockers::keyed;
    use super::super::wire::word;
    use super::*;

    const PAD: DeviceId = DeviceId(8);
    const BOARD: DeviceId = DeviceId(2);
    const TAB: u32 = 15;
    const Y: u32 = 21;
    const CTRL: u32 = 29;
    const SHIFT: u32 = 42;
    const Z: u32 = 44;
    const ALT: u32 = 56;
    const CAPS: u32 = 58;
    const SUPER: u32 = 125;
    const UNDO: &str = "button 1 \"Ctrl+z\"";
    const NONE: [u32; 0] = [];

    fn tablet(lines: &str) -> Option<Tablet> {
        let text = format!("version 1\ntablet {{\n{lines}\n}}\n");
        bach_config::read(text.as_bytes()).unwrap().tablet
    }

    fn started(lines: &str) -> (Server, Hand) {
        let mut server = server();
        server.screens(&screen());
        server.tablet(tablet(lines).as_ref());
        let mut hand = Hand::new(&mut server, "tablet-buttons");
        hand.shows(&mut server, 300, 200);
        hand.heard(&mut server);
        (server, hand)
    }

    fn heard(server: &mut Server, hand: &mut Hand) -> Vec<(u32, u32)> {
        let heard = hand.heard(server);
        keys(hand, &heard)
    }

    fn pressed(server: &mut Server, hand: &mut Hand, button: u32) -> Vec<u32> {
        server.tablet_button(PAD, button - 1, true);
        let down = heard(server, hand);
        server.tablet_button(PAD, button - 1, false);
        let up = heard(server, hand);
        let codes: Vec<u32> = down.iter().map(|(code, _)| *code).collect();
        assert!(down.iter().all(|(_, state)| *state == 1), "{down:?}");
        assert!(up.iter().all(|(_, state)| *state == 0), "{up:?}");
        let let_go = up.iter().rev().map(|(code, _)| *code);
        assert!(let_go.eq(codes.iter().copied()), "{down:?}, then {up:?}");
        codes
    }

    #[test]
    fn a_button_holds_its_keys_as_long_as_it_is_held_and_one_without_keys_does_nothing() {
        let lines = "button 1 \"Ctrl+Shift+z\"\nbutton 2 \"Shift\"\nbutton 32 \"Super+Alt+Tab\"";
        let (mut server, mut hand) = started(lines);
        assert_eq!(pressed(&mut server, &mut hand, 1), [SHIFT, CTRL, Z]);
        assert_eq!(pressed(&mut server, &mut hand, 2), [SHIFT]);
        assert_eq!(pressed(&mut server, &mut hand, 32), [ALT, SUPER, TAB]);
        assert_eq!(pressed(&mut server, &mut hand, 3), NONE);
        server.tablet(None);
        assert_eq!(pressed(&mut server, &mut hand, 1), NONE);
        assert_eq!(server.said(), Vec::<String>::new());
    }

    #[test]
    fn a_key_that_something_else_holds_too_stays_down_until_both_let_go() {
        let (mut server, mut hand) = started("button 1 \"Ctrl\"\nbutton 2 \"Ctrl+z\"");
        server.tablet_button(PAD, 0, true);
        assert_eq!(heard(&mut server, &mut hand), [(CTRL, 1)]);
        assert_eq!(pressed(&mut server, &mut hand, 2), [Z]);
        server.key_from(BOARD, CTRL, true);
        server.tablet_button(PAD, 0, false);
        assert_eq!(heard(&mut server, &mut hand), []);
        assert_eq!(pressed(&mut server, &mut hand, 2), [Z]);
        server.key_from(BOARD, CTRL, false);
        assert_eq!(heard(&mut server, &mut hand), [(CTRL, 0)]);
    }

    #[test]
    fn a_button_presses_the_keys_that_give_its_letters_in_the_layout_that_is_on() {
        let (mut server, mut hand) = started(UNDO);
        for (layouts, options, codes) in [
            ("us,de", None, [[CTRL, Z], [CTRL, Y]]),
            ("de,us", None, [[CTRL, Y], [CTRL, Z]]),
            ("us,ru", None, [[CTRL, Z], [CTRL, Z]]),
            ("ru,il", None, [[CTRL, Z], [CTRL, Z]]),
            ("ru,de", None, [[CTRL, Y], [CTRL, Y]]),
            ("us,de", Some("ctrl:swapcaps"), [[CAPS, Z], [CAPS, Y]]),
        ] {
            let options = options.map_or(String::new(), |more| format!(",{more}"));
            let options = format!("grp:alt_shift_toggle{options}");
            server.keyboard(Some(&keyed(layouts, Some(&options))));
            for codes in codes {
                assert_eq!(pressed(&mut server, &mut hand, 1), codes, "{layouts}");
                for (code, down) in [(ALT, true), (SHIFT, true), (SHIFT, false), (ALT, false)] {
                    server.key_from(BOARD, code, down);
                }
                hand.heard(&mut server);
            }
        }
    }

    #[test]
    fn a_button_whose_key_the_keyboard_lacks_does_nothing_and_is_named_once() {
        let lines = "button 1 \"bracketleft\"\nbutton 2 \"z\"";
        let (mut server, mut hand) = started(lines);
        for (layout, lines, named) in [
            ("us", lines, None),
            ("de", lines, Some(1)),
            ("de", "button 2 \"z\"\nbutton 7 \"bracketleft\"", Some(7)),
            ("fr", "button 2 \"z\"\nbutton 7 \"1\"", Some(7)),
        ] {
            for _ in 0..2 {
                server.keyboard(Some(&keyed(layout, None)));
                server.tablet(tablet(lines).as_ref());
            }
            let said = server.said();
            assert_eq!(said.len(), usize::from(named.is_some()), "{said:?}");
            if let Some(button) = named {
                assert!(said[0].starts_with(&format!("button {button} of the drawing tablet")));
                assert_eq!(pressed(&mut server, &mut hand, button), NONE);
                assert_eq!(pressed(&mut server, &mut hand, 2).len(), 1);
            }
        }
    }

    #[test]
    fn what_a_button_pressed_is_let_go_whatever_changes_meanwhile() {
        let (mut server, mut hand) = started(UNDO);
        let let_go = [(Z, 0), (CTRL, 0)];
        let press = |server: &mut Server, hand: &mut Hand| {
            server.tablet_button(PAD, 0, true);
            assert_eq!(heard(server, hand), [(CTRL, 1), (Z, 1)]);
        };
        press(&mut server, &mut hand);
        server.tablet(tablet("button 1 \"Alt\"").as_ref());
        server.tablet_button(PAD, 0, false);
        assert_eq!(heard(&mut server, &mut hand), let_go);
        server.tablet(tablet(UNDO).as_ref());
        press(&mut server, &mut hand);
        server.keyboard(Some(&keyed("de", None)));
        server.tablet_button(PAD, 0, false);
        assert_eq!(heard(&mut server, &mut hand), let_go);
        server.keyboard(None);
        for goes in [
            |server: &mut Server| server.device_gone(PAD),
            |server: &mut Server| server.hands_away(),
        ] {
            press(&mut server, &mut hand);
            goes(&mut server);
            let mut heard_up = heard(&mut server, &mut hand);
            heard_up.sort_by_key(|(code, _)| std::cmp::Reverse(*code));
            assert_eq!(heard_up, let_go);
            assert!(server.hands.grip.tablet_buttons.is_empty());
            server.tablet_button(PAD, 0, false);
            assert_eq!(heard(&mut server, &mut hand), []);
        }
        press(&mut server, &mut hand);
        server.device_gone(BOARD);
        assert_eq!(heard(&mut server, &mut hand), []);
        server.tablet_button(PAD, 0, false);
        assert_eq!(heard(&mut server, &mut hand), let_go);
    }

    #[test]
    fn a_button_held_until_the_session_is_open_leaves_no_key_down_in_it() {
        let (mut server, mut hand) = started("button 1 \"Super\"");
        assert!(server.locks());
        server.tablet_button(PAD, 0, true);
        server.opens();
        server.tablet_button(PAD, 0, false);
        assert_eq!(heard(&mut server, &mut hand), []);
        assert!(server.no_key_is_down());
    }

    #[test]
    fn a_button_reaches_the_keys_of_bach_like_the_keyboard() {
        let (mut server, mut hand) = started("button 1 \"Super+Tab\"");
        hand.shows(&mut server, 200, 100);
        hand.heard(&mut server);
        let lowest = server.windows().stack().first().map(|window| window.id);
        server.tablet_button(PAD, 0, true);
        server.tablet_button(PAD, 0, false);
        let told = hand.heard(&mut server);
        assert_eq!(keys(&hand, &told), [(SUPER, 1), (SUPER, 0)]);
        assert_eq!(hand.keyboard_heard(&told, FOCUSED).len(), 1);
        assert_eq!(server.windows().keyboard(), lowest);
        assert_eq!(word(&hand.keyboard_heard(&told, 4)[0], 4), 64);
    }
}
