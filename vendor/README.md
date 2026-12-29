# Libraries that Bach builds from a changed copy

Each has only the fixes named here. Change nothing else in it, and drop it when its last column is true. The first three take the place of the published crate in every part of the build, through `[patch.crates-io]` in `Cargo.toml`.

| Copy | Of | Fixes | Goes when |
|---|---|---|---|
| `drm-ffi` | `drm-ffi` 0.9.1 | An answer that changed between the library's two questions to the kernel fails the question instead of misusing memory. Two lists filled through one count are offered only the room both have (ADR 0048, [upstream](https://github.com/Smithay/drm-rs/issues/256)). | a released `drm-ffi` has them |
| `libseat` | the Rust crate `libseat` 0.2.4 | After each request to the seat it looks, without waiting, for what the seat said together with the answer. The C library before 0.9.1 can keep that to itself for good, and then every screen stays dark (ADR 0375). `crates/bach-core/tests/seat.rs` tests it. The `LICENSE` was added here (ADR 0540). | every distribution that Bach supports has the C library `libseat` 0.9.1 |
| `wayland-backend` | `wayland-backend` 0.3.17 | The six below. Bach's `xwayland-satellite` is built with it too (ADR 0257). | a released `wayland-backend` has them |
| `xwayland-satellite` | patch files for the commit named in `xtask/src/satellite.rs`, applied in the order of their names | The nine below. Each brings a test that `cargo xtask satellite --test` runs (ADR 0257). | one at a time, once the pinned commit has it |

`libseat` and `wayland-backend` are no members of the workspace.

**`wayland-backend`**

1. A `wl_registry.bind` with no name gets a protocol error instead of a panic (ADR 0121).
2. Each call reads every app's socket once, so an app that floods cannot hold Bach's loop. A test that wants everything read uses `hears_all` (ADR 0121).
3. At most 1,024 files that no request took wait for one app, and an app whose files the kernel could not hand over is let go (ADR 0121).
4. An app that keeps more than 4,096 objects that Bach made for it, such as the offers of copies, is let go (ADR 0171).
5. So is an app for which more than 256 files wait to be sent (ADR 0267).
6. When the library lets an app go for a reason of its own, it says which (ADR 0266).

**`xwayland-satellite`**

1. An X11 menu stays where its app put it, also on a scaled screen (ADR 0257).
2. A compositor that reads slowly is waited for, and no longer ends every X11 app (ADR 0257).
3. A window opens in whichever order its two halves arrive (ADR 0257).
4. Things can be dragged from Wayland apps to X11 apps (ADR 0258).
5. And out of X11 apps, with the app's picture under the pointer (ADR 0259).
6. All X11 windows have one common scale, the largest of the monitors, or none (ADR 0260).
7. Each movement of the mouse that an X11 app hears is as large as its window is drawn (ADR 0262).
8. The app of one window ends when Bach asks (ADR 0541).
9. A request to bring a window to the front is closed once Bach has answered it, and at most eight are open at once. The program makes one when an app asks, and one for each window, menus aside, that opens beside another X11 window. Once about thirty stood open, Bach let it go, and every X11 app with it (ADR 0120).
