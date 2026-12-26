# 0292: Shadow and glow, one soft edge around a window

Status: Accepted

## Context

W5's plan has two more looks around a window: a shadow, dark and moved a little down, and a glow, coloured and only around the window you type in. Both are off unless `wm.kdl` asks for them. They are the same drawing: a soft edge that starts at the window's border and fades to nothing.

## Decision

1. **The requests.** `bach_wm_window_v1.set_shadow(size, color, x, y)` (opcode 19) and `set_glow(size, color)` (opcode 20) are render wishes like `set_border`. The size is how far the soft edge reaches, 0 to 100 units; 0 draws none and is how a window starts. The shadow is moved by `x` and `y`, each from -100 to 100, and on a scaled screen always by the same number of pixels wherever the window is. The strength is the colour's alpha. A larger value drops the window manager with the new error `invalid_halo` (13).
2. **The shape.** The soft edge has the outer shape of the border, or of the window when it has none. At the edge of that shape it has its full colour, and it fades with the square of what is left of the way.
3. **Only outside.** Neither is drawn under the window or its border, so a see-through window does not get darker. In a pixel that the border's outer edge cuts in part, the shadow is weighed so that the pixel looks as if the shadow lay only in the part the border leaves. Without a border Bach takes the window as opaque there, because it does not know better; a see-through window with round corners and no border can show a faint line one pixel wide in its corners.
4. **When a glow is drawn.** Bach decides in each frame from its own keyboard, as for the border's colour (ADR 0235). A glow lies over the shadow, and both are joined before the border's share of a pixel is taken off.
5. **Where they fall.** In the window's place in the stack, under it and over everything lower, neighbours included. The pointer does not hear them. They end with the window manager, and safe mode draws none.
6. **When there is none.** Over a window that covers its whole screen, on a screen the CPU draws, and when the graphics card's shader is missing or fails. No frame is lost for it. When only this shader cannot be built, corners and gradients stay, and Bach says that windows get no shadow and no glow.
7. **bach-wm.** `wm.kdl` gets `shadow size=20 color="#000000" strength=40 x=0 y=4` and `glow size=12 color="#4c7899" strength=60`. Without the line there is none; a line may leave parts out, and those numbers stand for them. `strength` is a percentage. bach-wm asks for none for a fullscreen window, and sends the request only when it differs from what the window has.

## Consequences

- `Halo` in `bach-model` is the shape of both wishes. `Rounds::softened` draws both with one shader and leaves the part the window covers out, so the card works only on the soft edge.
- A shadow falls on the window beside it when the gap is smaller than the shadow. That is how Hyprland looks too.
- The shadow is a part of the screen, not of the window. Sharing one window in M8 has to leave it out.
- The tests compare each pixel with the distance worked out separately, with and without border and corners, at two scales and on turned and flipped screens.

## In plain words

A window can now throw a soft shadow, and the window you type in can glow in a colour. Both are off until you ask for them in `wm.kdl`, for example with `shadow size=20` or `glow size=12 color="#ff8800"`. They lie around the window and never under it, so a see-through terminal stays as bright as it was. A fullscreen window has neither.
