use super::*;

const KB: DeviceId = DeviceId(1);
const KB2: DeviceId = DeviceId(2);
const B1: BindingId = BindingId(1);
const B2: BindingId = BindingId(2);

const Q: u32 = 0x71;
const UPPER_Q: u32 = 0x51;
const RETURN: u32 = 0xff0d;
const CYRILLIC_SHORTI: u32 = 0x6ca;
const HEBREW_SLASH: u32 = 0x2f;

const KEY_Q: u32 = 16;
const KEY_W: u32 = 17;
const KEY_ENTER: u32 = 28;
const KEY_LEFTMETA: u32 = 125;

fn key(code: u32, mods: Mods, syms: &[u32]) -> Struck {
    on(KB, code, mods, 0, syms)
}

fn on(device: DeviceId, code: u32, mods: Mods, layout: u32, syms: &[u32]) -> Struck {
    let mut all = [None; LAYOUTS];
    for (slot, sym) in all.iter_mut().zip(syms) {
        *slot = Some(*sym);
    }
    Struck {
        device,
        code,
        mods,
        layout,
        syms: all,
        modifier: false,
    }
}

fn enabled(bindings: &mut Bindings, id: BindingId, sym: u32, mods: Mods) {
    assert_eq!(bindings.bind(id, sym, mods), Ok(()));
    assert_eq!(bindings.stage(id, Change::Enabled(true)), Ok(()));
    bindings.land();
}

fn super_q() -> Bindings {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, Q, Mods::LOGO);
    bindings
}

#[test]
fn a_new_binding_fires_only_once_enabled_in_a_round() {
    let mut bindings = Bindings::new();
    assert_eq!(bindings.bind(B1, Q, Mods::LOGO), Ok(()));
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::App);
    assert_eq!(bindings.stage(B1, Change::Enabled(true)), Ok(()));
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(1)),
        Heard::App
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::App);
    bindings.land();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(2)),
        Heard::Pressed(B1)
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Released(B1));
}

#[test]
fn modifiers_must_match_exactly() {
    let mut bindings = super_q();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::NONE, &[Q]), Time(0)),
        Heard::App
    );
    bindings.release(KB, KEY_Q);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO.with(Mods::SHIFT), &[Q]), Time(0)),
        Heard::App
    );
    bindings.release(KB, KEY_Q);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::held(64 | 2 | 16), &[Q]), Time(0)),
        Heard::Pressed(B1)
    );
}

#[test]
fn an_upper_case_letter_binds_its_key() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, UPPER_Q, Mods::LOGO.with(Mods::SHIFT));
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO.with(Mods::SHIFT), &[Q]), Time(0)),
        Heard::Pressed(B1)
    );
}

#[test]
fn the_release_goes_where_the_press_went_whatever_the_modifiers_do() {
    let mut bindings = super_q();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::Pressed(B1)
    );
    assert_eq!(bindings.stage(B1, Change::Enabled(false)), Ok(()));
    bindings.land();
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Released(B1));
}

#[test]
fn a_key_the_app_heard_is_released_to_the_app_even_once_bound() {
    let mut bindings = Bindings::new();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
    enabled(&mut bindings, B1, Q, Mods::LOGO);
    assert_eq!(bindings.release(KB, KEY_Q), Heard::App);
}

#[test]
fn a_destroyed_binding_swallows_its_release() {
    let mut bindings = super_q();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.unbind(B1);
    assert_eq!(bindings.broken(), None);
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Swallowed);
}

#[test]
fn a_dropped_window_manager_takes_its_bindings_and_swallows_their_releases() {
    let mut bindings = super_q();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.stage_eat(true);
    bindings.reset();
    assert!(bindings.is_empty());
    assert_eq!(bindings.broken(), None);
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Swallowed);
    bindings.land();
    assert!(!bindings.eating());
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(1)),
        Heard::App
    );
}

#[test]
fn enabling_one_set_and_disabling_another_swaps_them_in_one_round() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, Q, Mods::LOGO);
    assert_eq!(bindings.bind(B2, Q, Mods::NONE), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Enabled(false)), Ok(()));
    assert_eq!(bindings.stage(B2, Change::Enabled(true)), Ok(()));
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::NONE, &[Q]), Time(0)),
        Heard::App
    );
    bindings.release(KB, KEY_Q);
    bindings.land();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::NONE, &[Q]), Time(0)),
        Heard::Pressed(B2)
    );
    bindings.release(KB, KEY_Q);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
}

