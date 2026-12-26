# 0291: Borders that fade between two colours

Status: Accepted

## Context

A border has one colour for the window with the keyboard and one for the others (ADR 0235), and it is one ring around round corners (ADR 0290). W5's plan also promises a border that fades from one colour to another at an angle, as Hyprland draws it.

## Decision

1. **The request.** `bach_wm_window_v1.set_gradient_border(width, focused, focused_end, other, other_end, angle)` (opcode 18). It is `set_border` with a second colour for each of the two, and either request replaces what the other asked. So there is one border with one state, and no order between two requests to get wrong. `set_border` stays, for a plain border.
2. **The angle.** 0 to 359 degrees, clockwise as the user sees the screen: 0 fades from left to right, 90 from top to bottom. 360 or more drops the window manager with `invalid_border` (10), like a border that is too wide.
3. **How the colours lie.** Along the angle, over the whole outer rectangle of the border: the first colour is reached at the corner the angle comes from and the second at the opposite one, whatever the window's shape. Between them the colours are mixed evenly, as they are written, with their alpha multiplied in.
4. **The screen's turn.** The angle belongs to what the user sees. On a turned or flipped screen Bach turns the direction with the picture.
5. **Which colour.** As before, Bach decides in each frame from its own keyboard whether the focused or the other pair is drawn.
6. **The fallback.** A screen the CPU draws, or a graphics card whose shader is missing or fails, shows the first colour alone. Two equal colours are a plain border and need no shader unless the corners are round.
7. **bach-wm.** `border` in `wm.kdl` gets `focused-to=`, `other-to=` and `angle=`. Each may be left out: without a second colour the border is plain, and the angle is then 45. The colours without the file stay i3's (ADR 0235). bach-wm always sends `set_gradient_border`.
8. **When a window is joined at its corners.** This narrows rule 4 of ADR 0290. When only one surface of a window reaches its corners and that surface covers the whole window, Bach cuts it directly and joins nothing. The others are drawn in their place in between. So a window with a video in its middle costs no extra passes.

## Consequences

- There are only two colours, not Hyprland's list of up to ten. A list would need an array in the protocol and in the shader; it can come later as another request.
- `Border` in `bach-model` holds two pairs of colours and the angle. No new wish was needed.
- The tests compare each pixel of the border with the place on the way it should have, at six angles, two scales and all turns and flips.

## In plain words

The frame around a window can now go from one colour to another, for example from blue in one corner to orange in the opposite one. You choose the two colours and the direction in `wm.kdl`: `border focused="#4c7899" focused-to="#ff8800" angle=45`. Without a second colour the frame looks as before. If the graphics card cannot help, you see the first colour only.
