# 0121: A corrected copy of wayland-backend

Status: Accepted, amended by ADR 0171 (a fourth fix), ADR 0267 (a fifth fix) and ADR 0266 (a sixth fix)

## Context

ADR 0120 found three weaknesses in `wayland-backend` 0.3.17, the library under Smithay that reads what apps send (Bach uses its Rust server, not libwayland). Its `master` was the same on 2026-12-18. Each was shown by a test:

- **One request ends the session.** A `wl_registry.bind` whose interface name is the null text reaches `unreachable!()` in `handle_registry_request`. That is a panic, and Bach's release build aborts on a panic. The random test of ADR 0120 found it with 24 of 150 starting numbers.
- **An app that floods holds Bach's loop.** `dispatch_events_for` reads one app until its socket is empty, and `dispatch_all_clients` goes round until no app has anything to say. An app that writes faster than Bach handles (a surface damaged in a tight loop) kept Bach inside that call for 2.97 of the 3 seconds it wrote, 867,520 requests. No screen is drawn, no timer runs and no other app is answered meanwhile, which breaks the rule that nothing blocks the main loop.
- **Files that no request takes pile up.** A file an app sends along waits in a queue until a request takes it. The queue has no limit: 800 files sent beside requests that take none were 800 more open files in Bach, and the app stayed connected. That breaks the rule that no queue is unbounded.

None can be closed from Bach's code. The library answers `wl_display.sync` and the registry itself, so Bach never sees those requests, and the library offers no hook for the queue of files.

Four ways were weighed:

- **Catch the panic.** Bach's release build aborts instead of unwinding, and the library holds a lock while it panics, so the server would be unusable after one catch. It would also do nothing for the other two.
- **Let Bach count requests and disconnect the app that floods.** This was written for ADR 0120 and removed: Bach cannot count requests the library answers itself, and letting an app go is harsher than making it wait.
- **Use libwayland's server** through the library's `server_system` feature. The C library has none of the three. But it changes what every app talks to, makes libwayland's server a part of Bach, and takes away the Rust server that Smithay is used with by default. It stays the way out if the copy becomes a burden.
- **Build with a corrected copy of the library**, as with `drm-ffi` (ADR 0048). It covers every caller and the change is small.

## Decision

- **Where:** `vendor/wayland-backend` holds `wayland-backend` 0.3.17 as published, with its licence, and the workspace's `[patch.crates-io]` makes every user of it in the build (`wayland-server`, `wayland-client`, Smithay, winit) use it. The PR's first commit is the copy untouched, so the second shows exactly what changed.
- **Not a member of the workspace**, unlike `vendor/drm-ffi`: the root `Cargo.toml` excludes it. As a member, its optional parts (`log`, two versions of `raw-window-handle`) would enter `Cargo.lock`, and the gate would try to run its own tests, which need libwayland's server library, a protocol file the published crate does not carry, and three more crates. So the copy leaves out `src/test`, `tests/`, the line that includes them and the test-only dependencies; the gate's format and lint checks leave it alone; and `architecture/dependencies.toml`, which lists the workspace's own crates, has no entry for it. It depends on exactly what the published crate depends on.
- **Fix 1, the bind with no name:** the app gets the protocol error `invalid_method` on its display, "invalid arguments for wl_registry@N.bind", which is what libwayland says, and is disconnected.
- **Fix 2, fair reading:**
  - In one call, the library reads an app's socket once (at most 4,096 bytes). It handles every request that is complete; the rest waits in the socket.
  - `dispatch_all_clients` asks once which apps have something to say, with room in the answer for every app, serves each of them once, and returns.
  - The library's poll descriptor stays readable while any app has more. Bach watches it level-triggered (ADR 0040), so the next turn of the loop comes at once, after the loop has served its other sources. Whoever uses this copy must watch it that way.
  - One read never goes past a message that carries files (the kernel hands those out one message at a time). An app that sends ten files in ten messages is read in ten turns, one after the other.