#[test]
fn the_last_change_staged_in_a_round_wins() {
    let mut bindings = Bindings::new();
    assert_eq!(bindings.bind(B1, Q, Mods::LOGO), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Enabled(true)), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Enabled(false)), Ok(()));
    bindings.land();
    assert_eq!(
        bindings.binding(B1).map(|binding| binding.enabled),
        Some(false)
    );
}

#[test]
fn the_binding_made_first_wins_a_tie() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B2, Q, Mods::LOGO);
    enabled(&mut bindings, B1, Q, Mods::LOGO);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::Pressed(B2)
    );
    bindings.release(KB, KEY_Q);
    assert_eq!(
        bindings.press(on(KB, KEY_Q, Mods::LOGO, 1, &[Q, CYRILLIC_SHORTI]), Time(0)),
        Heard::Pressed(B2)
    );
}

#[test]
fn punctuation_in_another_layout_does_not_hide_its_latin_letter() {
    let mut bindings = super_q();
    assert_eq!(
        bindings.press(
            on(
                KB,
                KEY_Q,
                Mods::LOGO,
                2,
                &[HEBREW_SLASH, Q, CYRILLIC_SHORTI]
            ),
            Time(0)
        ),
        Heard::Pressed(B1)
    );
}

#[test]
fn a_binding_matches_the_latin_letter_of_another_layout() {
    let mut bindings = super_q();
    assert_eq!(
        bindings.press(on(KB, KEY_Q, Mods::LOGO, 1, &[Q, CYRILLIC_SHORTI]), Time(0)),
        Heard::Pressed(B1)
    );
}

#[test]
fn the_active_layout_beats_the_latin_fallback() {
    let mut bindings = super_q();
    enabled(&mut bindings, B2, CYRILLIC_SHORTI, Mods::LOGO);
    assert_eq!(
        bindings.press(on(KB, KEY_Q, Mods::LOGO, 1, &[Q, CYRILLIC_SHORTI]), Time(0)),
        Heard::Pressed(B2)
    );
}

#[test]
fn a_latin_symbol_in_the_active_layout_takes_no_fallback() {
    let mut bindings = super_q();
    assert_eq!(
        bindings.press(on(KB, KEY_Q, Mods::LOGO, 1, &[Q, HEBREW_SLASH]), Time(0)),
        Heard::App
    );
}

#[test]
fn a_pinned_binding_matches_only_its_layout() {
    let mut bindings = Bindings::new();
    assert_eq!(bindings.bind(B1, CYRILLIC_SHORTI, Mods::LOGO), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Layout(Some(1))), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Enabled(true)), Ok(()));
    bindings.land();
    assert_eq!(
        bindings.press(on(KB, KEY_Q, Mods::LOGO, 0, &[Q, CYRILLIC_SHORTI]), Time(0)),
        Heard::Pressed(B1)
    );
    bindings.release(KB, KEY_Q);
    enabled(&mut bindings, B2, Q, Mods::LOGO);
    assert_eq!(bindings.stage(B2, Change::Layout(Some(1))), Ok(()));
    bindings.land();
    assert_eq!(
        bindings.press(on(KB, KEY_W, Mods::LOGO, 1, &[0x77, 0x6c3]), Time(0)),
        Heard::App
    );
}

#[test]
fn a_pinned_layout_the_keyboard_lacks_never_matches() {
    let mut bindings = Bindings::new();
    assert_eq!(bindings.bind(B1, Q, Mods::LOGO), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Layout(Some(u32::MAX))), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Enabled(true)), Ok(()));
    bindings.land();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
}

#[test]
fn modifier_keys_go_to_the_app() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, 0xffeb, Mods::NONE);
    let mut meta = key(KEY_LEFTMETA, Mods::NONE, &[0xffeb]);
    meta.modifier = true;
    assert_eq!(bindings.press(meta, Time(0)), Heard::App);
    assert_eq!(bindings.release(KB, KEY_LEFTMETA), Heard::App);
}

