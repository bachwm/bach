# 0290: Round corners, cut by the graphics card

Status: Accepted; rule 4 is narrowed by 0291

## Context

W5 gives windows their looks: corners, gradient borders, shadow, glow, dimming, opacity and blur. The design of `bach-wm` decided which effects there are, and they start out close to a common Hyprland setup: corners of 8, a border of 2, wallpaper blur, no shadow. This is the first of W5's parts, so it also decides how Bach draws an effect at all.

Until now Bach drew windows with Smithay's `Frame` alone, the same way for the CPU and the graphics card, and a border as four plain rectangles (ADR 0235). A round corner needs a small program on the graphics card (a shader). Smithay's CPU renderer has nothing like it.

## Decision

1. **The request.** `bach_wm_window_v1.set_corners(radius)` (opcode 17) is a render wish like `set_border`. The radius is 0 to 64 units; more drops the window manager with the new error `invalid_corners` (12). 0 is how a window starts. Corners belong to the window manager's layout: they go with the window, and safe mode and a new window manager start with none.
2. **What is cut.** Everything the window draws, along its geometry: its subsurfaces, and what an app draws outside its geometry, such as a shadow of its own. Popups are not cut. A radius over half of the shorter side counts as half.
3. **The border follows.** With round corners the border is one ring. Its inner edge is the window's corner and its outer radius is wider by the border's width. The pixels the corner's edge cuts in part belong to both: while Bach draws the window it mixes the window and the border there, each by its share of the pixel. So nothing behind shows through between the two, and a see-through window does not show the border inside its corner.
4. **A window of several pictures is cut once.** When an app draws its window in more than one surface, or in one that does not cover the whole window, Bach first joins them, for each of the four corners, in a small picture of the corner's size, and cuts that. Cutting each surface by itself would let a covered one shine through along the edge. The rest of the window is drawn as always. The small pictures are as big as the corner's radius each way. A renderer keeps them and uses them again for any window and screen that needs one of that size, and drops one after 16 pictures of a screen without use. Together they hold at most 8,388,608 pixels, 32 MiB. When there is no room or one cannot be made, each surface of that window is cut by itself.
5. **No corners over a whole screen.** Bach draws a window that covers a lit screen from its corner with square corners, whatever was asked. `bach-wm` also asks for 0 for a fullscreen window. A window that only believes it is fullscreen keeps its corners. A maximized window keeps them too.
6. **How an effect is drawn.** `wayland/rounded.rs` holds the shaders and a trait, `Rounds`, that every renderer Bach draws with has. The CPU's answer is always "I cannot", and then the window is drawn as before: square corners and a border of four rectangles. The graphics card gives the same answer when the shaders could not be built or a draw fails, so a failed effect never costs a frame or a window. The shaders are built once, when the drawing context is made, and live and end with it. When they cannot be built, Bach goes on with the graphics card and says that windows have square corners.
7. **The input does not change.** The pointer is heard in the whole window, also in the few pixels cut from a corner.
8. **bach-wm.** `wm.kdl` gets `corners radius=N`, 0 to 64, and 8 when it is left out. It counts for tiles and floating windows and is read again when the file is saved (ADR 0270).

## Consequences

- `shows` now names the renderer it draws with instead of taking any `Frame`.
- The tests draw on Mesa's software renderer and compare every pixel of the picture with a count of how much of the pixel lies inside the corner, at four scales, on turned and flipped screens, and in a frame drawn from the bottom up, as in the nested window.
- The protocol keeps version 1, as in ADR 0254: a window manager built from the newer XML needs a Bach built from it too. That is all right as long as both come from this repository.
- A frame gets no extra pass over the screen: the corner is worked out while the window's picture is drawn. A window of several pictures costs four small passes. How fast that is on the laptop is measured at the end of W5.
- The VM test does not look at corners yet.

## In plain words

Windows now have round corners, and the border bends around them. bach-wm says how round, and the graphics card does the cutting while it draws the window, so there is no extra step.

If the graphics card cannot do it, or Bach draws with the processor, you get the square windows from before. A fullscreen window is never cut. In `wm.kdl`, `corners radius=8` is what you get without writing anything, and `corners radius=0` turns it off.
