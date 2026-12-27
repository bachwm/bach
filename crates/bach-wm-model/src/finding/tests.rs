use super::*;
use crate::keys::Way;
use crate::keys::{
    Act, Action, KEY_0, KEY_DOWN, KEY_ESCAPE, KEY_LEFT, KEY_RETURN, KEY_RIGHT, Key, LOGO,
    OVERVIEW_MODE, SHIFT,
};
use crate::tests::{o, open, press, round, vim_keys, w, wm};
use crate::{Render, Settings};

const APPS: [(u32, &str, &str); 5] = [
    (1, "kitty", "notes.md"),
    (1, "google-chrome", "Bach, a crab canon"),
    (2, "org.telegram.desktop", "Chats"),
    (3, "kitty", "cargo test"),
    (3, "code", "main.rs"),
];

fn full() -> Wm {
    let mut wm = wm();
    for (at, (number, app, title)) in (1..).zip(APPS) {
        press(&mut wm, KEY_0 + number, LOGO);
        open(&mut wm, at);
        wm.window_app_id(w(at), Some(app.to_string()));
        wm.window_title(w(at), Some(title.to_string()));
    }
    press(&mut wm, KEY_0 + 2, LOGO);
    wm.act(Action::Overview);
    round(&mut wm);
    wm
}

fn types(wm: &mut Wm, text: &str) {
    for typed in text.chars() {
        wm.typed(Typed::Letter { typed, latin: None }, BTreeMap::new);
    }
}

fn hits(wm: &mut Wm, keysym: u32) {
    let bindings = &wm.settings().bindings;
    let mut keys = bindings.keys();
    let key = keys.find(|(id, _, key)| bindings.is_of_overview(*id) && key.keysym == keysym);
    let id = key.unwrap().0;
    drop(keys);
    wm.key_pressed(id);
}

fn stands(wm: &Wm) -> (Option<u32>, Option<WindowId>, Option<usize>) {
    let finding = wm.finding().unwrap();
    (wm.in_view(), wm.focused_window(), finding.found)
}

fn unlit(render: &Render) -> Vec<(WindowId, u32)> {
    render.dimmings.clone()
}

#[test]
fn typing_goes_to_the_window_whose_app_or_title_begins_with_it() {
    let mut wm = full();
    assert_eq!(stands(&wm), (Some(2), Some(w(3)), None));
    types(&mut wm, "c");
    assert_eq!(stands(&wm), (Some(2), Some(w(3)), Some(4)));
    types(&mut wm, "a");
    assert_eq!(stands(&wm), (Some(1), Some(w(2)), Some(2)));
    types(&mut wm, "r");
    assert_eq!(stands(&wm), (Some(3), Some(w(4)), Some(1)));
    for text in ["google chr", "CHROME GOOGLE", "google-chrome", "crab bach"] {
        let mut wm = full();
        types(&mut wm, text);
        assert_eq!(stands(&wm), (Some(1), Some(w(2)), Some(1)), "{text}");
    }
    let mut wm = full();
    types(&mut wm, "ello");
    assert_eq!(stands(&wm).2, Some(0));
}

#[test]
fn a_window_that_fits_keeps_the_focus_though_another_begins_with_what_is_typed() {
    let mut wm = full();
    wm.window_title(w(3), Some("myeditor".to_string()));
    wm.window_title(w(5), Some("editor".to_string()));
    types(&mut wm, "edit");
    assert_eq!(stands(&wm), (Some(2), Some(w(3)), Some(2)));
}

#[test]
fn keys_with_the_modifier_go_on_as_without_a_search() {
    let mut wm = full();
    types(&mut wm, "notes");
    round(&mut wm);
    assert_eq!(stands(&wm), (Some(1), Some(w(1)), Some(1)));
    for (action, wanted) in [
        (Act::OverviewStep(Dir::Right), 1),
        (Action::Focus(Dir::Right).into(), 2),
    ] {
        wm.act(action);
        round(&mut wm);
        round(&mut wm);
        assert_eq!(wm.focused_window(), Some(w(wanted)));
    }
    hits(&mut wm, KEY_RETURN);
    assert!(!wm.is_open());
    assert_eq!(wm.focused_window(), Some(w(2)));
    let mut wm = full();
    hits(&mut wm, KEY_DOWN);
    assert_eq!(wm.in_view(), Some(3));
}

