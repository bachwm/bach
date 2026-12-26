# 0296: Blur that apps ask for

Status: Accepted

## Context

ADR 0295 blurs the wallpaper behind see-through windows, because the window manager says so. Bars, launchers, notifications and menus get nothing from it. Bach cannot know which part of them is meant to be glass: a launcher is often a big empty surface with a small box in it, and a menu brings its own shadow around it.

Apps can say it themselves with `ext-background-effect-v1`. Terminals such as `foot` and toolkits for bars use it. An app names a region of its surface, and the compositor blurs what lies behind that region. The protocol leaves the look of the blur to the compositor, and lets it say at any time whether it blurs at all.

## Decision

1. **The window manager decides whether and how much.** `bach_wm_v1.set_apps_blur(size)` (opcode 9) is a render wish with the same sizes as `set_wallpaper_blur`: from 0, the start, to 64. A larger one drops the window manager with `invalid_blur`. It ends when the window manager goes, so safe mode blurs nothing.
2. **What an app gets.** The blurred wallpaper of ADR 0295, from the same store, only inside the region it names, under its own picture and over everything behind it.
3. **Who can ask.** Every app, also one from a sandbox, for the main surface of a window, a menu, a bar, a launcher or a notification. A region on a subsurface, on a wallpaper, on a lock surface or on a dragged picture is taken and not drawn.
4. **A window with a blur of its own keeps that one.** When the window manager gives a window a blur with `set_wallpaper_blur`, all of the window has it already, and its region adds nothing. A window that covers its whole screen gets none, as in ADR 0295.
5. **The region.** It is cut to the surface, and to the window's or menu's own rectangle in the picture that is shown, also on the screen's pixels, so that a shadow the app draws itself stays clear of it at every scale and while a menu changes its size. In a window it follows the round corners. At most 64 rectangles count, as for the input region (ADR 0251): a region with more is no region. Its rectangles are taken apart so that none lies over another, and a region that falls into more than 256 pieces is no region either. A piece that lies behind opaque pixels is left out. The pieces share their edges on the screen's pixels at every scale, so no line shows between them.
6. **What Bach tells apps.** `blur` is offered while the window manager gives a size, the graphics card draws every lit screen, and its driver could build the shaders of ADR 0290 and the one that blurs. Each change is told at once. Nothing is taken back while the graphics card is too busy (ADR 0294): then the blur is left out for a while, as for windows, and apps are not told, because they would redraw at the worst moment.
7. **Bach's own code.** Smithay has code for this protocol, but it says only once what the compositor can do, when an app binds it, and has no way to say it again. Bach answers the requests itself (`wayland/asked.rs`) and keeps the region where Smithay's code would keep it, so that it changes with the surface's commit.
8. **The limits.** Each object an app makes for this counts in its allowance (ADR 0120).
9. **bach-wm.** It gives apps the size of its `blur` line, 8 when the file says nothing, and 0 with `behind=nothing`.
10. **The test bar.** `cargo xtask wayland-bar HEIGHT --blurred` is a clear bar that asks for a blur behind all of it, and says whether Bach offers one. Without the flag it neither asks nor says so.

## Consequences

- With bach-wm's settings as they are, a window that asks looks the same as one that does not, because every see-through window has the blur already. The gain is for bars, launchers, notifications and menus.
- A see-through bar that does not ask keeps showing the sharp wallpaper.
- A menu over a window shows the wallpaper through it, not the window. Real blur, the next step, can change that.
- An app that asks for more than 64 rectangles gets no blur and no error.

## In plain words

A program can now say "make this part of me frosted glass", and Bach does it: your wallpaper shows through that part, softly blurred. Bars, launchers, notifications and menus can use it, if they are made to ask. Windows had it already. The softness is the one from the `blur` line in `wm.kdl`, and `blur behind=nothing` switches this off too. Bach tells the programs, so they can then choose a solid background instead.
