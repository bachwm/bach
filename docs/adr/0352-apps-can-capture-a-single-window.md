# 0352: Apps can capture a single window

Status: Accepted

## Context

ADR 0351 let apps capture a screen and left single windows for later. A try on a laptop showed: sharing a screen works, sharing a window in Google Meet does not. `xdg-desktop-portal-wlr` offers windows only when the compositor has two more protocols: `ext-foreign-toplevel-list-v1`, a list of the windows, and the source manager of `ext-image-capture-source-v1` that takes a window from that list.

A window could be cut out of the picture of its screen. Then whatever lies over it would be in the recording, and it would stop when the person goes to another workspace, which is what people do in a meeting. Smithay has code for the list, but none that knows Bach's windows hidden from capture.

## Decision

1. Bach offers `ext_foreign_toplevel_list_v1` and `ext_foreign_toplevel_image_capture_source_manager_v1`, with `--tty` only, in code of its own (`wayland/listed.rs`, `wayland/capture.rs`), and hides both from sandboxed apps, as it does the other capture globals (ADR 0172, 0351). `bachctl status` says how many windows are captured now, the state that `bach-control` tells has the same number as `captured_windows`, and the black box records when it changes, without a name.
2. The list has every window that has shown a picture, also those on a workspace out of sight, with its title and the name of its app. Both are cut at 1,024 bytes and their control characters become spaces, so that a title cannot pretend to be two lines in the list a person picks from. Each window has an identifier that no other one gets, also not after a restart of Bach: a random part for each run and a number that grows. A window that hides itself and shows again is a new entry.
3. A window that the window manager hides from capture (ADR 0210) is not on the list. When it gets hidden, its entry is `closed`; a capture that already runs goes on in black, and shows the window again once it may be seen.
4. A captured window is drawn by itself: its surfaces, its menus and tooltips where they lie over it, and the pointer when the app asks for it and it is over that window, also while it carries something, but without the picture of what it carries, which belongs to another app. The picture ends where the window ends, so a menu that hangs over the edge is cut there. What lies over the window on the screen is not in it, and neither are the window manager's border, corners, shadow, see-through and movement. What the window leaves clear is black. The picture has the scale of the window's screen, or 1 when it has none, and at most 8,192 pixels on its longer side.
5. While the session is locked the picture is black.
6. A window goes on being captured on a workspace out of sight. Bach then tells it to draw its next picture at every look of its timer, about 60 times a second, instead of 10 times a second (ADR 0299).
7. A capture of a window is not tied to a screen's frame. Bach looks at the waiting ones from the 16 ms timer of its main loop, draws at most four at each look, and draws one only when the window shows something else than in the last picture of that session. Until then the capture waits, as the protocol allows. A window that stands still costs nothing but the look.
8. When the window closes or hides itself, the session is told `stopped` and its open capture fails. It never goes on with another window, also not with the same one shown again. When the window gets another size or scale, the session is told so, and a capture into a buffer of the old size fails with `buffer_constraints`, also when it is being drawn just then.
9. The rest of ADR 0351 holds for windows too: the buffers, the fences, the limits for each app, and that the screens stay on meanwhile. The rule that blurs show only the wallpaper while a screen is captured and a hidden window is shown does not: no screen is in the picture of a window.

## Consequences

- Browsers and OBS can share one window. `xdg-desktop-portal-wlr` then lets the person pick it from a list of `rofi`, `wofi` or a similar program, since its picking with the mouse knows only screens. A way to pick a window with the mouse follows.
- Bach prints at most 64 lines in one run about captures that begin and end, screens and windows together. They no longer take room from the 20 lines it prints about other things. The black box holds them all.
- A new title goes to every program that keeps the list open, as often as the app changes it. A program that closed a list counts as holding it until it let go of the last window it was told there (ADR 0120).
- While Bach draws no screen, because they are all switched off or another console is shown, a captured window gets no new picture either.
- The textures of a captured window are kept apart from those of the screens, so its pictures are uploaded once more while it is captured.
- `hyprlock` and older versions of `grim` speak only `wlr-screencopy`, which Bach still does not offer.
- The VM test records a window with `cargo xtask wayland-capture --window`, with the card and with the CPU, over a lock (black only) and after it. Two planted bugs check that it notices.

## In plain words

You can now share one window in a meeting, not only a whole screen. Programs that share ask Bach which windows are open, and Bach gives them a list with the titles. A window you marked as private is not on it.

Bach draws the shared window by itself, not cut out of the screen. So other people see only that window, even when something lies over it, and they go on seeing it when you go to another workspace. When you lock the session, they see black. When you close the window, the sharing ends.
