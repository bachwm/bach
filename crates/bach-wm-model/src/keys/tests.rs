use super::*;

pub fn named(key: &Key) -> Option<Action> {
    match &key.action {
        Act::Named(action) => Some(action.clone()),
        _ => None,
    }
}

fn terminal() -> Vec<String> {
    vec!["kitty".to_string()]
}

fn action_of(bindings: &Bindings, mode: &str, keysym: u32, modifiers: u32) -> Option<Action> {
    bindings
        .keys()
        .find(|(_, at, key)| *at == mode && key.keysym == keysym && key.modifiers == modifiers)
        .and_then(|(_, _, key)| named(key))
}

#[test]
fn a_bind_with_the_same_keys_replaces_the_default() {
    let mut bindings = Bindings::i3(LOGO, terminal());
    let count = bindings.keys().count();
    bindings.bind(
        DEFAULT_MODE,
        key(letter(b'j'), LOGO, Action::Focus(Dir::Down)),
    );
    assert_eq!(bindings.keys().count(), count);
    assert_eq!(
        action_of(&bindings, DEFAULT_MODE, letter(b'j'), LOGO),
        Some(Action::Focus(Dir::Down))
    );
}

#[test]
fn a_bind_with_new_keys_is_added_and_unbind_removes() {
    let mut bindings = Bindings::i3(LOGO, terminal());
    let count = bindings.keys().count();
    bindings.bind(
        DEFAULT_MODE,
        key(letter(b'h'), LOGO, Action::Focus(Dir::Left)),
    );
    assert_eq!(bindings.keys().count(), count + 1);
    assert!(bindings.unbind(DEFAULT_MODE, letter(b'e'), LOGO));
    assert!(!bindings.unbind(DEFAULT_MODE, letter(b'e'), LOGO));
    assert_eq!(action_of(&bindings, DEFAULT_MODE, letter(b'e'), LOGO), None);
    assert_eq!(bindings.keys().count(), count);
}

#[test]
fn a_bind_in_a_new_mode_makes_the_mode() {
    let mut bindings = Bindings::buttons_only(LOGO);
    assert!(!bindings.has_mode("move"));
    bindings.bind(
        "move",
        key(KEY_ESCAPE, 0, Action::Mode(DEFAULT_MODE.to_string())),
    );
    assert!(bindings.has_mode("move"));
    assert!(bindings.has_mode(DEFAULT_MODE));
    assert_eq!(bindings.broken(), Vec::new());
    assert_eq!(bindings.buttons().len(), 3);
}

#[test]
fn a_mode_without_a_way_back_or_a_way_to_nowhere_is_broken() {
    let mut trapped = Bindings::buttons_only(LOGO);
    trapped.bind("move", key(letter(b'h'), 0, Action::Move(Dir::Left)));
    assert_eq!(
        trapped.broken(),
        vec![Broken::NoWayBack {
            mode: "move".to_string()
        }]
    );
    let mut nowhere = Bindings::buttons_only(LOGO);
    nowhere.bind(
        DEFAULT_MODE,
        key(letter(b'm'), LOGO, Action::Mode("one".to_string())),
    );
    nowhere.bind(
        DEFAULT_MODE,
        key(letter(b'n'), LOGO, Action::Mode("two".to_string())),
    );
    let broken = nowhere.broken();
    assert_eq!(broken.len(), 2, "{broken:?}");
    assert!(broken.iter().any(|why| why.to_string().contains("`one`")));
    assert!(broken.iter().any(|why| why.to_string().contains("`two`")));
    let mut empty = Bindings::buttons_only(LOGO);
    empty.add_mode("move");
    assert_eq!(empty.broken().len(), 1);
    assert_eq!(Bindings::i3(LOGO, terminal()).broken(), Vec::new());
}

#[test]
fn a_cycle_of_modes_must_lead_back_to_the_default() {
    let to = |name: &str| Action::Mode(name.to_string());
    let mut closed = Bindings::buttons_only(LOGO);
    closed.bind(DEFAULT_MODE, key(letter(b'a'), LOGO, to("a")));
    closed.bind("a", key(KEY_ESCAPE, 0, to("b")));
    closed.bind("b", key(KEY_ESCAPE, 0, to("a")));
    assert_eq!(
        closed.broken(),
        vec![
            Broken::NoWayBack {
                mode: "a".to_string()
            },
            Broken::NoWayBack {
                mode: "b".to_string()
            }
        ]
    );
    let mut open = closed.clone();
    open.bind("b", key(letter(b'q'), 0, to(DEFAULT_MODE)));
    assert_eq!(open.broken(), Vec::new());
}
