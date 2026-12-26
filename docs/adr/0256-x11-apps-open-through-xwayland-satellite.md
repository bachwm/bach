# 0256: X11 apps open through xwayland-satellite

Status: Accepted; since 0257 Bach starts its own build of `xwayland-satellite` when it finds one; since 0277 the program reaches Bach through a Wayland socket of its own; since 0551 Bach keeps its own build open from its start

## Context

Bach speaks only Wayland. An app that speaks only X11, the older language between apps and the screen, does not open. `Xwayland` is an X11 server that draws into a Wayland session, but it needs somebody who plays the window manager for the X11 apps.

## Options considered

- **Bach does it itself, with Smithay's X11 code.** That code waits for the X11 server inside Bach's main loop, so an X11 server that hangs would stop every screen. It also needs a second kind of window in Bach, beside the Wayland one. Rejected for now.
- **The separate program `xwayland-satellite` does it.** It starts `Xwayland`, manages the X11 windows and shows each one as an ordinary Wayland window. This is the choice for now and may change later.

## Decision

1. **Bach opens an X11 address at its start when `xwayland-satellite` and `Xwayland` are both in `PATH`.** It takes the first free number, as X11 servers do: the lock file `/tmp/.X1-lock` and the socket `/tmp/.X11-unix/X1` for `:1`. Without the programs, without Bach's starter, or when the address cannot be opened or listened on, Bach says so once and goes on without X11. A thread of its own looks for the programs, for at most 5 seconds, because a folder in `PATH` can be on a disk that does not answer. A file counts only when Bach's user may run it.
2. **Only the user who runs Bach can connect to that socket.** X11 apps first try a second, hidden name of the address, an abstract socket, which has no owner and no permissions: any program in the same network namespace could take it, and the user's apps would then talk to that program. So Bach takes that name too and never listens on it, which sends every app on to the socket file; a number whose hidden name is taken is passed over. Only a socket of this user on which nobody listens is replaced. Anything else at that path stays as it is and the next number is tried, and a folder that another user could change is not used.
3. **Every program that Bach starts is told the address in `DISPLAY`.** Without an address there is no `DISPLAY`, as before. This replaces ADR 0243 rule 2.
4. **The first X11 app that connects starts `xwayland-satellite`,** through Bach's starter (ADR 0191), bound to Bach, so that it ends with Bach. Until then no X11 program runs. Bach hands it the listening socket, so the app that knocked waits in it and is served first.
5. **Bach does not watch the socket while the program runs.** When the program ends, the X11 apps close with it, and Bach watches the socket again.
6. **When it ends after it ran for a minute or more, the next X11 app starts it again,** also one that knocked in the meantime.
7. **When it ends sooner, or cannot be started, the apps that wait in the socket are refused,** so that they end with an error instead of waiting for nothing. Then it rests before it can start again: not at all after the first time, then 1, 2, 4 and at most 8 seconds. Bach does not give up as it does with a window manager (ADR 0198): only an app that the person opens starts it, and 8 seconds bound how often that can be.
8. **`bachctl status` says how X11 stands:** the address, whether the program runs, and in every state how often it ended too soon in a row.
9. **When Bach can no longer start the program or wait for the first app, it gives X11 up.** That happens when its starter ends, when the socket cannot be watched, or when the apps that wait cannot be refused. Who waits is refused, programs started from then on are told no address, and a program that runs goes on with the socket it has. The number stays taken until Bach ends, so that the programs that know it reach nobody else. Then Bach removes the lock file and the socket, each only when it is still the one that Bach made.

The starter can now hand a file to a program as the last two arguments of its command line, a flag and the file's number, besides naming it in a variable: `xwayland-satellite` takes its socket as `-listenfd 3`.

Not part of this:

- X11 apps have the size for the smallest scale of all screens, so on a screen with a bigger scale they are too small. The next step changes that.
- An X11 app cannot choose its exact spot on the screen, cannot hold the mouse inside its window, and takes part in no dragging between X11 and Wayland apps.
- `xwayland-satellite` 0.8.3 and its newest code of Dec 19, 2026 move a menu that an X11 app put on a point between two units of Bach's desktop, which happens on a screen with a scale like 1.5. Chrome moves its menu back each time, and the two go on without end: the menu is stuck, and the flood can end `xwayland-satellite`, which stops when Bach reads slower than it writes. A small fix for it is known and comes as a step of its own.
- A lock file that a killed Bach left behind is not removed. The next Bach takes the next number, and a restart of the machine empties `/tmp`.

## Consequences

- `bach-model`: `OnDemand` holds rules 4 to 7. `bach-core`: `wayland/x11.rs` opens the address, `Life` in `wayland/life.rs` starts the program and hears how it ended, `backend/tty.rs` waits for the first app.
- Bach's window (`cargo run`) starts no programs, so it offers no X11 either.
- All X11 apps together are one Wayland client for Bach, with one allowance (ADR 0120). X11 keeps no app from another: each can read what the others show and hear their keys, but no picture and no key of a Wayland app. An app in a sandbox is one of them only when its user gave it the X11 socket.
- Tests: 5 for the rules in `on_demand/tests.rs`, 9 for the address in `wayland/x11.rs`, 12 for starting and ending in `wayland/x11_lives.rs` with a stand-in for the starter, and 1 with the real starter that hands a file as an argument. The VM test puts a stand-in for `xwayland-satellite` into `PATH`: connecting to the X11 socket must start it with that socket, killing it must refuse who waits, the next connection must start it again, and nothing of it may be left when Bach ends. 5 planted bugs for the rules and 1 for the VM test are added.

- Tried by hand on Bach's server with `bach-wm`, `xwayland-satellite` 0.8.1 and 0.8.3 and a screen at scale 1.5: Chrome, two GTK apps and xterm opened as tiles, typing worked, text went both ways between Chrome and a Wayland terminal through the clipboard, and after `xwayland-satellite` was killed the next app started it again. Chrome and the GTK apps were sharp and had the right size; the text of xterm, which does not ask for the scale, was small. In 11 of 42 tries with 0.8.3, and in 2 of 12 with the newest code, Chrome's menus got stuck as told above; in none of 24 with the fix. That is no test in the repository.

## In plain words

Older apps that need X11 open in Bach once you install `xwayland-satellite`.

For example, you start an old Java program from your terminal: Bach notices that it asks for X11, starts the helper program, and the window appears beside your others. If the helper crashes, your X11 apps close, everything else stays, and the next X11 app starts the helper again.