#[test]
fn no_binding_fires_while_locked() {
    let mut bindings = super_q();
    bindings.set_locked(true);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::App);
    bindings.set_locked(false);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::Pressed(B1)
    );
}

const MUTE: u32 = 0x1008_ff12;
const KEY_MUTE: u32 = 113;

fn works_while_locked(bindings: &mut Bindings, id: BindingId) {
    assert_eq!(bindings.stage(id, Change::WhileLocked(true)), Ok(()));
    bindings.land();
}

#[test]
fn only_a_binding_that_works_while_locked_fires_then_also_behind_one_made_first() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, MUTE, Mods::NONE);
    enabled(&mut bindings, B2, MUTE, Mods::NONE);
    works_while_locked(&mut bindings, B2);
    let mute = key(KEY_MUTE, Mods::NONE, &[MUTE]);
    assert_eq!(bindings.press(mute, Time(0)), Heard::Pressed(B1));
    assert_eq!(bindings.release(KB, KEY_MUTE), Heard::Released(B1));
    bindings.set_locked(true);
    assert_eq!(bindings.press(mute, Time(0)), Heard::Pressed(B2));
    assert_eq!(bindings.release(KB, KEY_MUTE), Heard::Released(B2));
    let with_shift = key(KEY_MUTE, Mods::SHIFT, &[MUTE]);
    assert_eq!(bindings.press(with_shift, Time(0)), Heard::App);
    assert_eq!(bindings.release(KB, KEY_MUTE), Heard::App);
    assert_eq!(bindings.stage(B2, Change::WhileLocked(false)), Ok(()));
    bindings.land();
    assert_eq!(bindings.press(mute, Time(0)), Heard::App);
}

#[test]
fn a_key_that_works_while_locked_is_released_where_it_was_pressed_and_repeats_on_neither_side() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, MUTE, Mods::NONE);
    works_while_locked(&mut bindings, B1);
    assert_eq!(bindings.stage(B1, Change::Repeat(true)), Ok(()));
    bindings.land();
    let mute = key(KEY_MUTE, Mods::NONE, &[MUTE]);
    for locked in [true, false] {
        assert_eq!(bindings.press(mute, Time(0)), Heard::Pressed(B1));
        assert!(bindings.deadline().is_some());
        bindings.set_locked(!locked);
        assert!(bindings.deadline().is_some(), "nothing changed");
        assert_eq!(bindings.broken(), None);
        bindings.set_locked(locked);
        assert_eq!(bindings.deadline(), None);
        assert_eq!(bindings.release(KB, KEY_MUTE), Heard::Released(B1));
    }
}

#[test]
fn a_key_that_works_while_locked_leaves_the_eating_for_later() {
    let mut bindings = Bindings::new();
    enabled(&mut bindings, B1, MUTE, Mods::NONE);
    works_while_locked(&mut bindings, B1);
    bindings.stage_eat(true);
    bindings.land();
    bindings.set_locked(true);
    let mute = key(KEY_MUTE, Mods::NONE, &[MUTE]);
    assert_eq!(bindings.press(mute, Time(0)), Heard::Pressed(B1));
    assert_eq!(bindings.release(KB, KEY_MUTE), Heard::Released(B1));
    assert!(bindings.eating());
}

#[test]
fn the_next_key_is_eaten_once_asked() {
    let mut bindings = super_q();
    bindings.stage_eat(true);
    assert_eq!(
        bindings.press(key(KEY_W, Mods::NONE, &[0x77]), Time(0)),
        Heard::App
    );
    bindings.release(KB, KEY_W);
    bindings.land();
    assert!(bindings.eating());
    let mut meta = key(KEY_LEFTMETA, Mods::NONE, &[0xffeb]);
    meta.modifier = true;
    assert_eq!(bindings.press(meta, Time(0)), Heard::App);
    assert_eq!(
        bindings.press(key(KEY_W, Mods::LOGO, &[0x77]), Time(0)),
        Heard::AteUnbound
    );
    assert_eq!(bindings.release(KB, KEY_W), Heard::Swallowed);
    assert!(!bindings.eating());
    assert_eq!(
        bindings.press(key(KEY_W, Mods::LOGO, &[0x77]), Time(0)),
        Heard::App
    );
}

