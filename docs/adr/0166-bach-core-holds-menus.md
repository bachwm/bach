# 0166: Bach holds an app's menu open

Status: Accepted

## Context

ADR 0165 wrote in `bach-model`'s `Input` when a popup that asks for a grab becomes a menu, where the keyboard and the pointer go while menus are held, and when they are dismissed. Until now `bach-core` dismissed every popup that asked for a grab (ADR 0125 rule 9), so no drop-down list or right-click menu of an app stayed open.

Smithay calls `XdgShellHandler::grab` at the popup's first commit, with the seat and the serial the app gave. The protocol says the serial must be that of a user's press or key that the app heard, and leaves the compositor free to refuse the grab by dismissing the popup. While a button is down, Smithay's pointer holds a click grab of its own that keeps the pointer on the surface that was pressed; a menu that opens on that press would then never see the pointer until the release.

## Decision

1. **A grab is taken only with the serial of a press that the same app heard**: a button press sent to its surface under the pointer while the app holds a pointer, or a key press sent to its surface with the keyboard while the app holds a keyboard, among the last 16 presses Bach sent. A key counts only when it goes down: one that another keyboard already holds down sends nothing and counts for nothing. A release, an older press, a press heard by another app or a made-up serial dismisses the popup at once (`popup_done`).
2. **`Input::menu` then decides**, by ADR 0165 rule 1. A grab it refuses dismisses the popup at once.
3. **The keyboard goes to the surface of `Input::keyed`**: the last menu held, else the window with the keyboard.
4. **While menus are held, Smithay holds no click grab**: one that stands when a menu is taken ends, and so does the one each later press starts, so that the pointer follows the input rules: a menu hears the pointer while the button that opened it is held, and a press on a menu dragged onto its window is heard by the window. A button let go over no part is still passed on, so that Smithay knows it is up, and so is a button whose part went away, whenever the windows are looked at: before a menu is taken and after menus are dismissed, as at the start of every aim.
5. **After every input step and every change of the windows**, the menus that `Input` dismissed are closed in the window rules, with the popups above them, and each app is told `popup_done` once, the last menu first; the pointer and the keyboard are then aimed again.
6. **A menu whose surface is destroyed before its popup goes**, as a window whose surface goes (ADR 0126), is closed at once with the popups above it; the keyboard goes back to the one below it.
7. **A menu that shows no picture yet is under the pointer as no surface is**: the pointer leaves the window it was on and enters the menu once the menu shows its first picture.

## Consequences

- `crates/bach-core/src/wayland/seat.rs` keeps the last 16 press serials with the app that heard each (`heard_by`), and gains `Server::menu`; `give_keyboard` follows `Input::keyed`, and `aim` carries out the dismissals. `shell.rs`'s `grab` asks `Server::menu` and gains `menus_end`.
- Tests in `crates/bach-core/src/wayland/menus.rs`, with real app requests: a menu asked for after a click takes the keys and the pointer and a click elsewhere closes it unheard; a grab with a serial the app never heard and one with the serial of a release are refused; a menu opened during a press hears the pointer and the release; a submenu asked for with a key takes the keys and gives them back when it closes; a press counts for nothing for an app that holds no keyboard or pointer, nor a key already held on another keyboard; a button let go off the menus' window leaves no click grab behind; a press on a menu dragged onto its window is heard by the window; a window that loses its picture ends its submenu before its menu; a menu ended at once that still asks for the keys is told so once; a button held on a menu that a click elsewhere ends, or that goes just before another menu is taken, leaves no click grab behind; a menu whose surface goes gives the keys back and is not ended again. Each rule above was checked by breaking it.
- No VM planted bug: the VM test's app opens no menu.
- WLCS's popup groups stay among the known gaps: WLCS still cannot move Bach's pointer (ADR 0162).

## In plain words

Menus in apps now work: when you click a drop-down box or right-click, the menu opens and stays open, the arrow keys and Escape go to it, and a click anywhere outside closes it. An app can only open such a menu right after you clicked or pressed a key in it, so an app cannot grab your keyboard on its own.
