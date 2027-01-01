# 0314: Window swallowing

Status: Superseded by 0750, apart from rule 1

## Context

W4 asks for window swallowing: a terminal that starts a graphical app gives its tile to that app, and has it back when the app closes. `bach-wm` cannot tell today which app started which: the protocol names an app only by its app id. A window must be matched to a terminal without asking the terminal to do anything.

## Options considered

- **Follow the activation token** that a terminal could hand to what it starts. Terminals do not hand one to each command, so nothing would be swallowed. Rejected.
- **Bach finds out who started whom** and tells only the terminal's window. Bach would read other processes for a taste of the window manager's. Rejected.
- **Bach tells the number of the process that opened a window, and `bach-wm` looks up who started it.** Hyprland and dwm go by the process too. Chosen.

## Decision

In the protocol:

1. **The window event `process`** carries the number of the process that connected to Bach, as the kernel gives it for the socket. It is told in the round that tells the window. It is left out for X11 apps, which all come through one program (ADR 0277), and when the kernel has no number. It is last in its interface, and the protocol stays at version 1 (ADR 0254).

In `bach-wm`:

2. **The program reads the parents of that process from `/proc`** once, when it is told the number, at most 64 of them, and hands the list to the model. The model stays without I/O.
3. **It is off until a rule says `swallow yes`** for a terminal. `swallowed no` in a rule keeps an app from ever taking a terminal's place. A window whose rule says `swallow yes` is not swallowed itself unless a rule says `swallowed yes`, so that a terminal started in a terminal stands beside it. Whether a terminal gives its place up is decided by its rules when it opens, like its place (ADR 0271 rule 4), and the note keeps that.
4. **The nearest process that has a window counts.** A picture viewer that a file manager opened does not take the terminal that the file manager was started in.
5. **When several windows belong to that process**, as with terminals that run as one process, the one used last is meant, where an app in front of a terminal counts for it. When that one has an app in front already, is stowed in a scratchpad or may not be swallowed, none is. A terminal on a workspace that is not shown can be swallowed there. That can be the wrong one when you go to another such window before the app opens.
6. **These swallow nothing**: dialogs, windows of a fixed size, and windows that a rule makes float or pins, or to which it gives a workspace, a monitor or a scratchpad. Terminals out of sight in a scratchpad are not swallowed either. This is decided once, when the app opens, from what it said until then. A place that changed hands counts as chosen by hand: when the app, or the terminal after it, names a parent or a fixed size later, it stays where it is. Undoing the exchange at that point would need a memory of which size, state and attention came from which of the two.
7. **The app takes the exact place**: the tile, or the spot of a floating terminal, its workspace, its focus or lack of it, its pin and its scratchpad. Fullscreen and maximized go on to it, unless the app or a rule asks for something else. Nobody is taken to another workspace.
8. **The terminal comes back where the app stands at its end**, also when the app was moved. It is fullscreen or maximized again only when both were, and not when it asked to leave that meanwhile. When the app went away while `bach-wm` was not running, the terminal stands where the note has the app.
9. **A terminal that is swallowed is on no workspace.** Alt+Tab passes over it, and what asks for its attention gets the app in front of it. Attention it asked for before stays until someone looks at the app, or at the terminal when the app closes first. Its dialogs stand over the app, and wait with it in the scratchpad. If it closes there, the app keeps its place.
10. **`unswallow`** brings the terminal out beside the app in focus. In the order of last use it comes right after the app. It has no default key.
11. **The note keeps who is behind whom**, so a restart changes nothing (ADR 0238). `bach-wm msg windows` says it, in JSON as `behind`.

## Consequences

- A window manager now learns process numbers. Only the one client that Bach took as its window manager hears them.
- A number can be another process's by the time it is read. The worst case is one window in the wrong place.
- An app that shows a start picture first takes the terminal's place with it, and gives it back when that closes. The real window then stands beside the terminal, unless the start picture has a fixed size from the start, as most have.
- An app that was started once from a terminal and goes on opening windows, such as a browser, takes the terminal's place again with a later window. `swallowed no` is for that.
- An app that says only later that it has a fixed size or a parent stays in the tile of its terminal. A key makes it float.
- X11 apps are not swallowed.

## In plain words

You type `mpv film.mkv` in a terminal. The film takes the terminal's place instead of squeezing in beside it. Close the film and the terminal is back, where it was. You say in the settings which programs are terminals that may be hidden this way.