#[test]
fn a_bound_key_ends_the_eating_as_an_ordinary_press() {
    let mut bindings = super_q();
    bindings.stage_eat(true);
    bindings.land();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::Pressed(B1)
    );
    assert!(!bindings.eating());
}

#[test]
fn a_cancel_in_the_same_round_wins() {
    let mut bindings = super_q();
    bindings.stage_eat(true);
    bindings.stage_eat(false);
    bindings.land();
    assert!(!bindings.eating());
}

#[test]
fn the_lock_keeps_the_eating_for_later() {
    let mut bindings = super_q();
    bindings.stage_eat(true);
    bindings.land();
    bindings.set_locked(true);
    assert_eq!(
        bindings.press(key(KEY_W, Mods::NONE, &[0x77]), Time(0)),
        Heard::App
    );
    assert!(bindings.eating());
}

fn repeating() -> Bindings {
    let mut bindings = super_q();
    assert_eq!(bindings.stage(B1, Change::Repeat(true)), Ok(()));
    bindings.land();
    bindings.set_rate(300, 20);
    bindings
}

#[test]
fn a_held_binding_repeats_at_the_keyboard_rate_when_asked() {
    let mut bindings = repeating();
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(1_000)),
        Heard::Pressed(B1)
    );
    assert_eq!(bindings.deadline(), Some(Time(1_300)));
    assert_eq!(bindings.tick(Time(1_299)), None);
    assert_eq!(bindings.tick(Time(1_300)), Some(Heard::Repeated(B1)));
    assert_eq!(bindings.deadline(), Some(Time(1_350)));
    assert_eq!(bindings.tick(Time(1_349)), None);
    assert_eq!(bindings.tick(Time(1_350)), Some(Heard::Repeated(B1)));
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Released(B1));
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.tick(Time(5_000)), None);
}

#[test]
fn a_late_tick_repeats_once_and_not_in_a_burst() {
    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    assert_eq!(bindings.tick(Time(2_000)), Some(Heard::Repeated(B1)));
    assert_eq!(bindings.tick(Time(2_000)), None);
    assert_eq!(bindings.deadline(), Some(Time(2_050)));
}

#[test]
fn a_binding_repeats_only_when_asked() {
    let mut bindings = super_q();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.tick(Time(5_000)), None);
}

#[test]
fn another_key_stops_the_repeat_and_a_modifier_does_not() {
    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    let mut shift = key(42, Mods::LOGO, &[0xffe1]);
    shift.modifier = true;
    bindings.press(shift, Time(10));
    assert!(bindings.deadline().is_some());
    bindings.press(key(KEY_W, Mods::LOGO, &[0x77]), Time(20));
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Released(B1));
}

#[test]
fn disabling_destroying_or_locking_stops_the_repeat() {
    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    assert_eq!(bindings.stage(B1, Change::Enabled(false)), Ok(()));
    assert!(bindings.deadline().is_some());
    bindings.land();
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.broken(), None);

    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    assert_eq!(bindings.stage(B1, Change::Repeat(false)), Ok(()));
    bindings.land();
    assert_eq!(bindings.deadline(), None);

    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.unbind(B1);
    assert_eq!(bindings.deadline(), None);

    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.set_locked(true);
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.broken(), None);
}

#[test]
fn a_rate_of_zero_never_repeats() {
    let mut bindings = repeating();
    bindings.set_rate(300, 0);
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    assert_eq!(bindings.deadline(), None);
    let mut bindings = repeating();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.set_rate(300, 0);
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.tick(Time(10_000)), None);
    assert_eq!(bindings.broken(), None);
}

#[test]
fn a_keyboard_that_goes_releases_its_bindings_and_no_other() {
    let mut bindings = repeating();
    enabled(&mut bindings, B2, RETURN, Mods::LOGO);
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.press(on(KB2, KEY_ENTER, Mods::LOGO, 0, &[RETURN]), Time(0));
    bindings.press(key(KEY_W, Mods::NONE, &[0x77]), Time(0));
    assert_eq!(bindings.device_gone(KB), vec![Heard::Released(B1)]);
    assert_eq!(bindings.deadline(), None);
    assert_eq!(bindings.release(KB2, KEY_ENTER), Heard::Released(B2));
}

