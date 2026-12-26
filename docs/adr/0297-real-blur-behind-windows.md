# 0297: Real blur behind windows

Status: Accepted, partly superseded by 0658 (a late graphics card no longer turns a real blur into the blurred wallpaper first)

## Context

ADR 0295 shows the blurred wallpaper through see-through windows, whatever else lies behind them, and ADR 0296 does the same behind the parts that apps name. W5's plan also has the other kind, as an option: the blur of what really lies behind, as on macOS or in Hyprland without `xray`. It costs more, because what lies behind can change in every frame, and Bach has no way to read a frame it is still drawing.

## Decision

1. **The requests.** Two render wishes say what a blur shows: `bach_wm_window_v1.set_real_blur(real)` (opcode 24) for a window, and `bach_wm_v1.set_apps_real_blur(real)` (opcode 10) for the parts apps name. 0, the start, is the wallpaper, and any other value is everything behind. The size stays the one of `set_wallpaper_blur` and `set_apps_blur`, so real blur never stands alone and always has something to fall back to.
2. **What it shows.** All that is drawn below: windows with their borders, shadows, glows and blurs of their own, bars, and the wallpaper. What no wallpaper covers counts as black. The window's own border and shadow are not in it.
3. **How it is made.** Before the frame, Bach draws what lies behind onto a canvas of the screen's size, but only the area it needs: the window, or the parts the app names, and three times the blur's size around it. The same code draws it as draws the frame, so it cannot look different. Then the area is blurred as in ADR 0295. One canvas serves all windows of a screen, one after the other, from the lowest up. At most 64 million pixels of canvases are kept, and one that 16 drawings did not use goes. Without room a window has no blur in that frame, and neither has one when a picture behind it could not be drawn onto the canvas.
   The blurred pictures of one frame are all held until it is drawn, so together they may have at most 32 million pixels on one screen. The room is given from the highest window down, once for each window, menu or bar, however many parts the app names. What finds no room shows the wallpaper's blur instead.
   Each step that makes the picture smaller joins exactly two by two pixels, also when a side is odd: the last row or column then counts by itself. So stripes as fine as one pixel, such as text, blur to one even colour wherever the window stands. The pixels are counted from the corner of the screen and not of the window, so the blur of something that stands still does not flicker while a window is dragged over it. The edge of the screen has nothing past it to blur, so there the last pixels of the shrunk picture count again and again. One of them joins up to 64 pixels of the screen, more for a bigger blur. The last pixel of the screen alone would let one bright line at the edge glow as if it were a wide band. All this holds for the wallpaper's blur too. A wallpaper of several surfaces, or one bigger than the screen, is first drawn once as the screen shows it and then blurred, so that no seam and nothing past the edge is seen in the blur.
4. **Only when it differs.** When nothing but the wallpaper lies directly behind the window, or behind the parts the app names, it gets the wallpaper's blur, which is kept and costs nothing more. So windows side by side cost the same with either kind, and only a window over another one pays. A neighbour's shadow or glow that reaches under the window does not count as something behind it, and neither does what is cut off at the round corners of either of the two, or a window that lies between two parts and under none of them.
5. **It is made in every frame.** Bach draws each frame whole, and it does the same here. Nothing is kept from one frame to the next.
6. **Under load it goes first.** Before the first step of ADR 0295 there is now one more: real blur gives way to the wallpaper's blur. `bachctl status` then says that real blurs are left out. When effects come back, this step is only taken when the window manager still asks for real blur.
7. **bach-wm.** `blur behind=everything` in `wm.kdl` asks for it, for all windows and for apps. The default stays `behind=wallpaper` (ADR 0295).

## Consequences

- A window over another one costs drawing the pictures behind it a second time, for its own area, and a few small passes. On a stack of see-through windows this adds up with each of them. Rule 6 is the safety net.
- When a window is moved from the bare wallpaper over another window, its blur changes from the kept one to its own. Both blur the wallpaper alike, so only what is new is seen.
- Text behind a blurred window stays a soft stain of its colours. This is what the option is for, and why it is not the default.
- The tests compare the pixels with an exact Gaussian of the picture behind, and allow 12 of 255.

## In plain words

You can now have the other kind of frosted glass too: a see-through window that shows, softly blurred, the windows it lies over, and not only your wallpaper. Write `blur behind=everything` in `wm.kdl`. It costs the graphics card more, but only for windows that lie over others, such as floating ones. If the card cannot keep up, Bach goes back to the blurred wallpaper by itself until it can.
