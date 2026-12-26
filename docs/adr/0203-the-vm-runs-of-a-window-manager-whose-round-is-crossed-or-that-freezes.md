# 0203: The VM runs of a window manager whose round is crossed by a change, or that freezes

Status: Accepted

## Context

ADR 0201 and 0202 brought the test window manager and the VM runs T7.01 to T7.04. The roadmap's next three ask what happens while a round is open: T7.05 (a monitor comes or goes during a round: the window manager must see a consistent state), T7.06 (a window is destroyed during a round: nothing stale is touched) and T7.07 (the window manager stops answering: Bach stays responsive). ADR 0014 says how: Bach changes nothing the window manager sees while a round is open, and tells a screen that came or went and a window that closed in the next round (ADR 0192); a round not finished within 1 second drops the window manager, and the apps keep drawing.

To catch a change told in the middle of a round, the window manager must be in a round most of the time, and must read what Bach sends while it holds one. ADR 0201's `--hold` only slept, so anything Bach sent then was read after the round had finished.

## Decision

1. **The test window manager watches its own rounds.** From `manage_start` until it sends `render_finish`, a manage round and the render round that follows are one transaction to it. A new window, a window closed, a new output, an output removed, or an output's position or size that arrives in that time is said as `wayland-wm: told during round N: WHAT` and added to the `--report` file. A window's size (`dimensions`) belongs to the render round and is not counted.
2. **`--hold MS` reads while it holds**: it keeps reading and handling Bach's events for that time, without blocking, instead of sleeping.
3. **`--busy` asks for the next manage round (`manage_dirty`) right after each render round**, so that a round is open nearly all the time. With `--report FILE`, every round line also goes to that file, unless `--quiet`.
4. **The three runs share a second Bach in the `--managed` VM**, started with the settings naming the test window manager with `--busy --hold 300` and two app windows:
   - **T7.05, a screen during a round.** A second screen is plugged in, then out; the window manager must show a round with two outputs, then one with one output again, within 15 seconds each, while the app is answered.
   - **T7.06, a window during a round.** One app is killed; the window manager must show a round with one window, the other app, asked for half the screen before, must be asked anew for the whole screen, and the same window manager process must still be in control.
   - **T7.07, a frozen window manager.** It is stopped with `kill -STOP` right after it reported the start of a round. The app must still be answered while that same process is still in control, so before the round's second runs out, and `bachctl wm` must then show another process in control within 12 seconds of the stop, and the black box must say a round was not finished within 1 second.
   - None of the window managers may have been told anything during an open round.
5. **Three planted VM bugs** must each make the run fail: a screen that comes or goes is told at once, in the middle of a round; a window that closes is told at once, in the middle of a round; a round that is never finished never drops the window manager.

## Consequences

- `xtask/src/wm.rs`: the transaction check, the reading hold, `--busy`, and a reader of round lines for the test. `xtask/src/guest/managed.rs`: the second Bach, of 60 seconds; the `--managed` VM takes about that much longer, still shorter than the longest of the other VMs.
- Keys reaching apps again after a frozen window manager (part of T7.07 in the roadmap) are not checked: the VM test has no keyboard to press. The wire tests in `bach-core` cover the input that waits and is released when the window manager is dropped (ADR 0196).
- T7.08, 1,000 restarts, comes in the next pull request.

## In plain words

The test window manager now keeps a round open nearly all the time and notices if Bach tells it anything in the middle of one, which Bach must never do. With it running, the VM test plugs a second screen in and out, closes one app window, and finally freezes the window manager. The window manager must see the screens and the window change only between rounds, keep control through all of that, and after it freezes, Bach must replace it within seconds while the remaining app keeps drawing.
