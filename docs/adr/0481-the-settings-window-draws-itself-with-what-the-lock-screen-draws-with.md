# 0481: The settings window draws itself, with what the lock screen draws with

Status: Accepted, the size of the wide window in rule 4 superseded by 0715

## Context

The settings window (ADR 0480) gets the look chosen from mockups: the glowing one, which the lock screen has too. A toolkit such as GTK draws its own look, follows a theme that the person may have changed, and is a large dependency. The lock screen already draws text, round corners, fading edges and glows by itself (ADR 0396).

## Decision

1. **The new crate `bach-look` holds what draws the look:** the font Manrope, setting text in it, and the shapes and colours. They came out of `bach-lock` as they were. Both programs depend on it, and so can the login screen and later pages of the settings. It knows no Wayland, no password and no file, and allows the libraries `bach-lock` used for this: `harfrust`, `skrifa` and `tiny-skia`.
2. **The window is drawn in three steps, each a plain function of the one before.** `page` is what the window knows and what a click, a key or a drag does. `plan` turns that into a list of shapes and of spots that can be clicked. `painter` makes dots of the shapes. So nearly everything can be tested without a window, and what can be clicked is what is drawn.
3. **Only the part that differs is drawn again.** The painter compares the new list of shapes with the last one and draws the rectangle around what changed. Pictures of monitors and glows, which cost most, are kept, at most 12 of them.
4. **There is one design in two shapes:** two columns, 1100 by 714, and one column, 620 by 948, for a narrow window (both 78 higher since ADR 0612). A smaller window shows whichever gets larger, scaled down whole. Nothing is ever cut off and nothing scrolls except a list of more than eight rows.
5. **The keys reach everything the pointer does.** An open list closes when what it offers changes. When Bach asks whether to keep a change, "Go back" has the focus: a person who sees a black screen and presses Enter gets their screens back.
6. **Position has four buttons: Left, Right, Up and Down.** They replace "Move left" and "Move right" of ADR 0480. In a row, Left and Right swap a monitor with its neighbour, as before; in a column, Up and Down do. Otherwise the monitor goes to that side of all the others. So every arrangement can be left without the mouse, also a column, in which nothing could move before.
7. **Everything on trial is shown, or it cannot be kept.** When the names of what is tried do not fit, the window offers only "Go back" (ADR 0403 asks for that).
8. **After a change was asked for, the next one waits** until Bach told its new state, or for 2 seconds. Only that long does the picture show a dropped monitor in its new place before Bach confirmed it.
9. **A monitor is drawn as a plain picture** and not with the person's wallpaper. No interface of Bach gives a program a small picture of a screen.

## Consequences

- `bach-lock` looks as before; its tests of the drawing are the same.
- The window follows no theme. When the look of Bach changes, it changes with it.
- `cargo run --release -p bach-settings --example pictures FOLDER` writes the window as PNG files.
- A letter that Manrope lacks is shown as a question mark, as on the lock screen.
- Tests: no two spots lie over each other, for one to three monitors in both shapes; a part drawn again looks as if everything had been drawn; what a click, a key and a drag do.

## In plain words

The settings window now looks like the mockup. It draws itself, with the same pieces as your lock screen, so the two look alike and no theme can spoil it. You still cannot open it: this step makes pictures of it. The next one puts it into a real window and connects it to Bach.
