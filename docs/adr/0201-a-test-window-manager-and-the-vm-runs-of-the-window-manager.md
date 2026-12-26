# 0201: A test window manager, and the VM runs of the window manager

Status: Accepted

## Context

M7 step 6 (`docs/bach-roadmap.md`) asks for a test window manager, `cargo xtask wayland-wm`, and for the VM tests T7.01 to T7.08. Steps 1 to 5 built the protocol, the rounds and the window manager's life in `bach-core`, but nothing yet runs a real window manager program against a real Bach: the wire tests in `bach-core` speak the protocol by hand inside one process. The design of M7's step 6 recommended a small window manager in `xtask`, started by Bach from the settings file inside the VM, and a VM part of its own for the window manager runs.

## Decision

1. **`cargo xtask wayland-wm` is a test window manager**, in `xtask/src/wm.rs`, and not the start of `bach-wm`. It binds `bach_wm_v1`, and in each manage round gives every window the width of the first screen (the one highest, then leftmost) divided by the number of windows, and its full height, and gives the newest window the keyboard; in each render round it stands them side by side from the screen's left edge, in the order they opened. It prints one line per round, `wayland-wm: round N manage windows W outputs O`, and once, at its first render round, the windows' sizes and the outputs it was told, `wayland-wm: told windows [1x1 1x1] outputs [1024x768+0+0]`. It ends when Bach sends `finished`.
2. **Misbehaviour is asked for with flags or done from outside.** `--hold MS` waits before finishing each round; `--break-after N` asks a size of 0 by 0 in the manage round after N manage and render rounds, or, with no window, finishes a manage round as a render round; `--quiet` prints only the first state and the end. A crash, a freeze and a restart are done by the test with `kill -KILL`, `kill -STOP` and `bachctl wm restart`. `bach-core` gets no test hook.
3. **`xtask` generates its side of the protocol with `wayland-scanner`**, from `crates/bach-core/protocol/bach-wm-v1.xml`, so the test window manager and Bach read one file. `wayland-scanner` becomes a direct dependency of `xtask` in `architecture/dependencies.toml`; it is already in the build for `bach-core` (ADR 0193), so nothing new is downloaded.
4. **The window manager runs have a VM part of their own, `--managed`**, a sixth beside the five of ADR 0182. The cap of five VMs at once on one machine stays, so the sixth starts when a slot frees. Bach is started there with a settings file and two copies of the test app; the window manager is named by a `window-manager` line pointing at the running `xtask` program, so the runs go through the real path of ADR 0198: the starter, the private connection in `WAYLAND_SOCKET`, the 10 seconds to take control and the restarts.
5. **The first run is T7.01.** With both app windows open and no window manager, the settings file is saved with the `window-manager` line. `bachctl wm` must say the window manager is in control within 12 seconds and show its process; both apps must be asked a size of 512 by 768, half of the 1024 by 768 screen, and stay answered; the room they are told stays the whole screen, since only the size is the window manager's; the window manager must say it was told two windows of 1 by 1, the size of the picture each app showed before the save, and that one screen; the black box must hold its start, its taking control and its last rounds at the stop, and never the program's path or `wayland-wm`. A planted VM bug, a window manager started without its own connection, must make this run fail.

## Consequences

- `xtask`: `wm.rs` with its unit tests, the command `wayland-wm`, `guest/managed.rs` with the `--managed` part.
- The test app `cargo xtask wayland-probe` also says the size its window is asked, and not only the room it is told, since a window manager gives a size and leaves the room alone.
- The VM job runs one more VM. On the CI runner the five VMs take about 82 s side by side; the sixth adds the time it waits for a slot.
- The other runs, T7.02 to T7.08, come in the next pull requests of step 6, each with a planted VM bug that it must catch.

## In plain words

There is now a tiny window manager for tests: it puts windows side by side and says what it sees. The VM test gets a sixth part that starts Bach, opens two test windows, then switches the window manager on in the settings file. The test checks that the window manager takes over, that each window is told half the screen, and that the black box records it all without the program's name.
