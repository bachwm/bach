# 0430: A window can be kept on one screen

Status: Accepted

## Context

`bach-wm` is to get a third layout next to dwindle and master (ADR 0234): the windows of a workspace stand side by side in one long row, and the screen shows a part of it. Windows of that row stand beyond the edges of the screen. On a desk with several monitors there is another screen right behind that edge, and Bach shows a window on every screen it reaches (ADR 0132, 0194). The rest of the row would show up on the monitor beside, over the windows there.

## Options considered

- **The window manager hides what is beyond the edge.** That works for a window that is wholly outside, but not for one that stands half over the edge, and a hidden window appears and disappears at once instead of gliding in and out. Rejected.
- **Bach knows the row and moves it.** Then the layout would live in two places, in Bach and in the window manager. Rejected.
- **The window manager says on which screen a window may be seen**, and Bach keeps to that everywhere. Chosen.

## Decision

1. **A new render wish `keep_on_output(output)` on `bach_wm_window_v1`.** From the end of that round the window is only on this screen, wherever `set_position` puts it. No output lets it be on every screen it reaches, which is how a window starts. An output that was removed is ignored, as in every other request.
2. **It holds for all that belongs to the window**: the picture, the border, the shadow, the glow, the blur, menus, the picture of it that closes, and what is left of it when it is resized. It holds for more than the picture: the pointer on the screen beside does not hear the window, its app is told only this output, only this screen has it draw, and it hides no bar of the screen beside.
3. **A window beyond the edge stays shown.** It keeps the keyboard if the window manager says so, its app draws 10 times a second (ADR 0299), and it is told the scale of the screen it is kept on, so that it has the right picture when it comes into view.
4. **It glides over the edge.** A window that is kept on a screen glides also to and from a place where nothing of it is seen, so that all windows of a row move together. Without the wish such a window jumps, as before (ADR 0330). It takes no part when another screen changes its workspace (ADR 0333, 0317).
5. **While its screen shows nothing, the window is shown nowhere.** So a monitor that is gone for a moment does not spill the row onto the others. Once the window manager gives the window another screen, it is there.
6. **It ends with the window manager.** Safe mode puts every window back within reach, as always (ADR 0194).

## Consequences

- `bach-model`: `Wish::OnlyOn` in `rounds.rs`, `Laid::only_on` in `windows.rs`, and `Drawn::confined`, which until now only menus of bars had, is set for such a window and its menus. `motion.rs` looks only at the window's own screen. Planted bugs for each.
- `bach-core`: one more request in `wayland/wm.rs`. All screens of one graphics card share the kept textures, and each frame threw away the last picture of every window that was not on its screen. That picture is needed for closing and for resizing, so it now stays while the window is on another screen. The tests in `wayland/gliding/staying.rs` draw two screens in turn and look at the pixels.
- Nothing uses the wish yet. The layout of `bach-wm` comes in the next change.
- The protocol stays at version 1, which is not frozen (`docs/interfaces.md`).

## In plain words

Picture a long shelf of windows behind a frame: you see the part in the frame, and the shelf goes on to the left and right. If a second monitor stands right beside, the rest of the shelf would stick out onto it. Now the window manager can tell Bach "this window belongs to this monitor only", and Bach cuts it off cleanly at the edge, for the eye, for the mouse and for the app.
