# 0293: See-through windows, and windows that dim while you type elsewhere

Status: Accepted

## Context

W5's plan has two looks for the window itself: opacity, which lets what lies behind show through, and dimming, which darkens the windows you do not type in. Both are off unless `wm.kdl` asks for them. A window can be made of several surfaces, for example a video over a page, and then "half see-through" must mean the whole picture of the window, not each surface by itself.

## Decision

1. **The requests.** `bach_wm_window_v1.set_opacity(focused, other)` (opcode 21) and `set_dimming(other)` (opcode 22) are render wishes like `set_border`. All are percentages from 0 to 100. Opacity 100 and dimming 0 are how a window starts. A larger number drops the window manager with the new error `invalid_opacity` (14).
2. **Which number counts.** Bach decides in each frame from its own keyboard, as for the border's colour (ADR 0235). The window with the keyboard is never dimmed. While a launcher has the keyboard no window has it (ADR 0252), so all count as the others.
3. **What it means for a pixel.** Dimming takes that share of the window's light and leaves what it covers as it was, so a see-through terminal is no less see-through. Opacity then scales light and cover together. The app's own transparency counts too.
4. **Only the window.** The border, shadow, glow, menus and tooltips stay as they are, and so does what the pointer and the keyboard reach.
5. **A window of several surfaces.** Before it is drawn see-through, Bach joins its surfaces into one picture, so that a surface never shines through another that covers it. This uses the pool of ADR 0290 and its limit, 8 Mi pixels for one renderer. When the pool has no room or joining fails, each surface is drawn see-through by itself, and what one hides may show faintly. The picture covers the whole window when its corners are round, because the border's share of a pixel at the edge is drawn with it. A window of one surface, or one that is only dimmed, is never joined for this.
6. **When there is none.** For a window that covers its whole screen, on a screen the CPU draws, and when the graphics card's shader is missing or fails. The window is then drawn as it is.
7. **bach-wm.** `wm.kdl` gets `opacity focused=100 unfocused=95` and `dim unfocused=15`. A part left out is 100. Opacity goes from 10 to 100 and dimming from 0 to 90, so that a mistake in the file cannot make a window vanish. bach-wm asks for neither for a fullscreen window.

## Consequences

- The shader that cuts corners also does this, for square windows too. Every window with a look is drawn through it, and one without is drawn as before.
- A see-through window of several surfaces costs one more drawing of its size in each frame.
- Exceptions for single windows, such as a video that should not dim, come through the window rules.
- The tests compare every pixel with a colour worked out separately, over another window, with and without corners and border, at two scales and on turned and flipped screens.

## In plain words

Windows can now be a little see-through, and the ones you do not type in can be darker, so that the one you work in stands out. Both are off until you ask for them in `wm.kdl`, for example with `opacity unfocused=90` or `dim unfocused=15`. The numbers are percentages. A fullscreen window is always drawn as it is.