#[test]
fn a_window_that_no_longer_fits_gives_the_focus_to_one_that_does() {
    for closes in [false, true] {
        let mut wm = full();
        types(&mut wm, "kitty");
        round(&mut wm);
        assert_eq!(stands(&wm), (Some(1), Some(w(1)), Some(2)));
        if closes {
            wm.window_closed(w(1));
        } else {
            wm.window_app_id(w(1), Some("mail".to_string()));
        }
        let (manage, _) = round(&mut wm);
        assert_eq!(manage.focus, Some(Some(w(4))));
        assert_eq!(stands(&wm), (Some(3), Some(w(4)), Some(1)));
        wm.window_app_id(w(4), Some("mail".to_string()));
        let (manage, _) = round(&mut wm);
        assert_eq!(manage.focus, Some(None));
        wm.window_title(w(3), Some("kitty".to_string()));
        let (manage, _) = round(&mut wm);
        assert_eq!(manage.focus, Some(Some(w(3))));
    }
}

#[test]
fn enter_right_after_a_title_changed_goes_to_a_window_that_fits() {
    let mut wm = full();
    types(&mut wm, "kitty");
    round(&mut wm);
    wm.window_app_id(w(1), Some("mail".to_string()));
    hits(&mut wm, KEY_RETURN);
    assert!(!wm.is_open());
    assert_eq!((wm.in_view(), wm.focused_window()), (Some(3), Some(w(4))));
}

#[test]
fn a_new_window_that_alone_fits_is_chosen_under_a_fullscreen_one_too() {
    let mut wm = full();
    wm.act(Action::Fullscreen);
    types(&mut wm, "docs");
    round(&mut wm);
    assert_eq!(stands(&wm), (Some(2), Some(w(3)), Some(0)));
    wm.window_opened(w(6));
    wm.window_title(w(6), Some("docs".to_string()));
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, Some(Some(w(3))));
    assert_eq!(wm.chosen(), Some(w(6)));
    hits(&mut wm, KEY_RETURN);
    assert_eq!(wm.focused_window(), Some(w(6)));
}

#[test]
fn only_the_windows_that_fit_stay_lit_until_the_search_ends() {
    let mut wm = full();
    types(&mut wm, "kitty");
    let (_, render) = round(&mut wm);
    let dark = [2, 3, 5].map(|id| (w(id), UNLIT));
    assert_eq!(unlit(&render), dark);
    let tags = wm.tags().unwrap().windows;
    let mut lit: Vec<_> = tags.iter().filter(|tag| tag.lit).collect();
    lit.sort_by_key(|tag| tag.window);
    assert_eq!(
        lit.iter()
            .map(|tag| (tag.window, tag.here))
            .collect::<Vec<_>>(),
        [(w(1), true), (w(4), false)]
    );
    hits(&mut wm, KEY_ESCAPE);
    assert!(wm.is_open());
    let (_, render) = round(&mut wm);
    assert_eq!(unlit(&render), dark.map(|(id, _)| (id, 0)));
    assert_eq!(stands(&wm), (Some(1), Some(w(1)), None));
    hits(&mut wm, KEY_ESCAPE);
    assert!(!wm.is_open());
    assert_eq!(wm.finding(), None);
}

#[test]
fn a_window_that_its_settings_dim_more_stays_that_dark() {
    let mut wm = full();
    let mut settings = wm.settings().clone();
    settings.look.dimming = 90;
    wm.settings_changed(settings);
    round(&mut wm);
    types(&mut wm, "telegram");
    let (_, render) = round(&mut wm);
    assert_eq!(unlit(&render), []);
}

#[test]
fn arrows_go_round_through_the_windows_that_fit_and_enter_goes_there() {
    let mut wm = full();
    types(&mut wm, "kitty");
    assert_eq!(wm.focused_window(), Some(w(1)));
    for (key, wanted) in [
        (KEY_RIGHT, 4),
        (KEY_DOWN, 1),
        (KEY_LEFT, 4),
        (KEY_LEFT, 1),
        (KEY_DOWN, 4),
    ] {
        hits(&mut wm, key);
        assert_eq!(wm.focused_window(), Some(w(wanted)));
    }
    hits(&mut wm, KEY_RETURN);
    assert!(!wm.is_open());
    assert_eq!((wm.in_view(), wm.focused_window()), (Some(3), Some(w(4))));
}

