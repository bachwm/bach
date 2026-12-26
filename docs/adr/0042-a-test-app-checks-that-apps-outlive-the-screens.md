# 0042: A test app checks that apps outlive the screens

Status: Accepted, partly superseded by 0299 (while no screen shows the app its frame callbacks come 10 times a second, not at every tick of the 16 ms timer)

## Context

ADR 0040 let Wayland clients connect to `bach-core --tty`, so that a test can show that an app stays connected while every monitor is unplugged, the session switches VT and the graphics card goes away and comes back (ADR 0041). The roadmap asks for a minimal Wayland test client during M2. Nothing connected to Bach yet in any test that runs Bach itself.

The client is written with the `wayland-client` crate rather than by hand in the wire format.

## Decision

- **The test app is `cargo xtask wayland-probe`**, in `xtask/src/probe.rs`. It uses `wayland-client` 0.31, the client half of wayland-rs, whose server half Smithay already uses. It is pure Rust, so the VM needs no extra library. `architecture/dependencies.toml` lets `xtask` use it. `bach-core` does not use it.
- **What the app does:** it connects to `WAYLAND_DISPLAY`, binds `wl_compositor` and `wl_shm`, makes one surface with a 1 by 1 pixel buffer in a file it creates and unlinks in `XDG_RUNTIME_DIR`, and from then on commits the surface with a frame callback, waiting for each callback before the next commit, like an app that draws on every frame. Ten times a second it prints `wayland-probe: frames N`. When it reads `checkpoint K` on its standard input, it answers `wayland-probe: checkpoint K` only when a frame callback it asked for after reading that line is answered, so an answer Bach gave before the checkpoint never counts. If the connection breaks it prints `wayland-probe: lost the compositor after N frames` and fails. It never ends by itself; whoever started it stops it.
- **The VM test runs it through the first run.** The guest gives Bach `XDG_RUNTIME_DIR=/run/bach-vm-runtime` (a fresh folder only root can enter) in every run, waits for Bach's socket `wayland-1` there once the first screens are lit, and starts the app. After the first screens and after each of the 15 steps of the first run (screens unplugged one by one and all at once, VT switches, the seat changing its mind while Bach is stopped, the card switched off and on), the guest sends the app a new checkpoint and waits up to 3 seconds for it to be reached. If the app has stopped, or the checkpoint is not reached, the test fails and names the step. After the last step the guest kills the app and requires that it ended by that kill, so an app that lost Bach at the very end fails the test too. The app is stopped before Bach, so Bach's own ending is judged as before, and what the app said goes into the log.
- **Two planted VM bugs check that this net holds** (ADR 0024): Bach answering frame callbacks only while it draws (so an app freezes while the session is on another VT), and Bach dropping its Wayland server with the graphics card.

## Consequences

- An app's survival is now checked through every screen change the VM can make, not only argued from the code's layout.
- Frame callbacks keep coming while there is no screen or the session is away, paced by Bach's 16 ms timer (ADR 0040). The test relies on that: an app that is never answered looks frozen to its user even though it is still connected.
- The sleep runs and the other runs give Bach a runtime folder too, but no app connects in them yet. An app through a sleep is for when sleep is tested on real machines.
- On real hardware Bach still finds no `XDG_RUNTIME_DIR` when `cargo xtask hw-test` starts it (the first run on a laptop said so) and goes on without Wayland clients. Running the app on real screens needs the harness to hand Bach the runtime folder of the session it joins; that belongs to the hardware tests, not to this step.

## In plain words

There is now a tiny test app. It connects to Bach and keeps asking "may I draw the next frame?", the way a real app does. The VM test starts it right after Bach lights the screens and then does everything nasty it can do: unplugs every monitor, switches to another console, pulls the graphics card away and brings it back. After each step it checks that the app is still connected and still being answered. If Bach ever drops the app or leaves it hanging, the test fails and says at which step.
