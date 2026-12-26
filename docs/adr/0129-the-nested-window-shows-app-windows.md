# 0129: The nested window shows app windows

Status: Accepted

## Context

ADR 0126 and 0127 let apps open windows and popups, and the window rules of `bach-model` (ADR 0124, 0125) say where each stands. Nothing draws them yet. Under `--tty` the server runs, but the screens' drawing lives in `backend/tty.rs` and `adapter/driver.rs`, which the M3 and M4 work still changes, and nothing tells the window rules about real screens yet (ADR 0126 rule 12). The nested mode (`cargo run -p bach-core` inside a desktop session, `backend/nested.rs`) opens one window and draws Bach's own picture in it, with no Wayland server at all.

So the first place where an app's window can be seen is the nested window, and it is also the place where a person working on Bach would look first.

Bach keeps the buffer each surface shows itself (ADR 0122), and takes the buffer out of Smithay's surface state at commit. Smithay's own drawing helpers (`on_commit_buffer_handler`, the desktop and surface render elements) expect that buffer to stay in Smithay's state, so they do not fit. Bach also forgets what an app says has changed in its picture (damage, ADR 0122), so it can only replace a picture whole.

## Decision

1. **The nested mode serves Wayland clients** as `--tty` does: the same `wayland::Server`, on the first free socket `wayland-1` to `wayland-32`, which it names when it starts. When no socket can be opened it says so and goes on without clients.
2. **The nested window is one screen for the window rules:** place 1, at the corner of the desktop, as big as the window. It is told again whenever the window changes size, so windows are fitted to it and its middle as on a real screen. The window's own scale is not used yet: one pixel of the window is one unit of the desktop.
3. **Every frame draws Bach's own picture first and the apps' pictures over it,** in the order of `Windows::drawn`: windows from the bottom of the stack to the top, each with its popups above it. Each window or popup is drawn with its subsurfaces in the order the app stacked them, each at its offset, and a subsurface whose parent shows nothing is not drawn, nor what hangs on it. The corner of a window's frame (its window geometry, ADR 0126 rule 4) stands where the rules put the window, so its shadow lies around that spot; a popup's frame likewise. A picture's buffer scale and turn are honoured.
4. **What to draw is worked out by the server** (`Server::pictures`, in `wayland/drawn.rs`), from the rules and from Smithay's record of the surfaces, as places on one screen given that screen's corner on the desktop. **Drawing is generic over Smithay's renderers** (`wayland::imported`, `wayland::shows`): the nested window draws with the GPU, the tests also with the CPU renderer, and `--tty` can use the same two functions when its screens show windows.
5. **A picture is uploaded only when the app has given one since the last frame:** the server marks such a surface fresh. Otherwise the texture made for it earlier is drawn again. Bach keeps one texture for each surface drawn in the last frame and lets go of the rest at every frame, so what it keeps is bounded by what is on the screen. Since damage is forgotten, a fresh picture is uploaded whole, into a new texture. Smithay's own per-surface texture cache is not used: it reuses a texture of the same size even when the new picture has another format, so a picture that turns see-through would still cover what lies below, and it keeps the last texture for as long as the surface lives, even when nothing is drawn.
6. **Frame callbacks are answered after each frame is drawn,** about every 16 ms while the window is shown, as `--tty` answers them on its own tick (ADR 0040).
7. **A picture that cannot be drawn** is left out until the app gives a new one: Bach does not try it again each frame, and says the first such failure once per run. That is a picture the renderer refuses, and one whose rows are not a whole number of pixels apart: the protocol allows any number of bytes between rows, but the GPU reads rows in whole pixels and would draw the padding.

## Consequences

- An app started with `WAYLAND_DISPLAY` set to the named socket shows its windows and menus in Bach's nested window, placed by Bach's rules. It cannot be clicked or typed into: input is M6's.
- `Server::screens` is used outside tests now; `--tty` still does not call it (ADR 0126 rule 12).
- A frame imports and draws every surface drawn; nothing is left out because it is covered by another window. That is fine for a window on a desktop, and a matter for the real screens later.
- Tests, in `crates/bach-core/src/wayland/drawing.rs`, open windows byte by byte, draw them with Smithay's CPU renderer onto a 200 by 100 picture and read the pixels back: a window stands in the middle; a frame corner and its shadow; a picture of scale 2 at half its size; a turned picture turned back; subsurfaces above and below their parent and one on a subsurface, at their offsets; a subsurface whose parent shows nothing; a window opened later above an older one, and a menu with a frame above its window; a screen whose corner is not the desktop's. With the GPU on Mesa's software renderer: a picture painted anew into the same buffer is drawn anew once given again, and not before; a part that turns from an opaque picture to a see-through one of the same size shows what lies below. A picture whose rows lie 82 bytes apart is left out and tried once, and the next good picture is drawn. Which surfaces are fresh, and that textures are kept only for what is still drawn, are checked directly.
- Not checked by a test: the nested window itself, which needs a desktop session. It was looked at once under a virtual X server, with the VM test's app drawing a picture red above and blue below: the picture stood upright in the middle of the window.

## In plain words

When Bach runs as a window inside a normal desktop, apps can now connect to it, and their windows show inside Bach's window, placed by Bach's own rules: in the middle, menus next to their windows, parts of a window where the app put them. For example, starting a small test app against Bach shows its window as a square in the middle of Bach's window. Nothing can be clicked yet; that comes with keyboard and mouse in M6.