#[test]
fn letting_go_of_everything_releases_every_held_binding() {
    let mut bindings = super_q();
    enabled(&mut bindings, B2, RETURN, Mods::LOGO);
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    bindings.press(on(KB2, KEY_ENTER, Mods::LOGO, 0, &[RETURN]), Time(0));
    assert_eq!(
        bindings.release_all(),
        vec![Heard::Released(B1), Heard::Released(B2)]
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::App);
}

#[test]
fn a_second_press_of_a_held_key_is_swallowed() {
    let mut bindings = super_q();
    bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0));
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(1)),
        Heard::Swallowed
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::Released(B1));
}

#[test]
fn too_many_held_keys_go_to_the_app_unbound() {
    let mut bindings = super_q();
    for code in 0..HELD as u32 {
        bindings.press(key(1_000 + code, Mods::NONE, &[0x61]), Time(0));
    }
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
    assert_eq!(bindings.release(KB, KEY_Q), Heard::App);
    assert_eq!(bindings.broken(), None);
}

#[test]
fn the_table_is_bounded_and_ids_are_not_reused() {
    let mut bindings = Bindings::new();
    for id in 0..BINDINGS as u64 {
        assert_eq!(bindings.bind(BindingId(id), Q, Mods::NONE), Ok(()));
    }
    assert_eq!(
        bindings.bind(BindingId(BINDINGS as u64), Q, Mods::NONE),
        Err(Refused::Full)
    );
    assert_eq!(
        bindings.bind(BindingId(0), Q, Mods::NONE),
        Err(Refused::Taken(BindingId(0)))
    );
    assert_eq!(
        bindings.stage(BindingId(5_000), Change::Enabled(true)),
        Err(Refused::Unknown(BindingId(5_000)))
    );
}

#[test]
fn a_destroyed_binding_loses_what_it_staged() {
    let mut bindings = Bindings::new();
    assert_eq!(bindings.bind(B1, Q, Mods::LOGO), Ok(()));
    assert_eq!(bindings.stage(B1, Change::Enabled(true)), Ok(()));
    bindings.unbind(B1);
    assert_eq!(bindings.broken(), None);
    assert_eq!(bindings.bind(B1, Q, Mods::LOGO), Ok(()));
    bindings.land();
    assert_eq!(
        bindings.binding(B1).map(|binding| binding.enabled),
        Some(false)
    );
}

#[test]
fn wire_modifiers_outside_the_list_are_refused() {
    assert_eq!(Mods::wire(64 | 1), Some(Mods::LOGO.with(Mods::SHIFT)));
    assert_eq!(Mods::wire(2), None);
    assert_eq!(Mods::wire(16), None);
    assert_eq!(Mods::wire(256), None);
    assert_eq!(Mods::held(u32::MAX).bits(), 1 | 4 | 8 | 32 | 64 | 128);
}

#[test]
fn only_what_the_window_manager_hears_makes_input_wait() {
    assert!(Heard::Pressed(B1).tells());
    assert!(Heard::Released(B1).tells());
    assert!(Heard::Repeated(B1).tells());
    assert!(Heard::AteUnbound.tells());
    assert!(!Heard::App.tells());
    assert!(!Heard::Swallowed.tells());
}

const MOUSE: DeviceId = DeviceId(7);
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

fn button_enabled(bindings: &mut Bindings, id: BindingId, button: u32, mods: Mods) {
    assert_eq!(bindings.bind_button(id, button, mods), Ok(()));
    assert_eq!(bindings.stage(id, Change::Enabled(true)), Ok(()));
    bindings.land();
}

#[test]
fn a_click_on_a_bar_reaches_only_bindings_with_modifiers() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    button_enabled(&mut bindings, B2, BTN_LEFT, Mods::NONE);
    let on_a_bar = bindings.click_on_a_bar(MOUSE, BTN_LEFT, Mods::NONE);
    assert_eq!(on_a_bar, Heard::App);
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::App);
    let on_a_bar = bindings.click_on_a_bar(MOUSE, BTN_LEFT, Mods::LOGO);
    assert_eq!(on_a_bar, Heard::Pressed(B1));
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::Released(B1));
    assert_eq!(
        bindings.click(MOUSE, BTN_LEFT, Mods::NONE),
        Heard::Pressed(B2)
    );
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::Released(B2));
    assert_eq!(bindings.broken(), None);
}

