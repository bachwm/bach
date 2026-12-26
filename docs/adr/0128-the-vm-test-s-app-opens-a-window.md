# 0128: The VM test's app opens a window

Status: Accepted

## Context

ADR 0126 and 0127 let apps open windows and popups on Bach. Their tests in `bach-core` speak the protocol byte by byte, written by hand from the protocol's text. No real Wayland library has opened a window on Bach yet, and nothing has done it inside the VM, where Bach runs as it does on a real machine (`--tty`).

The VM test already keeps one app connected through every screen change: `cargo xtask wayland-probe` (`xtask/src/probe.rs`, ADR 0042). It is written with `wayland-client`, the library real Rust apps use, and only gives a surface pictures. The window protocol's client side lives in another crate, `wayland-protocols`. It becomes a dependency of `xtask`, which is a test tool.

## Decision

1. **`xtask` may depend on `wayland-protocols`** with its `client` feature (`architecture/dependencies.toml`). It is already in the build as Smithay's dependency; this adds no new crate to `Cargo.lock`, only its client half.
2. **The probe makes its surface a window** (`xdg_toplevel`) before it gives any picture: it commits once without a picture, waits for Bach's first answer, acknowledges every answer, answers Bach's `ping`, and prints the room the first answer told. Then it goes on as before.
3. **The VM test's first run checks that answer right after the probe connects:** within 3 seconds, with a room of 1280 by 720. That is the room Bach gives while it knows of no screen (ADR 0124), which is the case in `--tty` mode until something tells the window rules about screens (ADR 0126 rule 12). When that work comes, this number changes with it.
4. **A planted VM bug** makes Bach send no first answer; the VM test must catch it with "window got no answer".

## Consequences

- A window opened by a real Wayland library is checked on every PR that runs the VM test, and the probe's window then lives through every screen change of the first run.
- The probe's window is 1 by 1, so the rules never ask it to fit; asking is covered by `bach-core`'s own tests.
- Tests: the probe reads its line back (`probe::window`), and the VM test's wait has a case for each outcome (the right room, another room, no answer, an app that is gone).

## In plain words

The small test app that stays connected to Bach in the VM test now opens a window, as every real app does, instead of only showing a picture. The test checks that Bach answers it. Until now only hand-written tests had opened windows on Bach; this is the first time a real Wayland library does it, inside the VM.