#[test]
fn when_nothing_fits_no_window_has_the_keyboard_and_enter_goes_nowhere() {
    let mut wm = full();
    types(&mut wm, "xyz");
    let (manage, render) = round(&mut wm);
    assert_eq!(manage.focus, Some(None));
    assert_eq!(render.dimmings.len(), 5);
    assert_eq!(stands(&wm), (Some(2), Some(w(3)), Some(0)));
    assert!(!wm.tags().unwrap().windows.iter().any(|tag| tag.here));
    for key in [KEY_RIGHT, KEY_LEFT, KEY_RETURN] {
        hits(&mut wm, key);
        assert!(wm.is_open());
        assert_eq!(wm.focused_window(), Some(w(3)));
    }
    for _ in 0..4 {
        wm.typed(Typed::Backspace, BTreeMap::new);
    }
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, Some(Some(w(3))));
    assert_eq!(wm.finding().unwrap().text, "");
}

#[test]
fn the_letters_of_another_layout_count_as_those_on_the_keys_too() {
    let mut wm = full();
    for (typed, latin) in [('л', 'k'), ('ш', 'i'), ('е', 't')] {
        let latin = Some(latin);
        wm.typed(Typed::Letter { typed, latin }, BTreeMap::new);
    }
    let finding = wm.finding().unwrap();
    let texts = (finding.text.as_str(), finding.keys.as_str());
    assert_eq!((texts, finding.found), (("лше", "kit"), Some(2)));
    wm.window_title(w(5), Some("лшеша".to_string()));
    assert_eq!(wm.finding().unwrap().found, Some(3));
}

#[test]
fn a_terminal_is_found_by_the_program_that_runs_in_it() {
    let mut wm = full();
    let runs = || BTreeMap::from([(w(4), "claude".to_string())]);
    for typed in "clau".chars() {
        wm.typed(Typed::Letter { typed, latin: None }, runs);
    }
    assert_eq!(stands(&wm), (Some(3), Some(w(4)), Some(1)));
}

#[test]
fn a_window_under_a_fullscreen_one_is_found_and_comes_up_only_with_enter() {
    let mut wm = full();
    press(&mut wm, KEY_0 + 1, LOGO);
    wm.act(Action::Fullscreen);
    let over = wm.focused_window().unwrap();
    let (under, text) = if over == w(1) {
        (w(2), "crab")
    } else {
        (w(1), "notes")
    };
    press(&mut wm, KEY_0 + 2, LOGO);
    types(&mut wm, text);
    assert_eq!(stands(&wm), (Some(1), Some(over), Some(1)));
    assert!(wm.is_fullscreen(over));
    round(&mut wm);
    let tags = wm.tags().unwrap().windows;
    let here: Vec<_> = tags.iter().filter(|tag| tag.here).collect();
    assert_eq!(here.first().map(|tag| tag.window), Some(under));
    hits(&mut wm, KEY_RETURN);
    assert_eq!(wm.focused_window(), Some(under));
    assert!(!wm.is_fullscreen(over));
}

#[test]
fn a_search_begins_empty_and_only_in_the_overview_and_is_no_longer_than_the_field() {
    let mut wm = full();
    types(&mut wm, " \n");
    assert_eq!(wm.finding().unwrap().text, "");
    types(&mut wm, &"a b".repeat(LONGEST));
    let finding = wm.finding().unwrap();
    assert_eq!(finding.text.chars().count(), LONGEST);
    assert_eq!(finding.on, o(1));
    wm.act(Action::Overview);
    round(&mut wm);
    types(&mut wm, "kitty");
    assert_eq!(wm.finding(), None);
    wm.act(Action::Overview);
    assert_eq!(wm.finding().unwrap().text, "");
}

