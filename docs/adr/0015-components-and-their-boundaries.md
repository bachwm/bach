# 0015: Bach's components and their boundaries

Status: Accepted

## Context

The roadmap names a family of programs: the compositor `bach-core`, a window manager `bach-wm`, a command line tool `bachctl`, a wallpaper manager `bachpaper`, an idle daemon `bachidle`, a screen locker `bachlock` and perhaps a desktop portal `xdg-desktop-portal-bach`. Roadmap task T0.05 asks that each has a distinct responsibility and that the compositor needs none of them.

Several boundaries are already decided. ADR 0004 keeps the dependency list of every crate in `architecture/dependencies.toml` and checks it in CI. ADR 0012 puts the configuration schema in a pure crate, `bach-config`, and makes the `bachctl` socket and the window manager protocol the only run-time doors into the compositor. ADR 0013 makes `bachctl` the place where every degraded state is visible. ADR 0014 makes the window manager a separate program that Bach launches, with safe mode whenever none is in control, and keeps the session lock in Bach whatever the locker does.

On 2026-12-16 none of `bach-core`, `bach-wm`, `bachctl`, `bachlock`, `bachidle`, `bachpaper` or `bach-config` was taken on crates.io. `bach` is.

## Decision

1. **The components and what each owns.**

   | Component | Kind | Owns | Talks to the compositor through | First appears |
   |---|---|---|---|---|
   | `bach-core` | program | Display server, hardware, rendering, input, session security, safe mode, recovery | (it is the compositor) | M0 |
   | `bach-wm` | program | Layouts, workspaces, window rules, its own configuration | The window manager protocol (ADR 0014) | Its own roadmap, after M7 |
   | `bachctl` | program | Diagnostics and commands for users and scripts; `config validate` without a running compositor | The `bachctl` socket; `bach-config` for offline checks | M2, as status (ADR 0013) |
   | `bachlock` | program | Authentication and the lock screen's look | `ext-session-lock-v1` | Desktop utilities, after M6 |
   | `bachidle` | program | Idle policy: when to dim, lock or sleep | `ext-idle-notify-v1` and idle inhibition | Desktop utilities, after M6 |
   | `bachpaper` | program | Wallpaper | Layer shell | Desktop utilities, after M8 |
   | `xdg-desktop-portal-bach` | program | Portal requests an existing portal cannot serve | Standard protocols, or the `bachctl` socket | Only if needed, M8 |
   | `bach-model`, `bach-config`, `bach-test` | libraries | Pure output model; configuration schema; fake backend and harness | (linked) | M0, M2, M0 |

2. **The compositor never needs another Bach program.** `bach-core` started alone gives a complete, safe session: safe mode places windows, and any program that speaks the same protocols can stand in for `bachlock`, `bachidle` or `bachpaper`, for example swaylock, swayidle or swaybg. No Bach program is a build dependency, a start-up requirement or a hidden assumption of `bach-core`.

3. **Programs talk to the compositor only through a public door.** The doors are standard Wayland protocols, the window manager protocol and the `bachctl` socket. A program never links the compositor's code and never shares its memory or its private state. Files the user owns are inputs, not doors: `bachctl config validate` and `fmt` read and rewrite `config.kdl`, which Bach reads and watches, as ADR 0012 rules 7 and 9 require. Bach's own files, such as its remembered state in `$XDG_STATE_HOME/bach` and its black box, are private: no program reads or writes them as a way to talk to the compositor. A Bach utility gets no privilege that a third-party program in its place could not get through the same door under the same authorization rules (ADR 0014 rule 7). So a crashing `bachlock` leaves the screens locked, exactly like a crashing swaylock.

4. **Shared code lives only in pure library crates.** A library that more than one program needs, such as `bach-config` or, once the socket is designed, the socket's message types, has no Smithay, no hardware and no compositor state. No program depends on `bach-core`, which stays a binary, and only `bach-core` and `bach-test` depend on `bach-model`. Any new edge is a change to `architecture/dependencies.toml`, which needs an ADR or the owner's agreement (ADR 0004).

5. **A crate appears with its first real code.** No empty placeholder crates, directories or package names. A new crate comes with its line in `architecture/dependencies.toml` in the same PR.

6. **Names.** Programs keep the roadmap's names. Library crates are named `bach-<thing>`. Before anything is published, every name is checked again on crates.io, GitHub, the Arch repositories and the AUR, and Debian and Fedora.

7. **One repository for now.** Every component lives in this workspace until it has a reason to move. Because each program only uses public doors, `bach-wm` can move to its own repository when its roadmap starts without changing the compositor.

## Consequences

- The roadmap's repository sketch (section 7), which lists crates such as `output-model`, `smithay-backend` and `reference-wm`, is a sketch: ADR 0004 and this ADR decide what exists.
- `bachctl` arrives in M2 with status only. Its socket stays unstable until it is designed as a contract in M5 to M7 (ADR 0012); `bachctl` and `bach-core` ship from the same commit until then.
- M7's reference window manager is a test fixture under `bach-test` or `tests/`, not `bach-wm`.
- The utilities are tested against the compositor through their protocols, and the compositor is tested with each slot empty and filled by a third-party program.
- Tests: the dependency check keeps rejecting forbidden edges with fixtures (ADR 0004, roadmap T0.02); a session with no window manager, no locker, no idle daemon and no wallpaper starts and places windows (M5); a locker that crashes leaves the session locked (M6).

## In plain words

Bach is a family of separate programs, and the compositor is the only one you need. The others, like the window manager, the command line tool and the lock screen, talk to it only through public doors, the same doors other people's programs use. So swaylock works in place of `bachlock`, and a crash in any of them cannot take the compositor or your apps down. Code shared between programs lives only in small pure libraries that never touch hardware.
