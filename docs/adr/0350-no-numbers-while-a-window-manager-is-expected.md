# 0350: No numbers on the screens while a window manager is expected

Status: Accepted; rule 3 changed by 0555

## Context

`bach-core --tty` paints each lit screen dark blue, with the number of its place in the middle (ADR 0030) and a frame counter in the corner. Windows and panels are drawn over that. It was made when Bach had no apps, and a test on real screens still needs it.

With `bach-wm` as the window manager, that picture shows for a moment at every start. Bach lights the screens first, then starts the window manager, which starts the wallpaper after its first round. Until the wallpaper is there, nothing covers the numbers. Someone who uses no wallpaper sees them all the time.

## Decision

1. **While Bach expects a window manager, the ground of every screen is black, with no number and no counter.** Black is what the console shows before Bach and what a screen shows while it switches on, so nothing blinks before the wallpaper comes.
2. **A window manager is expected** from Bach's start on when the settings name one, so already in the first frame of each screen. That stays so while one starts, runs, or waits to be started again after it crashed, and while one taken by hand has the connection.
3. **In every other case the picture is as it was:** with no `window-manager` line, in safe mode, after Bach gave up on a window manager, after it stopped by itself, and after the emergency key. The same goes when Bach has no Wayland server, because then it starts no window manager.
4. **The window that `bach-core` opens inside another session keeps its counter.** It runs no window manager.

## Consequences

- The tests on real screens, the long run and safe mode name no window manager, so they show the numbers as before.
- Behind a window manager without a wallpaper the screen is black. A wallpaper is what changes that.
- A person who wants to see the numbers of the screens while `bach-wm` runs finds them in `bachctl status`.
- Frames are still counted and drawn at each refresh. Only what is painted changes.
- The VM test looks at a screenshot of an empty screen three times. While a window manager that never takes control is starting, the screen must hold neither colour of Bach's own picture. Without a window manager it must hold both, and with `bach-wm` in control neither again. Two planted bugs show the numbers too long. The very first frame, before the window manager is started, is not looked at there.

## In plain words

Bach had a test picture on every screen: a big number and a counter. It showed for a moment at each start, until the wallpaper covered it. Now Bach leaves the screen black when your settings name a window manager. The test picture is still there when no window manager runs, for example in safe mode, because then it tells you which screen is which and that Bach is alive.