#[test]
fn a_plain_letter_of_a_mode_is_typed_while_the_overview_is_open() {
    let mut settings = Settings::i3(vec!["true".to_string()]);
    let plain = |keysym| Key {
        keysym,
        modifiers: 0,
        action: Action::Close.into(),
        repeat: false,
    };
    let (letter, play) = (0x61, 0x1008_ff14);
    for key in [plain(letter), plain(play)] {
        settings.bindings.bind(crate::keys::DEFAULT_MODE, key);
    }
    let bindings = settings.bindings;
    let on: Vec<_> = bindings
        .while_open(crate::keys::DEFAULT_MODE, true)
        .collect();
    let bound = |keysym| {
        let mut keys = bindings.keys();
        keys.any(|(id, _, key)| key.keysym == keysym && key.modifiers == 0 && on.contains(&id))
    };
    assert!(!bound(letter));
    assert!(bound(play));
}

fn with_vim_keys() -> Wm {
    let mut wm = full();
    wm.act(Action::Overview);
    let mut settings = wm.settings().clone();
    for key in vim_keys() {
        settings.bindings.bind(OVERVIEW_MODE, key);
    }
    wm.settings_changed(settings);
    wm.act(Action::Overview);
    round(&mut wm);
    wm
}

fn has(wm: &Wm, letter: char, modifiers: u32) -> bool {
    let bindings = &wm.settings().bindings;
    let mut keys = bindings.keys();
    keys.any(|(id, _, key)| {
        wm.keys_enabled.contains(&id)
            && key.keysym == u32::from(letter)
            && key.modifiers == modifiers
    })
}

#[test]
fn letters_with_an_action_do_it_until_a_search_begins() {
    let mut wm = with_vim_keys();
    assert!(wm.finding().unwrap().waits);
    types(&mut wm, "kitty");
    assert_eq!(stands(&wm), (Some(2), Some(w(3)), None));
    assert!(has(&wm, 'j', 0) && has(&wm, 'n', SHIFT));
    hits(&mut wm, u32::from('k'));
    assert_eq!(wm.in_view(), Some(1));
    hits(&mut wm, u32::from('j'));
    assert_eq!(wm.in_view(), Some(2));

    hits(&mut wm, u32::from('/'));
    round(&mut wm);
    assert!(!wm.finding().unwrap().waits);
    assert!(!has(&wm, 'j', 0) && !has(&wm, 'n', SHIFT) && !has(&wm, '/', 0));
    assert!(has(&wm, 'o', LOGO));
    types(&mut wm, "kitty");
    assert_eq!(stands(&wm), (Some(1), Some(w(1)), Some(2)));
    hits(&mut wm, KEY_RETURN);
    assert!(!wm.is_open());
    assert_eq!(wm.focused_window(), Some(w(1)));
}

#[test]
fn escape_ends_the_typing_and_keeps_what_was_found_for_the_keys_of_the_next_match() {
    let mut wm = with_vim_keys();
    hits(&mut wm, u32::from('/'));
    types(&mut wm, "kitty");
    hits(&mut wm, KEY_ESCAPE);
    round(&mut wm);
    let finding = wm.finding().unwrap();
    assert_eq!((finding.text.as_str(), finding.waits), ("kitty", true));
    assert!(has(&wm, 'n', 0));
    for (way, wanted) in [
        (Way::Next, 4),
        (Way::Next, 1),
        (Way::Previous, 4),
        (Way::Previous, 1),
    ] {
        wm.act(Action::Search(Some(way)));
        assert_eq!(wm.focused_window(), Some(w(wanted)));
    }
    hits(&mut wm, u32::from('l'));
    assert_eq!(wm.focused_window(), Some(w(2)));
    hits(&mut wm, u32::from('/'));
    assert_eq!(wm.finding().unwrap().text, "");
    hits(&mut wm, KEY_ESCAPE);
    assert!(wm.is_open());
    hits(&mut wm, KEY_ESCAPE);
    assert!(!wm.is_open());
}

#[test]
fn escape_after_a_search_that_found_nothing_forgets_it() {
    let mut wm = with_vim_keys();
    hits(&mut wm, u32::from('/'));
    types(&mut wm, "xyz");
    hits(&mut wm, KEY_ESCAPE);
    let (manage, _) = round(&mut wm);
    assert_eq!(manage.focus, None);
    assert_eq!(wm.finding().unwrap().found, None);
    hits(&mut wm, u32::from('k'));
    hits(&mut wm, KEY_RETURN);
    assert_eq!((wm.is_open(), wm.in_view()), (false, Some(1)));
}

