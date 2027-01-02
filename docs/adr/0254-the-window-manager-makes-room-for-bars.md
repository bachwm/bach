# 0254: The window manager makes room for bars

Status: Accepted; 0761 changes rule 6 for `focus click`

## Context

Apps can open bars, launchers and notifications (ADR 0252, 0253). In safe mode Bach keeps its windows clear of a bar (ADR 0250 rule 10). While a window manager is in control, it decides where windows stand, and nothing told it that a bar is there: `bach-wm` put its windows under waybar. This is the last of the four parts that ADR 0250 names.

A second thing is missing. A launcher that names no screen opens where the keyboard is. When the person goes to an empty workspace on the second screen and starts one, no window has the keyboard, and it opens on the pointer's screen. Only the window manager knows which screen the person is on.

River tells its window manager both ways, in a protocol of its own for bars: an event with the free area of each output, and a request that makes an output the default. Bach has no reason to do it differently.

## Decision

1. **`bach-wm-v1` tells the free area of each screen:** the event `free_area` of `bach_wm_output_v1`, measured from the corner of that screen. It is the area of ADR 0250 rules 3 and 4, so never less than half of the screen each way, and the whole screen when no bar takes room.
2. **It comes with the screens and when it changes.** The first round of a window manager tells it, so does every round that tells the size of a screen, and a bar that comes, goes or changes opens a manage round by itself. A change during a round is told in the next, as everything else (ADR 0192). A held screen keeps the one it had.
3. **It is told and not enforced.** A window manager may put a window under a bar, and one that covers its whole screen still covers the bar.
4. **A window manager can name the screen for panels that name none:** the request `set_default` of `bach_wm_output_v1`, a manage wish. It holds until another screen is named or the window manager goes. While that screen is not lit, or when none is named, ADR 0250 rule 2 decides as before. A screen that is held counts as not lit here, also while it keeps its spot on the desktop (ADR 0206 rule 3): a panel that names no screen opens there only when no other screen is lit.
5. **`bach-wm` keeps its windows in the free area:** tiles with their gaps, maximized windows, the middle for a new floating window and a dialog without a parent, and the edge that a floating window is brought back to. A fullscreen window covers the whole screen.
6. **`bach-wm` names the screen in focus** each time that changes, so a launcher opens on the screen the person is on, also when that screen is empty.
7. **`bach-wm`'s tests and `xtask` use the crate `wayland-protocols-wlr`,** for a bar of their own in the tests. `bach-core` uses it already, and the build gets no new code.

This adds to ADR 0194, to ADR 0231 rules 1 and 2, and to ADR 0236 rule 1, where the screen or the area inside the outer gap now means what the bars leave free. Rule 4 adds to ADR 0250 rule 2.

## Consequences

- `Rounds::free` and `Wish::PanelsOn` in `bach-model`, `Output::room` in `bach-wm-model`. The protocol keeps version 1, so a window manager built from the older XML has to be built anew. That is all right as long as both come from this repository.
- A bar that grows and shrinks again and again, for example one that hides itself, moves the tiles each time. The rounds keep that from piling up: while one is open, only the newest area waits.
- Tests: for the rounds and the panels in `bach-model`, with real Wayland messages in `wayland/wm_room.rs`, in `bach-wm-model`, whose random test now also changes the free area, and in `bach-wm` with a real bar on Bach's server. The bugs planted on purpose for this are in `crates/bach-test/planted-bugs.toml`, each caught.
- The VM test opens a bar 24 high (`cargo xtask wayland-bar`) over the two windows that `bach-wm` stands side by side. Both must become 24 shorter, stay so when `bach-wm` is killed and started again, and get their height back when the bar goes. One bug planted in `bach-core` checks that the test sees it.
- waybar and fuzzel were tried by hand on Bach's server with `bach-wm` and two terminals. That is no test in the repository.

## In plain words

`bach-wm` now makes room for your bar.

For example, you have two terminals side by side and start waybar. Both terminals become a little shorter and stand under the bar. You press Super+f: the terminal covers the whole screen, bar included. You press it again and it is back under the bar. You close waybar, and the terminals take its room.

With two monitors, a launcher opens on the one you are working on, also when nothing is open there yet.
