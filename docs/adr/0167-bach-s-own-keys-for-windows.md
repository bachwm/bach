# 0167: Bach's own keys for windows

Status: Accepted

## Context

Until a window manager runs (M7), safe mode is all a person has to handle windows with (ADR 0014). M6 step 4 asks for three keys of Bach's own: bring up the next window, ask the window with the keyboard to close, and move it to the next screen. The last is the first way to put a window on a second monitor: until now every new window opens on the screen where the other windows are (ADR 0124 rule 3), so all of them stay on one screen.

Keys that Bach keeps for itself are taken from every app. Desktops leave the Super key (the Windows key) to the compositor, and apps rarely bind it. The keys are read from the keymap, so a Super key on any layout counts, and a letter is found by its Latin key in any of the layouts, so Super+Shift+Q works with a Russian layout beside a Latin one; only when no key of any layout gives a q, as with a Russian layout alone, the key where Q stands on a US keyboard counts; a layout that has its q elsewhere, as the Lithuanian standard one, keeps its own letter on that key.

## Decision

1. **Three keys are Bach's** (`wayland/bound.rs`): Super+Tab brings up the next window, Super+Shift+Q asks the window with the keyboard to close, and Super+Shift+Right sends it to the next screen. With Ctrl or Alt also held, or without Super, they are the app's.
2. **An app hears neither the press nor the release of a key Bach took.** Bach remembers each key it took by the key alone, at most 128, as Smithay hears a key's first press and last release whichever keyboard they come from, and keeps its release, also when it comes from another keyboard that held the same key, a console switch or a keyboard that went away. The modifiers (Super, Shift) are heard by the app as before.
3. **The next window is the lowest window that is drawn** (`Windows::next_up`). It is raised with the windows that hang on it, and the topmost of that family gets the keyboard (ADR 0160 rule 8): a window with a dialog on it gives the keyboard to the dialog. Pressed again and again, the keys go through every family.
4. **Close is the window's own close** (`xdg_toplevel.close`): the app decides, and may ask whether to save first. Bach ends no app with these keys.
5. **The next screen is the lit screen with the next place number,** and the first after the last (`Windows::onward`). The window and the windows that hang on it go to the middle of that screen, are asked to fit it as any window whose screen changed (ADR 0124 rule 6), and are told the room of their new screen (ADR 0131). Their popups are dismissed, as for any window that moves (ADR 0125). With one screen nothing happens. The pointer stays where it is.
6. **Windows may now stand on several screens.** A new window still opens on the screen of the lowest window that stands on a lit screen (ADR 0124 rule 3), so whatever changes that lowest window, Super+Tab, a click that raises a window or a window that goes, changes the room of the windows still waiting for their first picture. After every step of the seat and every dispatch, Bach tells each window whose room is no longer the one it was last told (ADR 0131), once. Rule 8 of ADR 0124 is unchanged: a window whose screen goes moves to that same screen.

## Consequences

- `crates/bach-model/src/windows.rs` gains `next_up` and `onward`. Tests: unit tests for both, and the random test of the window rules also brings up the next window and sends windows onward, checks that only that family moved, to the middle of the right screen, and drops its old check that all windows stand on one screen. Six planted bugs, all caught; the 76 earlier planted bugs of the window rules are still caught.
- `crates/bach-core/src/wayland/seat.rs` asks `bound` in Smithay's keyboard filter and carries the key out after it; `shell.rs` gains `sends_onward` and `asks_to_close`. Tests in `crates/bach-core/src/wayland/keys.rs` with a real app: each key, what the app hears and does not hear, a key that is held at a console switch, a bound key held on two keyboards, Super+Shift+Q with a Russian layout alone and beside a Latin one, Super+Shift with the key at Q's place on the Lithuanian standard layout, which is the app's, and with its Q, which closes, and a window waiting for its picture told its new room after Super+Tab and after a click. A test in `bach-model`'s `input` gives the keyboard to the topmost window of the family brought up.
- The keys are not settings yet. When a window manager runs, it decides the keys (M7).

## In plain words

Bach now has three keys of its own for windows, all with the Windows key: Windows+Tab switches to the next window, Windows+Shift+Q closes the window you are typing in (the app may still ask to save), and Windows+Shift+Right moves it to the next monitor. That last one is the first way to use a second monitor for windows. Apps never see these keys; every other key still goes to them.
