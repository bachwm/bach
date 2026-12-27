# 0443: Typing in the overview finds a window

Status: Accepted; 0702 lets a search wait for a key of its own

## Context

In the mockup of the overview a person opens the overview and types: only the windows whose app or title has those letters stay lit, the arrows go through them, Enter goes there. Until now the overview knew a few keys (ADR 0440), and every letter went nowhere: `bach-wm` hears only the keys that it binds (ADR 0196).

## Options considered

- **How `bach-wm` hears the letters.**
  - **It binds every letter.** A binding is a keysym, so it would need one for each letter of each layout, and would still lack dead keys. Rejected.
  - **A new part of `bach-wm-v1` that sends it all keys.** The protocol would do again what `wl_keyboard` does. Rejected.
  - **A panel of its own**, as a launcher has: it asks for the keyboard through `wlr-layer-shell` and hears it with `wl_keyboard`. Chosen. The panel shows the field in which the letters stand, so it is needed anyway. Bach needs nothing new.
- **Who reads the keys.** `bach-lock` has code that turns keys into letters, with dead keys and layouts. **A second copy** would age by itself. Rejected. **A crate for both**: chosen, `bach-keys`.
- **What fits.** **Letters in the right order with gaps, as some launchers do:** short words then find nearly every window, and with ten windows nobody needs it. Rejected. **Each word that is typed must stand somewhere** in the app's name, the title or the name of a program that runs in a terminal: chosen.

## Decision

1. **The field.** While an overview is open, a panel of 480 by 44 units stands at the top left of the screen on which it was opened. It says "Type to find a window", or what was typed and how many windows fit. It takes no room, no click and no movement of the mouse, but the keyboard. It goes when the overview closes.
2. **What fits** (`finding.rs` in `bach-wm-model`). Capital letters do not matter, and a name such as `org.telegram.desktop` counts with spaces for its dots, too. What is typed in letters that are not Latin also counts as the Latin letters of the same keys, so somebody who forgot to change the layout still finds "git". At most 40 letters are kept.
3. **Where it goes.** The window in focus stays when it fits. Otherwise the first one does that has the word at the beginning of a word, before those that have it in the middle. The workspace of that window comes into view, as with the arrows. The same happens without a new letter when the window in focus closes or gets another title and no longer fits, or when a window fits and none did before.
4. **What does not fit** is dimmed by 75 percent, and its label has a quarter of its strength. When nothing fits, no window looks as if it had the keyboard, and Enter does nothing.
5. **Keys.** While something is typed, right and down go to the next window that fits, left and up to the one before, round and round. Enter goes to the window, also to one under a fullscreen window, which then gives way. Escape first empties the field, and then closes the overview. The keys with the modifier work as before, so Super and an arrow also go to a window that does not fit, and Enter then goes to that one. A letter that a mode binds without a modifier is typed instead while the overview is open.
6. **Order.** Letters that were pressed before Enter count before it. `bach-wm` keeps them until the next manage round, or until it hears a key it bound, at most 64. An accent that waits for its letter is dropped by a bound key.
7. **A window over its whole screen** is drawn without its looks (ADR 0235, 0292, 0293), so that nothing lies around or over a film. On a card it now has them, or it alone would stay bright.

## Consequences

- New crate `bach-keys`: `keys.rs` of `bach-lock`, as it was, and which Latin letter a key has. Its module `trying` makes keyboards for the tests of both.
- `bach-wm` depends on `bach-keys`, and on `wayland-protocols-wlr`, which only its tests had. `architecture/dependencies.toml` says so.
- A letter that is held down is typed once. The field needs no repeat, and the arrows, which are bound keys, repeat as before.
- What runs in a terminal is what the thread of the labels read last (ADR 0442). A program that was started since the overview opened and since the last change of a label is not found by its name.
- If Bach has no `wlr-layer-shell`, or no keyboard is plugged in, there is no field or nothing is typed, and the overview works as before.
- What is typed is never written down, neither in the log nor in the note for the next window manager.

## In plain words

The overview is a wall of photos. Now you can say "Firefox", and somebody switches off the lamp over every photo without Firefox in it. If there is one, your finger already points at it. If there are three, the arrow keys go from one to the next. If you say it in the wrong language by mistake, because the keyboard was still set to Russian, it is understood all the same.