- **Fix 3, a limit on files that wait:** at most 1,024 files may wait for one app, which is what libwayland keeps. An app that sends more is disconnected; its files are closed with it. It is not told why, because the library closes the connection on a failed read and has no way to say more; libwayland does the same.
- **Fix 3 also covers files that did not arrive.** When the kernel cannot hand over every file an app sent with one message, it drops the rest and says so with a flag, which the library did not read. That happens when a message carries more files than the library makes room for (28 to 30), and when Bach's process is at its limit of open files. The app's requests can then no longer be matched to its files, so that read fails too and the app is disconnected.
- **Fix 4, a limit on objects that Bach makes for one app (ADR 0171):** at most 4,096 objects that the server made may live in one app's connection at once. An app that keeps one more is disconnected with the error `no_memory` on its display. Such objects are the offers of a copy, which Smithay makes without asking Bach's code; an app that never destroys them would otherwise make Bach keep them without end.
- **Nothing else changes** in the copy (42 lines added, 18 removed, and 12 added by fix 4). The part of `dispatch_all_clients` for BSD and macOS is left as published; Bach is not built there. The library's client side shares the socket code and so gets the same limit of 1,024.
- **When it goes:** once a released `wayland-backend` has these fixes, the copy and the patch line are removed in a PR of their own, and this ADR is superseded. The weaknesses are not reported upstream yet.

## Consequences

- T5.02 now holds for the bind with no name too, and an app that floods Bach is read a part at a time while the screens and the other apps are served every turn. ADR 0120's rule 8 is closed.
- **One call of `Server::dispatch` no longer empties an app's socket.** Bach's loop does not care. The tests did: they now use `hears_all`, which dispatches until the poll descriptor is quiet, as the loop would.
- **What is still open:** files that wait are not counted in ADR 0120's room for open files. 256 apps with 1,024 waiting files each are 262,144 files; with the 4,096, the 16,384 and the 512 of ADR 0120 that fits the 524,288 a systemd system allows. Where the process may open fewer, apps that send files nobody takes can still bring Bach to its limit, before any of them has 1,024 waiting. Bach does not crash there: a failed accept pauses taking apps (ADR 0040), and a device that cannot be opened is tried again. From then on an app that sends a file is let go, because its file could not arrive, and that frees what it held; this can also hit an app that did nothing wrong and sent a file at that moment. An app that holds waiting files and sends no more stays until it leaves. The case of the full process was not run in a test (it would starve the tests beside it); the flag is the same one the test of too many files in one message shows.
- I read the Rust server's path for other panics that an app's bytes can reach and found none: the other `unreachable!` and `unwrap` sit behind the check of the request's signature.
- Updating `wayland-server`, Smithay or `wayland-backend` now means looking at the copy, as with `drm-ffi`. `cargo update` alone will not move it.
- Tests, in `crates/bach-core/src/wayland/lifecycle.rs`:
  - The bind with no name is the 25th kind of broken request (T5.02), and has a test of its own that reads the error the app gets. The random test runs a second starting number, one that crashed the library as published.
  - **Flood:** an app fills its socket with damage requests (over 64 kB). In each of the first eight turns a neighbour's question is answered by that one turn. Emptying the socket takes at least one turn for every 4,096 bytes, and the flooding app is still connected and answered at the end.
  - **Files:** an app sends 28 files at a time beside requests that take none. With exactly 1,024 waiting it is still connected and answered, and those 1,024 are open in Bach; one more file gets it disconnected, and every one of the files is closed again. A second test sends 56 files with one message: the app is let go and its files are closed. The test needs a process that may open 4,096 files and fails with that sentence where it may not, before it opens any; the other tests pass where the process may open 1,024.
  - Eight breaks made by hand in the copy (the panic back, reading until empty, asking round until nobody has anything, room for one app in the answer, no limit on files, a limit one batch lower, letting an app go at exactly the limit, not reading the kernel's flag) each make a test fail.
- The library authors' own tests were run once against the copy's three changed files (as they are after the review), in a checkout of their repository at the published commit: 101 tests of `wayland-backend` and the end-to-end tests of `wayland-tests` (45 with the Rust client, 44 with libwayland's client) give the same results with and without the changes. They are not part of Bach's gate.
- One test of ADR 0120 is mended here, as its review asked: the test of the surfaces of all apps let every app take a full share, which fits only where the limit of all is a whole number of shares. The last app now takes what is left, and the test also runs with room for 3,000 files, where 1,244 surfaces are 4 full shares and 220 more.
- No planted VM bug: the VM test's one polite app shows none of the three, and the tests above do.

## In plain words

Bach is built on a library that reads what apps send. It had three weaknesses. One odd request crashed Bach. An app that sent requests without pause kept Bach busy reading, so the screens froze. And an app could make Bach hold more and more open files. We cannot fix these from Bach's own code, so Bach now builds with its own copy of that library with three small fixes: the odd request gets an error instead of a crash, every app is read a bit at a time in turn so nobody can hog Bach, and an app that sends too many loose files is disconnected. The library's own tests still pass with the fixes. When its authors release a fixed version, we drop our copy.
