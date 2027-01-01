# 0733: The buttons on a drawing tablet press keys

Status: Accepted, partly superseded by 0735 (rule 7: a tablet is turned by quarters, together with its drawing area, and `left-handed` is gone)

## Context

Many drawing tablets have buttons beside the part that feels the pen, for the other hand: undo, a smaller brush, a straight line. libinput tells Bach that button 3 went down and gives the number no meaning. ADR 0730 left these buttons out.

Wayland has a protocol that hands them to the app, `zwp_tablet_pad_v2`. The app then says what they do. Smithay does not have that part, and a person would set the buttons up again in each app that knows it, while the others stay deaf to them. Every drawing app has keys.

A person who draws with the left hand turns the tablet round, so that the buttons lie on the other side. The pen then draws upside down unless somebody turns its places back.

## Decision

1. **A `tablet` block in `config.kdl` gives a button the keys that it presses:** `button 1 "Ctrl+z"`. The numbers are libinput's, counted from 1, up to 32. The keys are written as in `wm.kdl`, but without `Mod`, which is a setting of the window manager.
2. **Shift, Ctrl, Alt and Super also work alone,** as in `button 3 "Shift"`. Drawing apps take them held during a stroke, for a straight line or another tool.
3. **The button is a second keyboard.** Its keys go down with it, the modifiers first, and come up with it in the other order. Apps, the window manager, the lock and Bach's own keys hear them like any others and need no new code. When two buttons, or a button and the keyboard, hold the same key, it comes up with the last of them. Only the keys that quit Bach and change the console do not work from a button, because they are read from keyboards before everything else.
4. **What went down comes up again,** also when the settings or the layout changed meanwhile. When the tablet is unplugged, and at a console switch, the keys come up at once. A lock treats them like the keys of a keyboard.
5. **The layout that is on decides which key it is.** `Ctrl+z` presses the key that types a z there without Shift or AltGr. When there is none, it is the key that does so in another layout of the settings, and for a letter then its place on a US keyboard, which is how Bach finds its own keys (ADR 0384). When that finds nothing either, as for a digit with a French layout alone, the button does nothing, and the log says so.
6. **A button without a line does nothing.** No choice would suit every app.
7. **`left-handed yes` turns the tablet by half a turn:** the places, how the pen leans, and its rotation. Bach does it itself. libinput can as well, but only for the tablets that the library libwacom lists as made for it.
8. **One block serves all tablets.**

## Considered

- **The protocol for these buttons.** See above. It can come beside this one day: a button with a line presses its keys, and any other goes to the app.
- **`bind` lines in `wm.kdl`.** They would need a change of Bach's protocol for window managers and work with `bach-wm` alone. A button already reaches every action through a key that has it.

## Consequences

- `crates/bach-config/src/tablet.rs` reads the block. `wayland/tablet_buttons.rs` presses the keys, `wayland/gripped.rs` finds them, and `wayland/pens.rs` turns the pen.
- Some tablets have their buttons as a small keyboard, others get one from Linux's general driver. Bach cannot tell those from a real keyboard, so the block does not reach them.
- Left out: rings and strips; other keys for each app; a way to see the number of a button, for which the template has a trick; the login screen, whose `login.kdl` takes no `tablet`.
- The VM test makes up a tablet with buttons, and the key of the first one must reach the lock program.

## In plain words

The buttons on a drawing tablet can now press keys for you: undo with one, hold Shift with another. You say which button presses what in `config.kdl`. If you draw with the left hand, one line there turns the whole tablet round.