#[test]
fn a_button_binding_takes_its_button_with_exactly_its_modifiers() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    assert_eq!(bindings.click(MOUSE, BTN_LEFT, Mods::NONE), Heard::App);
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::App);
    assert_eq!(
        bindings.click(MOUSE, BTN_LEFT, Mods::LOGO.with(Mods::SHIFT)),
        Heard::App
    );
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::App);
    assert_eq!(bindings.click(MOUSE, BTN_RIGHT, Mods::LOGO), Heard::App);
    assert_eq!(bindings.release(MOUSE, BTN_RIGHT), Heard::App);
    assert_eq!(
        bindings.click(MOUSE, BTN_LEFT, Mods::LOGO),
        Heard::Pressed(B1)
    );
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::Released(B1));
    assert_eq!(bindings.broken(), None);
}

#[test]
fn a_button_binding_never_matches_a_key_and_a_key_binding_never_matches_a_button() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, KEY_Q, Mods::LOGO);
    enabled(&mut bindings, B2, BTN_LEFT, Mods::LOGO);
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::LOGO, &[Q]), Time(0)),
        Heard::App
    );
    assert_eq!(bindings.click(MOUSE, BTN_LEFT, Mods::LOGO), Heard::App);
}

#[test]
fn a_button_released_after_its_modifier_or_after_a_disable_still_goes_to_its_binding() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    assert_eq!(
        bindings.click(MOUSE, BTN_LEFT, Mods::LOGO),
        Heard::Pressed(B1)
    );
    assert_eq!(bindings.stage(B1, Change::Enabled(false)), Ok(()));
    bindings.land();
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::Released(B1));
    assert_eq!(bindings.click(MOUSE, BTN_LEFT, Mods::LOGO), Heard::App);
    button_enabled(&mut bindings, B2, BTN_LEFT, Mods::LOGO);
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::App);
}

#[test]
fn no_button_binding_fires_while_locked_and_none_eats_a_button() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    bindings.stage_eat(true);
    bindings.land();
    assert_eq!(bindings.click(MOUSE, BTN_RIGHT, Mods::NONE), Heard::App);
    assert_eq!(bindings.release(MOUSE, BTN_RIGHT), Heard::App);
    bindings.set_locked(true);
    assert_eq!(bindings.click(MOUSE, BTN_LEFT, Mods::LOGO), Heard::App);
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::App);
    works_while_locked(&mut bindings, B1);
    assert_eq!(bindings.click(MOUSE, BTN_LEFT, Mods::LOGO), Heard::App);
    bindings.set_locked(false);
    assert_eq!(bindings.release(MOUSE, BTN_LEFT), Heard::App);
    assert_eq!(
        bindings.press(key(KEY_W, Mods::NONE, &[0x77]), Time(0)),
        Heard::AteUnbound
    );
}

#[test]
fn a_button_binding_held_when_its_mouse_goes_hears_its_release() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    bindings.click(MOUSE, BTN_LEFT, Mods::LOGO);
    assert!(bindings.holds(MOUSE));
    assert_eq!(bindings.device_gone(MOUSE), [Heard::Released(B1)]);
    assert!(!bindings.holds(MOUSE));
}

#[test]
fn the_button_binding_made_first_wins_a_tie() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B2, BTN_LEFT, Mods::LOGO);
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    assert_eq!(
        bindings.click(MOUSE, BTN_LEFT, Mods::LOGO),
        Heard::Pressed(B2)
    );
}

#[test]
fn a_held_button_is_known_whoever_heard_its_press_until_it_is_released() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    assert!(!bindings.clicking());
    bindings.click(MOUSE, BTN_RIGHT, Mods::NONE);
    bindings.click(MOUSE, BTN_LEFT, Mods::LOGO);
    bindings.press(key(KEY_Q, Mods::NONE, &[Q]), Time(0));
    assert!(bindings.clicking());
    bindings.release(MOUSE, BTN_RIGHT);
    assert!(bindings.clicking());
    bindings.release(MOUSE, BTN_LEFT);
    assert!(!bindings.clicking());
    bindings.click(MOUSE, BTN_LEFT, Mods::LOGO);
    bindings.reset();
    assert!(bindings.clicking());
    assert_eq!(bindings.device_gone(MOUSE), []);
    assert!(!bindings.clicking());
    assert_eq!(bindings.broken(), None);
}

