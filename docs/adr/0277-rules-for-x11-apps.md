# 0277: Rules that fit X11 apps

Status: Accepted

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) decided that a window rule can ask whether a window belongs to an X11 app. ADR 0271 left it for the time when such apps open. They do since ADR 0256, through the separate program `xwayland-satellite`, which shows each X11 window to Bach as an ordinary Wayland window. So neither Bach nor `bach-wm` could tell the two kinds apart.

## Options considered

- **`bach-wm` guesses from the app id.** An X11 app's id often starts with a capital letter, as in `Firefox`, but not always, and some Wayland apps have one too. Rejected.
- **Bach compares process numbers.** It starts the program itself and is told its process number, and the kernel tells it the number of whoever connected. But the number comes from Bach's starter, on another way than the program's windows, so a first window could come before it. And once the starter is gone, nobody tells Bach that the program ended, while the kernel may give its number to another program. Rejected.
- **A Wayland socket of its own for `xwayland-satellite`**, so that whoever comes through it is X11. One more socket to open, watch and remove, but Bach knows the program from the moment it connects, and what it knows goes with the connection. Chosen.

## Decision

1. **Bach tells the window manager which windows X11 apps opened**, with a new event `x11` on `bach_wm_window_v1`. It comes once, with the window, and only for such a window. A window never changes in this. A window manager that takes over later is told the same.
2. **The `xwayland-satellite` that Bach runs reaches Bach through a socket of its own, and a window is an X11 app's when its app came through that socket.** That goes for Bach's own build of it and for the installed one (ADR 0257). The socket is `bach-x11-wayland-1` in `$XDG_RUNTIME_DIR`, for a Bach whose Wayland socket is `wayland-1`, and only the program is told of it, in `WAYLAND_DISPLAY`. Only the user who runs Bach can connect to it. Bach takes at most 8 connections from it in a turn of its loop, apart from the 8 of its other socket (ADR 0040), as it does for each sandbox (ADR 0172): there is only this one more socket, so a turn stays short, and a crowd of other apps cannot keep the program waiting. Bach opens it together with the X11 address (ADR 0256 rule 1) and offers no X11 when it cannot. Without its starter it opens neither. It stays until Bach ends, also when Bach gives X11 up while the program goes on (ADR 0256 rule 9), so that a program that has just been started still finds its way in.
3. **`x11=yes` and `x11=no`** in a `match` or `exclude` line of a rule fit the windows of X11 apps and all others. It stands beside what else the line asks, as `window=` does.
4. **`bach-wm msg windows` and `msg rules` say it too** (ADR 0273): the word `X11` or `x11=yes` at such a window, and `x11`, true or false, in the JSON.

## Consequences

- An `xwayland-satellite` that a person starts by hand is not the one Bach runs, so its windows count as Wayland windows.
- Another program of the same user could connect to that socket and would count as X11. That decides only what a rule does with its windows and gives it no right.
- The protocol stays at version 1: Bach and `bach-wm` come from one build and nobody else is promised the protocol yet (ADR 0190).
- Tests: Bach's side with a client that came through the socket and one of the same process that did not, for a window manager that was in control before and for a new one; the socket itself, also after the starter is gone and after Bach ended; the rule in the model; the line in `wm.kdl`; the answer to `windows`. The VM test checks that the program is told of its own socket, that Bach answers there, and that the socket is gone after Bach ended. An X11 app on a real screen is a step of the hands-on guide.

## In plain words

Some older apps still speak X11 and reach Bach through a helper program. You can now write a rule for just those: `match x11=yes` fits every such app, and `match x11=no` all the others. For example, you can let all old apps open as floating windows. `bach-wm msg windows` shows which of your windows are X11 ones.
