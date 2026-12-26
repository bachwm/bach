# 0257: Bach builds its own xwayland-satellite

Status: Accepted; since 0258 a patch may also bring a feature that `xwayland-satellite` lacks; since 0551 Bach keeps `bach-xwayland-satellite` beside it open from its start

## Context

X11 apps open through `xwayland-satellite` (ADR 0256). Version 0.8.3 and its newest code have three faults that Bach's trials hit:

- On a screen with a scale like 1.5, an X11 menu can stand on a point between two units of Bach's desktop. `xwayland-satellite` then moves the menu to the nearest unit. Chrome moves it back, and the two go on without end: the menu is stuck.
- When Bach reads slower than `xwayland-satellite` writes, it stops, and every X11 app closes with it.
- `Xwayland` tells `xwayland-satellite` in two ways which picture belongs to which X11 window, and either can arrive first. When the one about the picture is first, the window never opens. In the trial that was one of 72 menus.

Reports to other projects were dropped on Dec 19, 2026: Bach patches locally. Dragging between X11 and Wayland apps needs changes in the same program.

## Options considered

- **Use the package as it is and tell the user about the faults.** Menus that get stuck in one of four tries are no working X11. Rejected.
- **Keep a full copy of its source in this repository,** as with `drm-ffi` and `wayland-backend`. Those are parts of Bach's own build. This is a separate program with about 19,000 lines and 147 packages in its lock file, which would all go through Bach's checks and lints. Rejected.
- **Keep only the fixes here, and fetch the source at a pinned commit.** Chosen. WLCS is built the same way (ADR 0130).

## Decision

1. **`cargo xtask satellite` builds `xwayland-satellite` from one pinned commit with Bach's fixes.** It fetches exactly that commit from GitHub, applies the patch files in `vendor/xwayland-satellite` in the order of their names, and builds with the versions its own lock file names. One part is not taken from there: `wayland-backend` is Bach's corrected copy in `vendor/wayland-backend` (ADR 0121), and the second fix changes the lock file to match. A fix that does not fit ends the command with an error. The prepared source is used again only while git finds it unchanged.
2. **The program is called `bach-xwayland-satellite`,** so that it never hides or replaces the package. The command puts it into `target/release`, or where `--to FOLDER` says.
3. **Bach starts `bach-xwayland-satellite` when it finds it in `PATH`, and `xwayland-satellite` otherwise.** It chooses once, at its start. This replaces the name in rules 1 and 4 of ADR 0256. `bachctl status` and Bach's own messages name the one it uses.
4. **Each fix is one patch file with a test of its own** in the tests of `xwayland-satellite`. `cargo xtask satellite --test` runs them all, together with the program's own, and needs `Xwayland` for some of them. A fix is dropped when the pinned commit has it.
5. **The pinned commit moves only by hand,** in a pull request that says why.

The three fixes:

- `01-menus-stay.patch`: a menu keeps exactly the place and size the app gave it when Bach puts it where `xwayland-satellite` asked, whatever the scale, also when it starts left of its window or above it, and on every screen. When Bach moves it, for example to the left to keep it on the screen, only what Bach changed changes. When the app moves its menu again before Bach has answered the move before, only the answer to the latest move counts.
- `02-slow-reader.patch`: when Bach does not read, `xwayland-satellite` keeps what it could not send, takes nothing new from the X11 apps, and sends the rest as soon as Bach reads again. It neither stops nor waits in the middle of its work. It takes in at most 4 kilobytes from `Xwayland` at a time before it looks again whether Bach reads; the published `wayland-backend` goes on for as long as an app keeps sending, which Bach's copy does not. The one exception is pasting, where it needs what another app hands over through Bach. It gives up when nothing comes for 2 seconds, counted from its request, after 10 seconds in total, or after 256 megabytes, and the X11 app then gets nothing rather than a part. Before, it waited without an end, and every X11 app with it.
- `03-either-order.patch`: a window opens whichever of the two arrives first. A picture that arrives before the window is known is kept and shown once the window opens. When it is never shown, because the window goes away before that or a newer picture takes its place, the app gets it back, and nothing of it stays behind. Bach hears about a picture only once `Xwayland` has said that it is complete, not while it is still being described, and hears at the same moment which part of the window takes the mouse and at which scale the picture is drawn. A picture that waits is shown also when the app has thrown its buffer away since. However often an app asks to be told when to draw again before its window is there, Bach gets one such request and the app gets every answer. At most 64 of these wait. When there is one more, the oldest that belongs to a complete picture is answered at once. All answers take their time from one clock. More than 64 for one picture that is not complete end the connection, as Bach itself does it.

Not part of this: nothing on GitHub's runners builds the program, because it needs `clang` and `xcb-util-cursor` there. The VM test keeps its stand-in.

## Consequences

- The build needs the network once, and `clang`, `xcb` and `xcb-util-cursor`. Later runs take a second while neither the commit nor a fix changes.
- The program runs with the user's rights, like the package. `cargo deny` does not look at its dependencies.
- `xwayland-satellite` is under the Mozilla Public License 2.0. Whoever gets a build from us must also get the patched source.
- `xtask/src/pinned.rs` holds the fetching that `cargo xtask wlcs` and this command share.
- `scripts/hands-on.sh --tty` builds the program too when `Xwayland` is installed. When that fails it says whether Bach goes on with the program built before or with what is in `PATH`.
- A new version of Bach's `wayland-backend` needs a new second fix and the same version in the pinned lock file; otherwise the command ends with an error.
- Tests: 10 for the command, most of them with a small repository made by the test, 1 for the choice of the program, and 23 for the three fixes, one of them with a real `Xwayland`.
- Tried by hand as in ADR 0256, with Chrome at scale 1.5: with the first two fixes no menu got stuck in 24 tries, and one of 72 menus never opened; with all three, as they are now, all 180 menus of 30 tries at scale 1.5 and 30 at scale 1.75 opened and closed. The third fault is rare, so its proof is the test, not the tries. That is no test in the repository.

## In plain words

Bach now builds its own corrected copy of the program that lets older apps open.

For example, you open Chrome through X11 on your 4K screen and right-click: the menu opens and stays usable, where it got stuck in one of four tries before. You run `cargo xtask satellite` once, and Bach uses that copy from its next start. Without it, Bach uses the package you installed.