#[test]
fn buttons_let_go_at_once_tell_their_bindings_and_leave_the_keys_held() {
    let mut bindings = Bindings::new();
    button_enabled(&mut bindings, B1, BTN_LEFT, Mods::LOGO);
    bindings.click(MOUSE, BTN_LEFT, Mods::LOGO);
    bindings.click(MOUSE, BTN_RIGHT, Mods::NONE);
    bindings.press(key(KEY_Q, Mods::NONE, &[Q]), Time(0));
    assert_eq!(bindings.buttons_go(), [Heard::Released(B1)]);
    assert!(!bindings.clicking());
    assert_eq!(bindings.click(MOUSE, BTN_RIGHT, Mods::NONE), Heard::App);
    assert_eq!(
        bindings.click(MOUSE, BTN_LEFT, Mods::LOGO),
        Heard::Pressed(B1)
    );
    assert_eq!(
        bindings.press(key(KEY_Q, Mods::NONE, &[Q]), Time(1)),
        Heard::Swallowed
    );
    assert_eq!(bindings.broken(), None);
}

fn held(keys: &mut Bindings, mods: Mods) -> Option<Heard> {
    keys.modifiers_are(mods);
    keys.let_go_due()
}

#[test]
fn watched_modifiers_are_told_once_when_the_last_of_them_is_let_go() {
    let mut keys = Bindings::new();
    assert_eq!(held(&mut keys, Mods::NONE), None);
    keys.stage_watch(Mods::ALT.with(Mods::CTRL));
    assert_eq!(held(&mut keys, Mods::CTRL), None);
    keys.land();
    assert_eq!(held(&mut keys, Mods::ALT.with(Mods::SHIFT)), None);
    assert_eq!(held(&mut keys, Mods::CTRL), None);
    assert_eq!(held(&mut keys, Mods::SHIFT), Some(Heard::LetGo));
    assert_eq!(held(&mut keys, Mods::NONE), None);
    assert!(Heard::LetGo.tells());
}

#[test]
fn a_watch_ends_without_a_word_when_it_is_taken_back() {
    let ends: [fn(&mut Bindings); 4] = [
        |keys| {
            keys.stage_watch(Mods::NONE);
            keys.land();
        },
        Bindings::stop_watching,
        Bindings::reset,
        |keys| {
            keys.stage_watch(Mods::LOGO);
            keys.land();
            assert_eq!(held(keys, Mods::LOGO), None);
            keys.stop_watching();
        },
    ];
    for end in ends {
        let mut keys = Bindings::new();
        keys.stage_watch(Mods::ALT);
        keys.land();
        end(&mut keys);
        assert_eq!(held(&mut keys, Mods::NONE), None);
    }
    let mut keys = Bindings::new();
    keys.stage_watch(Mods::ALT);
    keys.reset();
    keys.land();
    assert_eq!(held(&mut keys, Mods::NONE), None);
}

#[test]
fn modifiers_let_go_for_a_moment_are_told_later_although_they_are_held_again() {
    for landed_first in [true, false] {
        let mut keys = Bindings::new();
        assert!(!keys.watches());
        keys.stage_watch(Mods::ALT);
        assert!(keys.watches());
        if landed_first {
            keys.land();
        }
        keys.modifiers_are(Mods::NONE);
        keys.modifiers_are(Mods::ALT);
        keys.land();
        assert_eq!(keys.let_go_due(), Some(Heard::LetGo));
        assert!(!keys.watches());
        keys.modifiers_are(Mods::NONE);
        assert_eq!(keys.let_go_due(), None);
    }
    let mut keys = Bindings::new();
    keys.stage_watch(Mods::ALT);
    keys.land();
    keys.modifiers_are(Mods::NONE);
    keys.stage_watch(Mods::ALT);
    keys.land();
    assert_eq!(held(&mut keys, Mods::ALT), None);
}
