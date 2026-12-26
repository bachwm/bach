# 0132: App windows are drawn on the real screens

Status: Accepted, partly superseded by 0241 (rule 2: a picture is sized with the exact scale its app was told, not with the screen's width over its width on the desktop) and by 0299 (rule 7: frame callbacks are answered by the screen that shows the app)

## Context

Since ADR 0131 the window rules know the real screens with `--tty`: each app window stands on one of them and is told its room. The screens still showed only the number of their place and the frame counter. The nested window already draws app windows (ADR 0129), with one renderer and one picture of the whole desktop; with `--tty` there are several screens, each drawn by the CPU or by the GPU (ADR 0111), each with its own scale, turn and flip (ADR 0057, 0081, 0146), and a GPU whose drawing can be rebuilt after a restart of the graphics driver.

## Decision

1. **Each lit screen draws the windows over its own picture.** After it paints the number of its place and the frame counter, a screen draws every app picture the server lists for the whole desktop, placed relative to the screen's corner on the desktop, and leaves out those that fall outside it. A picture is left out before its place is turned into the screen's pixels, so a subsurface an app puts a billion units away cannot overflow the arithmetic. A window that stands across two screens is drawn on both, each showing its own part.
2. **Desktop units become the screen's pixels as the place number does.** A picture's spot is multiplied by the screen's scale (the screen's width as seen, over its width on the desktop), mirrored left to right inside the seen screen when the monitor is flipped, and then turned with the screen, by the same mapping that turns the place number (ADR 0081). A picture that is itself turned or flipped by the app (`wl_surface.set_buffer_transform`) is drawn with that transform followed by the screen's, so it looks on a turned or flipped monitor as it does on an upright one.
3. **A picture is uploaded once for each renderer, not once for each screen.** The server gives every new buffer a surface shows a number of its own. The CPU renderer and the GPU renderer each keep one texture per surface with the number it was made from, and make a new one only when the number changed; all screens drawn by that renderer use the same texture. Textures of surfaces no longer listed are dropped on the next frame, so what is kept is bounded by the surfaces that are shown.
4. **GPU textures live and die with the GPU's drawing.** They are kept beside the drawing context, so when Bach builds its drawing anew after a driver restart, or goes back to the CPU (ADR 0111), the old textures go with the old context and the next frame uploads anew.
5. **A picture Bach cannot read is left out, and said once.** When a renderer cannot take an app's buffer, that surface is drawn without it until the app gives another buffer; the first such failure of a run is said and recorded as a remark, not as a display error, because the display is not at fault.
6. **`bachctl status` says how many app pictures each lit screen drew in its last frame.** That is how the VM test and a person can see that windows reach the screens.
7. **Not yet:** a monitor that mirrors another draws no app windows (the next step), and the first frame of a new screen and the frame of a mode change in place show only the place number. Frame callbacks are still sent on the server's own tick, every screen is drawn whole each frame, and only buffers in shared memory are drawn.

## Consequences

- `wayland/drawn.rs` gains `Onto`, the description of one screen's buffer (its size, scale, turn and flip), and `shows` returns how many pictures it drew. The nested window draws with an upright `Onto` of its size and behaves as before.
- `backend/tty.rs` keeps the last arrangement it was given (`Card.desk`), finds each screen's spot by its place, and passes the pictures and the `Onto` into its drawing; the CPU textures sit in `Card`, the GPU ones in `Gl`.
- Tests: windows on screens turned each way and flipped are drawn where the place number would be; a scaled screen draws them bigger by its scale; turned and flipped pictures on turned and flipped screens look as on an upright one, compared pixel by pixel for every combination; the GPU draws such a picture as the CPU does; a subsurface far off the desktop on a scaled, turned or flipped screen is left out and the window is still drawn; a picture is drawn anew by each renderer when the app gives another buffer while the other renderer drew.
- The VM test's first run checks with `bachctl status` that a lit screen draws the test app's window. A planted VM bug, "a lit screen draws no app window", hands no window to any screen and is caught by that check.

## In plain words

Until now Bach knew where each app's window stands on the real screens but drew nothing there: the screens showed only their number. Now each screen draws the windows that stand on it, on top of its number, whether Bach draws with the processor or the graphics card. A monitor that is scaled, turned or flipped shows the windows scaled, turned or flipped the same way. A window's picture is copied to the graphics card once, however many screens show it. `bachctl status` now says how many app pictures each screen drew. Monitors that copy another one do not show windows yet; that is the next step.
