# 0130: Bach runs the Wayland conformance suite

Status: Accepted

## Context

Bach's Wayland server is tested by its own tests, which speak the protocol byte by byte (`wayland/wire.rs`), and by the VM test's one app (ADR 0042, 0128). Both check what Bach meant to do. Neither checks Bach against what other people read in the protocol.

WLCS, the Wayland Conformance Test Suite (https://github.com/canonical/wlcs), is that check: about 1,100 tests written by the Mir team and used by Mir, Smithay's example compositor and others. WLCS is a C++ program. It loads the compositor as a shared library that exports one C table, `wlcs_server_integration`, and calls through it: make a server, start it on a thread of its own, hand out a socket for each test client, stop it. Every test starts a fresh server.

Speaking C means `unsafe` code, and `bach-core` keeps `unsafe` to one file (ADR 0111). That takes a test-only crate with `unsafe` code that wraps WLCS's C interface, with its own ADR and a security review, that runs in CI.

Smithay's bindings, the `wlcs` crate (Smithay/wlcs-rs, 0.1.0, last changed 2023), would bring four more crates (`container_of`, `memoffset`, an old `nix`, and `wayland-sys` linking the C Wayland libraries) for what is about 200 lines of plain C structs and functions.

The Ubuntu package `wlcs` (1.6.1 in 24.04) is too old: its test helpers attach a picture to a window before the window's first configure, which the protocol forbids, so nearly every window test ends at once with Bach's (correct) protocol error. WLCS's later commits fixed many of those helpers and renamed a few suites.

## Decision

1. **`bach-core` becomes a library with a small binary.** `main.rs` only calls `bach_core::run()`; everything else moves unchanged into `lib.rs`. The library makes public only what a host of the Wayland server needs: `Server`, `Host`, `watch`, `Pulse` and `Canvas`, which draws the windows with the CPU onto a picture of its own. `wayland::attach` is split so that `watch` (follow the clients of a server) can be used without a listening socket.
2. **A new crate, `crates/bach-wlcs`, is a `cdylib` that only tests use.** Nothing depends on it, and `bach-core` does not know it. Its dependencies are `bach-core`, `bach-model` and `calloop`, all already in the workspace; no crate from outside is added, and only `bach-core` talks to Smithay.
3. **All of its `unsafe` code is in one file, `src/ffi.rs`,** which repeats WLCS's C structs as `#[repr(C)]` Rust structs, exports `wlcs_server_integration`, and turns each call from WLCS into a call on a safe `Compositor`. The rules that keep it sound:
   - Each struct matches WLCS's headers field by field; a test checks every size and offset.
   - The server WLCS gets is a box holding the C struct as its first field and the `Compositor` after it, so the pointer WLCS hands back is the box's own pointer. It is freed once, in `destroy_server`. Every entry checks the pointer for null.
   - Through that pointer only a shared reference is made, never a mutable one. `Compositor` keeps its state behind a mutex, so calls from more than one WLCS thread cannot alias.
   - The descriptor and the extension names are statics that live as long as the library; the names are C string literals.
   - A socket's descriptor goes to WLCS once, through `into_raw_fd`, and WLCS closes it.
   - Pointer and touch devices are boxes with functions that do nothing; WLCS frees each once through its `destroy`.
   - No entry can unwind into C: the workspace lints forbid panics, and a panic in an `extern "C"` function stops the process instead of unwinding.
   - A panic on Bach's own thread, or an error that ends its loop, stops the whole process too, so WLCS cannot report the tests after it as passed or failed against a server that is gone.
4. **The `Compositor` runs the same `wayland::Server` as `--tty` and the nested window,** on a thread of its own with a calloop loop, as WLCS asks. WLCS's requests reach that loop through a bounded channel (16 waiting clients; a 17th gets an error, never a wait). The server has one screen, 800 by 600 at the corner of the desktop, and every 16 ms the loop draws the apps' pictures onto it with `Canvas`, which uses Smithay's CPU renderer through the same `Server::pictures`, `imported` and `shows` as the nested window (ADR 0129), and then answers frame callbacks. Drawing matters here: it is when Bach reads an app's memory, so a test that shrinks the memory under a buffer gets its protocol error only because Bach draws.
5. **Bach tells WLCS it serves `wl_compositor` 5, `wl_subcompositor` 1 and `xdg_wm_base` 7.** `position_window_absolute` does nothing, because the window rules decide where a window stands (ADR 0124) and no window manager can move it yet.
6. **`cargo xtask wlcs [--wlcs PATH]` runs the suite.** It builds WLCS itself at one pinned commit of its `main` branch into `~/.cache/bach-wlcs` (or `BACH_WLCS_CACHE`), unless a WLCS program is given, and builds the plugin. It runs the test groups listed in `crates/bach-wlcs/gaps.toml` without the known gaps: every one of those tests must pass or be skipped by WLCS. It then runs the known gaps, and each must still fail: a gap that passes, is skipped, or names no test, fails the run, and so does a group that selects no test, so the list never claims more than is true. WLCS's results are read from its JSON report, and the run fails when WLCS ends otherwise than its results explain (by a signal, or with a failing code and no failed test). A WLCS it built stays locked against a rebuild until both runs are over.
7. **Only groups that Bach can be judged on today are run:** the self test, the registry, shared memory, surfaces, subsurfaces, frame callbacks, surface events, `wl_output`, and stable xdg-shell surfaces, toplevels and popups. The rest need protocols Bach does not serve yet, and some of them crash WLCS itself when there is no seat, so the whole suite cannot run in one go.
8. **Every known gap gives one of five reasons:** `input` (needs a pointer, touch or keyboard: M6), `active` (WLCS waits for a new window to be told it is active, and Bach makes no window active before M6), `output` (needs `wl_output`, which waits for the output work of M3 and M4), `wlcs` (the test itself attaches a picture before the first configure), `smithay` (Smithay does not send the protocol error the test expects, or sends another one). Ending a gap means taking it off the list in the same PR that ends it.
9. **CI runs `cargo xtask wlcs` as its own job, `WLCS`,** on the `bach-local` runners, with WLCS cached in `~/.cache/bach-ci/wlcs`. Building WLCS needs `cmake libboost-dev libgtest-dev libgmock-dev libwayland-dev` in the runner's container.

## Consequences

- At the pinned commit, 45 tests pass, 7 are skipped by WLCS (they need protocols Bach does not offer), and 114 fail for a listed reason: 25 input, 14 active, 2 output, 61 wlcs, 12 smithay. A run takes about 3 minutes, most of it the 10 second timeouts of the `active` and `input` gaps.
- The `smithay` gaps are real: Bach accepts a few requests the protocol calls errors (a second `xdg_surface` for one surface, an `xdg_surface` for a surface that already has a role or a buffer, a buffer transform out of range), refuses a buffer attached before the first configure only when it is committed, answers a wrong configure serial with `xdg_wm_base`'s error rather than `xdg_surface`'s and an acknowledgement before any configure with another error than the one for a wrong serial, answers an unknown shared-memory format with the wrong error code, and sends `wm_capabilities` with the first configure rather than when the toplevel is made. In these runs none of them harmed Bach or another app: the role a surface can take is still given once. Each can be fixed in Bach's own dispatch or upstream; until then the list keeps them in sight.
- WLCS is built from source on the runner, not taken from Ubuntu. Moving to a newer WLCS means changing `WLCS_COMMIT` in `xtask/src/wlcs.rs` and the gaps in the same PR.
- The planted VM bugs of `main.rs` now name `lib.rs`.
- Tests: the struct layout, the descriptor, and the whole C round trip (make a server, start it, take a socket, stop it, free it, null pointers) in `crates/bach-wlcs/src/ffi.rs`; a started `Compositor` answering a client's `wl_display.sync` on the socket it gave, a stopped one giving no socket, and a second start keeping the running server, and a panic on Bach's thread or an error of its loop ending the process, in `src/running.rs`; reading the gaps file, the gtest filter, the name patterns, WLCS's JSON, the judgement of a run, and WLCS's exit status, also against a stand-in WLCS that writes passing results and then crashes, in `xtask/src/wlcs.rs`.
- The pinned WLCS's header is at version 4 of the server struct (it adds a keyboard); Bach gives version 3, and WLCS reads the newer field only from a version 4 struct.
- A security review of the change (the C interface, the library split, the fetch and build of WLCS, the CI job) found nothing to fix; the test reports were moved out of the shared temporary folder into the build folder after it.
- Not checked: the plugin under WLCS's address-sanitizer build, which only checks WLCS's own side; and that `destroy_server` frees the server, since a leak there shows in no test.

## In plain words

There is a public test suite, WLCS, that checks whether a Wayland compositor does what the protocol says. Bach now runs it on every pull request.

WLCS is a C++ program that loads the compositor as a plug-in. Talking to C needs a small amount of code the Rust compiler cannot check, so it lives in a separate test-only crate, `bach-wlcs`, never in Bach itself. It is about 200 lines, and this record says what keeps each piece safe.

Many WLCS tests cannot pass yet, for known reasons: Bach has no mouse or keyboard yet, it does not tell a window it is the active one, it does not announce its screens to apps, a few tests break the protocol themselves, and the library Bach is built on misses a few protocol checks. Each such test is on a list with its reason. The run fails if any other test fails, and also if a listed test starts passing, so the list stays honest.
