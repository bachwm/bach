# 0230: bach-wm is a pure model and a thin program

Status: Accepted, partly superseded by 0655 (`bach-wm-model` depends on `bach-config` for the types of the settings)

## Context

M7 finished Bach's side of the window manager protocol, `bach-wm-v1` (ADR 0190 to 0211). Its first real user is `bach-wm`, the window manager of `docs/bach-wm-roadmap.md`. The roadmap's ground rules ask for pure parts tested without Wayland and no panic on outside input, the same as Bach's own `bach-model`. A first build to try by hand should come soon, started by Bach from `config.kdl`'s `window-manager` line or with `bachctl wm take` (ADR 0198, 0205).

## Decision

1. **Two crates.** `crates/bach-wm-model` holds every rule of the window manager: windows, screens, workspaces, layouts, focus and the key table. It has no dependency and does no I/O; it takes plain events ("window 7 opened", "binding 3 pressed") and answers each round with plain wishes ("window 7 is 948 by 1060", "window 7 stands at 10, 10"). `crates/bach-wm` is the program: it speaks `bach-wm-v1` with `wayland-client`, its side generated from Bach's XML with `wayland-scanner` as `xtask`'s test window manager does, turns protocol events into model events and the model's wishes into requests, and starts the programs the keys ask for.
2. **The model decides; the program only translates.** The program answers each round at once from the model, without waiting for anything else, far inside Bach's one second (ADR 0192). The model remembers what it last asked of Bach and asks again only what changed.
3. **The model checks its own rules.** `Wm::broken` says what is wrong, if anything: a window on a workspace that does not exist or on two, a workspace shown on two screens, a workspace on a screen that is gone. A random test runs long sequences of windows, keys, clicks, drags and screens through the model and checks it after every step.
4. **The program is tested against Bach's real server.** A test runs `bach_core::Server` on a thread, hands `bach-wm` its window manager connection, and checks with real xdg-shell apps that their windows are told the sizes the model chose. For this a host of the server may now hand it a window manager connection: `Server::welcome_window_manager`, beside `welcome` (ADR 0130).
5. **Dependencies.** `bach-wm-model` may use `proptest` in its tests and nothing else. `bach-wm` may use `bach-wm-model`, `wayland-client` and `wayland-scanner`, and in its tests `bach-core`, `bach-model` and `wayland-protocols`. It never links `bach-core` outside tests.

## Consequences

- `architecture/dependencies.toml` gets both crates. `cargo xtask check-deps` keeps the model free of Wayland.
- Later parts of the roadmap (settings in `wm.kdl`, rules, the event stream) add to the model first and to the program only what speaks to the outside.
- The model's planted bugs and a VM run of `bach-wm` come with later steps of W1.

## In plain words

bach-wm is built like Bach: a "brain" that holds every rule and can be tested on its own in milliseconds, and a thin program around it that only talks to Bach. A test runs Bach's real server and checks that apps get the window sizes the brain chose.
