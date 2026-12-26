# 0400: Our tools use only the interfaces that are listed

Status: Accepted

## Context

Bach comes with tools of its own: `bach-wm`, and later a lock screen, a login screen and a settings window. Each must be replaceable by someone else's program (RFC 0056). RFC 0056 holds the design. This is its first step.

What a replacement could rely on was written down only in ADRs and code. Nothing kept our own tools from using something no other program can, and `cargo xtask check-deps` let `bach-wm` depend on `bach-core`, because its tests do.

## Decision

1. **A tool of ours gets nothing from Bach that a replacement cannot get.** The tools are `bach-wm`, the lock screen, the login screen and the settings window. When one needs more, the interface is documented and built first. `bachctl` is part of Bach and may use requests of its own.
2. **`docs/interfaces.md` lists every interface** and calls it stable, changing or private. It says of an interface that is not built that it is not, and promises nothing for it.
3. **A change to what Bach offers changes the page in the same PR.** `crates/bach-core/src/wayland/documented.rs` reads the page's table of Wayland globals and compares it with what a real client is told: the name, the version, when it is there, and whether a sandboxed app and the window manager see it. For the real screens the test takes the server from `Server::for_real_screens`, the one that `--tty` uses, so nothing about it is written twice. It also compares the page's variables with a fixed value with those every started program is told (ADR 0243), in both directions.
4. **What a crate may use only in its tests has a list of its own**, `allow-in-tests` in `architecture/dependencies.toml`. `bach-core` and `bach-model` stand there for `bach-wm`. `check-deps` refuses either as an ordinary dependency of a tool.

## Consequences

- A new global, a new version of one, or a changed rule about who sees it fails the quick gate until the page says so.
- The rest of the page is prose, and no test keeps it true. Reviews have to.
- `bach-wm` still sets up the login session (ADR 0264, 0265, 0275), which another window manager would have to do too. The page says so. Moving that out of `bach-wm` gets a design of its own.
- `bach-control`, the lock and the login contracts are on the page as not built yet. Each gets its real entry with the step that builds it.

## In plain words

Other people should be able to replace Bach's lock screen, settings window or window manager with their own. So there is now one page that says how a program can talk to Bach and what it can count on. Our own tools may use only what is on that page. A test compares the page's list with what Bach really offers, so the list cannot go out of date without anyone noticing.