#[test]
fn a_search_from_outside_opens_the_overview_and_types_at_once() {
    let mut wm = with_vim_keys();
    wm.act(Action::Overview);
    assert!(!wm.is_open());
    wm.act(Action::Search(Some(Way::Next)));
    assert!(!wm.is_open());
    wm.act(Action::Search(None));
    types(&mut wm, "crab");
    assert_eq!(stands(&wm), (Some(1), Some(w(2)), Some(1)));
}

#[test]
fn keys_that_type_nothing_leave_typing_as_it_is() {
    let mut bindings = Settings::i3(vec!["true".to_string()]).bindings;
    let key = |keysym, modifiers| Key {
        keysym,
        modifiers,
        action: Action::Overview.into(),
        repeat: false,
    };
    bindings.bind(OVERVIEW_MODE, key(crate::keys::KEY_TAB, 0));
    bindings.bind(OVERVIEW_MODE, key(u32::from('n'), LOGO));
    assert!(!bindings.search_waits());
    bindings.bind(OVERVIEW_MODE, key(u32::from('n'), SHIFT));
    assert!(bindings.search_waits());
    assert!(bindings.unbind(OVERVIEW_MODE, u32::from('n'), SHIFT));
    assert!(!bindings.search_waits());
    assert!(!bindings.has_mode(OVERVIEW_MODE));
}

#[test]
fn a_key_with_the_modifier_does_in_the_overview_what_is_bound_there_and_typing_goes_on() {
    let mut wm = full();
    let mut settings = wm.settings().clone();
    let next = Key {
        keysym: u32::from('j'),
        modifiers: LOGO,
        action: Action::Search(Some(Way::Next)).into(),
        repeat: false,
    };
    settings.bindings.bind(OVERVIEW_MODE, next);
    wm.settings_changed(settings);
    round(&mut wm);
    types(&mut wm, "kitty");
    round(&mut wm);
    let of_j = |wm: &Wm| -> Vec<Act> {
        let bindings = &wm.settings().bindings;
        let keys = bindings.keys().filter(|(id, _, key)| {
            wm.keys_enabled.contains(id) && (key.keysym, key.modifiers) == (u32::from('j'), LOGO)
        });
        keys.map(|(_, _, key)| key.action.clone()).collect()
    };
    assert_eq!(of_j(&wm), [Action::Search(Some(Way::Next)).into()]);
    hits(&mut wm, u32::from('j'));
    assert_eq!(wm.focused_window(), Some(w(4)));
    wm.act(Action::Overview);
    round(&mut wm);
    assert_eq!(of_j(&wm), [Action::Focus(Dir::Left).into()]);
}

#[test]
fn letters_change_what_they_do_with_the_settings_while_the_overview_stays_open() {
    let mut wm = with_vim_keys();
    let vim = wm.settings().clone();
    let mut plain = vim.clone();
    plain.bindings = Settings::i3(vec!["true".to_string()]).bindings;
    wm.settings_changed(plain.clone());
    round(&mut wm);
    types(&mut wm, "kitty");
    assert_eq!(stands(&wm), (Some(1), Some(w(1)), Some(2)));
    wm.settings_changed(vim);
    round(&mut wm);
    let finding = wm.finding().unwrap();
    assert_eq!((finding.text.as_str(), finding.waits), ("kitty", true));
    assert!(has(&wm, 'j', 0));
    hits(&mut wm, u32::from('/'));
    types(&mut wm, "crab");
    wm.settings_changed(plain);
    round(&mut wm);
    types(&mut wm, "x");
    let finding = wm.finding().unwrap();
    assert_eq!((finding.text.as_str(), finding.waits), ("crabx", false));
}

#[test]
fn escape_also_ends_a_search_that_was_asked_for_where_letters_type_anyway() {
    let mut wm = full();
    wm.act(Action::Search(None));
    types(&mut wm, "kitty");
    hits(&mut wm, KEY_ESCAPE);
    assert!(wm.is_open());
    let mut settings = wm.settings().clone();
    for key in vim_keys() {
        settings.bindings.bind(OVERVIEW_MODE, key);
    }
    wm.settings_changed(settings);
    round(&mut wm);
    assert!(wm.finding().unwrap().waits && has(&wm, 'j', 0));
}
