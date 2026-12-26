# 0643: The overview in dark and light

Status: Accepted

## Context

The overview (ADR 0439, 0440) lies over the blurred wallpaper, which Bach darkens by a share that `bach-wm` names. On a light desktop that is a dark hole in the middle of everything else, and the labels, the field of the search and the frames of the cards had fixed colours that are only right on dark. The request `set_backdrop` has no place for a colour: it always darkens.

## Decision

1. **The protocol `bach-wm-v1` gets version 4 with `set_tinted_backdrop`.** It takes the blur and the share of `set_backdrop`, and the colour that the share is laid over the wallpaper with. `set_backdrop` stays and means black.
2. **In dark nothing changes.** The share is 45 percent of black, as before. In light it is 75 percent of the theme's `background`: a picture that is only a little lighter than before does not make dark words readable, whatever the wallpaper is.
3. **The colours of the overview are a part of `Dress`** (ADR 0642), so they change with the borders, also while the overview is open. The frames, the box for a dragged window and the labels take theirs from the theme.
4. **A label that is drawn already is drawn anew in the new colours**, by the thread that draws all of them.
5. **`bach-wm` asks for the newest version that it was built with,** read from the protocol, instead of a number of its own beside it. That number was forgotten here, and light words then stood on a dark picture.
6. **The shadow of the default desktop is weaker,** 25 percent in place of 45. On dark it can hardly be seen either way, on light 45 percent filled the gaps with black.

## Consequences

- A `bach-wm` that runs on an older Bach, which only `bachctl wm take` can bring about, darkens the wallpaper as before. In light its words are then hard to read there.
- Tests: Bach lays the colour that was named over the wallpaper, and ends a window manager that names a share over 100; the model wishes the light backdrop and the frames after a change of the theme; the labels are drawn in the colours they are given. Pictures of a whole desktop, with a real `bach-wm` in both modes, were made by hand and looked at.

## In plain words

When your theme is light, the overview of all workspaces is light too: a pale, blurred wallpaper with dark words. It changes at the same moment as everything else.
