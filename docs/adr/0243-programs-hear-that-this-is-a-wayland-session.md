# 0243: Programs hear that this is a Wayland session

Status: Accepted; since 0256 programs are told `DISPLAY` when X11 apps can open, instead of rule 2

## Context

Chrome and draw.io failed to start in Bach: they looked for an X server, and Bach has none yet. Both can speak Wayland. They pick X11 or Wayland from their environment:

- Chrome and Chromium since 140 and Electron apps since Electron 38.2 look at `XDG_SESSION_TYPE`; the newest Chromium also looks at which of `WAYLAND_DISPLAY` and `DISPLAY` is set.
- Electron 28 to 37 looks at `XDG_SESSION_TYPE` too, but only when `ELECTRON_OZONE_PLATFORM_HINT` is `auto`.
- Qt and SDL look at the same variables.

Bach is started from a text console, where the login set `XDG_SESSION_TYPE` to `tty`. The programs it starts inherited that and nothing told them that they are in a graphical session.

## Decision

1. **Bach's starter carries the session's variables, and every program it starts inherits them** (`starter.rs`): `XDG_SESSION_TYPE=wayland`, `XDG_CURRENT_DESKTOP=Bach` and `ELECTRON_OZONE_PLATFORM_HINT=auto`. The window manager gets them, and so does every app that it starts, and the emergency terminal.
2. **`DISPLAY` is taken away.** Bach offers no X server. A `DISPLAY` that comes from the shell Bach was started in belongs to another session, and a program that uses it would open its window there. When Bach gets XWayland, this rule changes with it.
3. **What the person set for these four is replaced**, since each of them describes the session, and this session is Bach's. Everything else of the person's environment stays as it is.
4. `WAYLAND_DISPLAY` and `WAYLAND_SOCKET` stay with each start, as ADR 0198 has them.

## Consequences

- Chrome 140 and newer and Electron apps from Electron 28 on open on Wayland without a flag, except those built with Electron 38.0 or 38.1: these took the variable away and do not look at the session yet (https://releases.electronjs.org/pr/48301), so they need `--ozone-platform=wayland` or an update. An older Chrome still needs `--ozone-platform-hint=auto`, and an app that speaks only X11 needs XWayland.
- `XDG_CURRENT_DESKTOP` also names the file in which `xdg-desktop-portal` looks up which portal serves Bach, `bach-portals.conf`. Bach ships none yet.
- A window manager run by hand with `bachctl wm take` keeps the environment of the terminal it is run from (ADR 0205). A terminal opened inside Bach has these variables already.
- Services that systemd or D-Bus start for the person do not hear of the session. That is for the session's start and end (M8).
- Tests: a program started by the real starter sees the three variables, its `WAYLAND_DISPLAY` and no `DISPLAY`; the starter is launched without `DISPLAY` whatever Bach's own says. The VM test reads the environment of the window manager Bach started, and a planted bug that tells programs of a text console must be caught there.

## In plain words

Chrome and draw.io would not start in Bach because they believed they were on a plain text console and looked for the old kind of display server. Now every program that Bach or the window manager starts is told that it runs in a Wayland session, so recent versions of Chrome and of apps built like it, such as draw.io, open by themselves with no extra option.
