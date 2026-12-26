# 0441: Labels and frames in the overview come from the window manager

Status: Accepted

## Context

The mockup of the overview shows more than small screens: a number and a name above each workspace, the icon and the name of the app on each window, round corners, and a frame around the part of a row that the screen would show. Without them two terminals look the same, and in a workspace with a row nobody sees where the screen ends.

ADR 0439 left these out. The window manager knows the names, the numbers and the apps. Bach knows where each card and each window is at any moment, also halfway through the zoom.

## Options considered

- **The window manager sends the words and the names of icons, and Bach draws them.** Bach would need fonts, icons and a style of its own, and could not do more than it was built for. Rejected.
- **The window manager opens a transparent panel over the whole screen and draws all labels there.** While a hand moves the picture, the panel would lie one frame or more behind the windows, because a program draws it. Rejected.
- **The window manager draws each label once, as a small picture, and says beside what it hangs. Bach moves it together with the card or the window.** Chosen. The picture is drawn when a name changes, and a zoom costs the window manager nothing.
- For the frame and the corners: **a picture as well, or numbers.** A frame that follows a card through every size would have to be drawn anew on each frame, and Bach can already draw a round frame around a window (ADR 0235, 0290). So the window manager gives a radius, a width and a colour. Chosen.

## Decision

1. **A label** is a surface of the window manager with a purpose of its own, made with `get_label`. A surface that already has another purpose is refused. At most 256 labels may be there at a time, as many as one client may have surfaces (ADR 0120). One label can hang at many windows, so all windows of one app need only one.
2. **Where it hangs.** `set_label` on a workspace counts from the top left corner of its card, and on a window from the bottom left corner of the window as it is seen. A label keeps its own size, however small the card is, so it can always be read. One that reaches into the card lies over its wallpaper and under its windows.
3. **When it is seen.** Only in an overview. It grows solid as the overview opens and fades as it closes, at the pace of the hand too. A label on a window is cut where the window is cut, and lies over that window and under the windows above it. A window hidden from capture has a black label in a capture, because the name of an app can tell something as well.
4. **The frame and the corners.** `set_card_look(corners, frame, colour)` gives a card round corners up to 64 units and a frame up to 32 units wide. Both keep their size while the card is small. The frame lies over all windows, also over those of a row that reach past the card, and under the bars. That way the frame around the middle of a row shows what the screen would show.
5. **Input.** Labels and frames hear nothing.
6. **With a round.** Which label hangs where, and the look of a card, change with a render round like everything the window manager wishes. What a label shows can change at any time, like the picture of any app.
7. **Sharp letters.** A label is told the scale of the screen it is seen on, as every window is (ADR 0241), so its letters can be drawn for that screen. One that is seen on several is told the largest of their scales.
8. **When the window manager goes**, all of it goes.

## Consequences

- `bach-model`: the workspaces keep a look and a label for each workspace and a label for each window.
- `bach-core`: `wayland/wm/labels.rs` keeps the labels. `wayland/drawn.rs` draws them and the frames.
- Without the graphics card corners stay square and the frame around them too, as with windows. Without a wallpaper it is the same, because the plain dark card is drawn as a rectangle.
- The random test that compares a screen drawn in parts with one drawn whole now has labels, frames and corners in its overview.
- The new requests come last in their interfaces, so a `bach-wm` that was built before them still works with this Bach.
- Nothing asks for a label yet: `bach-wm` does in the next step.

## In plain words

Think of photos pinned to a wall. The window manager writes small paper tags, "2 mail" or "Firefox", and says which photo each tag belongs to. Bach pins them and carries them along whenever the photos move, so a tag never comes loose. Bach also draws a thin frame around each photo. The tags appear only while you look at the wall.
