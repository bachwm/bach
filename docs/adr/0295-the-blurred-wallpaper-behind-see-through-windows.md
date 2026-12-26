# 0295: The blurred wallpaper behind see-through windows

Status: Accepted; 0296 lets menus and bars ask for a blur, against rule 3

## Context

W5's plan has two blurs. The first shows the wallpaper, blurred, through every see-through window, whatever else lies behind it. The second, an option for later, blurs what really lies behind. The first is the default. It is the cheap one: a wallpaper hardly ever changes, so it is blurred once and then only copied. Real blur has to be worked out in every frame.

## Decision

1. **The request.** `bach_wm_window_v1.set_wallpaper_blur(size)` (opcode 23) is a render wish like `set_opacity`. The size is in units, from 0, no blur, to 64. A larger one drops the window manager with the new error `invalid_blur` (15).
2. **What the wallpaper is.** Everything apps show on the background layer of the window's screen (ADR 0252), such as `swaybg`'s picture. A place that no wallpaper covers counts as black. A screen without a wallpaper has no blur.
3. **Where it is seen.** Inside the window's round shape, under the window's own picture and over everything that lies behind the window. Shadows and glows stay outside. A window behind a see-through one is therefore not seen through it. Menus and bars get no blur.
4. **Which windows get one.** Those that can be seen through: opacity below 100 (ADR 0293), or an app picture that is not said to be opaque, by its format or by the app's opaque region. A part that the app takes out of that region again is not opaque, and one that it puts back is. At most 64 such steps count for one window, and a region that falls into more than 256 pieces counts as see-through. Bach works this out on the screen's pixels and only from the parts it could draw. So a pixel that rounding leaves free between two opaque parts (ADR 0241), or that blends with a see-through one beside it, still shows the blur. When an app shows a part of its picture that starts between two pixels, or one too large to be placed exactly, a region that leaves anything of it out counts for nothing. A window that is opaque all over costs nothing more than before. A window that covers its whole screen gets none, and neither does one on a screen the CPU draws.
5. **How it is blurred.** Bach draws the wallpaper at half its size, halves it, up to 6 times in all, until the size asked for is at most 4 pixels wide, and then smooths it with a Gaussian in two steps, along the rows and along the columns. The size asked for is the Gaussian's sigma, times the screen's scale. Shown again at full size, the result differs from the exact one by at most 9 of 255 in the tests.
6. **It is made once.** The blurred picture is kept for each renderer, for one screen, one wallpaper and one size. It is made anew when the wallpaper shows another picture, or another part of the same one, or stands elsewhere, and dropped after 16 draws that did not use it. At most 8 are kept, and a ninth that one drawing would need is left out. One that could not be made is not tried again until the wallpaper changes or it has been unused that long.
7. **The corners.** At a round corner the blur and the window are first joined into one picture, as ADR 0290 does for a window of several surfaces, and cut once. Without this a sharp seam of the wallpaper would shine through the edge. When the pool of ADR 0290 has no room, the blur is left out in the corners alone.
8. **Under load it goes first.** In the order of ADR 0294 the blur is a step before the shadows and glows. `bachctl status` then says that blurs are left out. When both are dropped, the shadows come back first. The longer wait of ADR 0294 applies only when the effect that is dropped again is the one that came back last.
9. **bach-wm.** `wm.kdl` gets `blur behind=wallpaper size=8`, and this is also what counts when the file says nothing. `behind=nothing` switches it off. The words stand without quotes, like the other words of the file. bach-wm asks for none for a fullscreen window.

## Consequences

- A wallpaper that moves is blurred anew each time it shows another picture. When that is too much for the graphics card, rule 8 takes the blur away.
- The blurred picture is an ordinary picture that lies under the window's surfaces. The joining of ADR 0290 and ADR 0293 now yields ordinary pictures too, so the drawing has one path for all of them.
- When only the blur's shader cannot be built, corners, borders and shadows stay, and Bach says that windows blur nothing.
- Blur that an app itself asks for, through `ext-background-effect-v1`, comes in the next step, and real blur after it.
- The tests compare every pixel with an exact Gaussian, at three sizes and three scales, on turned and flipped screens, with corners, with opacity, and for a window of two surfaces.

## In plain words

When you can see through a window, for example a terminal with a see-through background, you now see your wallpaper behind it, softly blurred, and never the clutter of other windows. Text stays easy to read that way. It is on from the start, as in your Hyprland. `blur behind=nothing` in `wm.kdl` switches it off, and `blur size=20` makes it softer. Bach blurs the wallpaper once and keeps the result, so it costs next to nothing while you work.
