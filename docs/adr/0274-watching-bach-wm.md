# 0274: Watching bach-wm

Status: Accepted

## Context

A bar or a script that shows the key mode, the title of the window with the focus or the windows of each workspace has to know when they change. Asking again and again (ADR 0273) is late and costs power. Bars learn about workspaces from Bach through `ext-workspace-v1` (ADR 0208), but no standard protocol says which windows are on which workspace, or the key mode.

## Options considered

- **Events that say what happened**, as i3 and Hyprland send them: "window opened", "focus changed". Short, but a reader has to ask for the state first, keep a copy of its own and apply every event to it. One event missed, or one that came between the question and the stream, leaves the copy wrong for good. Rejected.
- **A note that something changed**, and the reader asks what. Simple, but two steps for each change, and the answer may already be a later state. Rejected.
- **The whole state again after each change.** Chosen. The state of a full desktop is a few kilobytes, a reader needs no memory, and a line that was skipped costs nothing.

## Decision

1. **`bach-wm msg watch`** writes one line of JSON at once and another after each change: an object with `windows`, `workspaces`, `monitors` and `mode`, each with the names, the meanings and the limit of 16 MiB of ADR 0273. A state that is too long for a line ends the watch, which then says so. With one or more of these words after `watch`, the line has only those, and only their changes make a new line. `settings` and `rules` cannot be watched: they change when the person saves the file, and `bach-wm` says so in its own output.
2. **A line is the state after a round is finished**, so nobody sees one that is half changed.
3. **At most one line every 50 milliseconds for each reader**, always with the latest state. While a window is dragged a reader hears 20 times a second, and the last line always tells how it ended.
4. **A reader that does not read holds up nobody.** Each has two threads of its own in `bach-wm`: one that writes and one that listens. Nothing is kept for it but the latest state, which all share. It has no time limit, since a stopped script is no mistake.
5. **One line at a time is on its way.** After each line it has written to its own output, `bach-wm msg watch` sends one byte back, and `bach-wm` makes the next line only then, from the state of that moment. Without this a script that pauses would find hundreds of old lines waiting in the socket. The pipe between `watch` and the script is the system's: what fits there, usually 64 KiB, can still be older lines, so a script that pauses reads on to the last one.
6. **At most 16 readers**, apart from the 16 that may ask at the same time, so readers never lock commands out. The 17th is refused and told why. A reader that goes away frees its place at once, not at the next change: `bach-wm` listens to each connection, and `watch` waits for `bach-wm` and for the end of its own output together, so `bach-wm msg watch mode | head -n 1` ends when `head` does.
7. **The first line comes within 10 seconds or `watch` fails.** That one limit is for reaching `bach-wm`, asking and the whole first line together. After that `watch` waits as long as nothing changes, and 10 seconds for the rest of a line that has begun.
8. **It costs nothing while nobody watches.** Only with a reader does the main loop copy the state after a round, and it wakes the readers only when the copy differs from the last. The last reader that goes takes the copy with it.
9. **When `bach-wm` ends**, `watch` ends too, says so, and comes back with code 1. It does not wait for a new one: whoever started it knows better whether to start it again, and since the first line has everything, starting again loses nothing. Only whole lines are written.

## Consequences

- `bach-wm msg` and `watch` end with a failure when what they were told cannot be written, for example to a full disk, and quietly when the reader of a pipe went away.
- `watch.rs` in `bach-wm` holds the shared state (`Board`), one reader (`Watching`) and the end that `bach-wm msg watch` runs. `talk.rs` gives a client that wants to watch over to it.
- `bach-wm` gets `rustix` as a dependency, listed in `architecture/dependencies.toml`, for `poll`: the standard library cannot wait for two files at once, nor notice that the reader of a pipe went without writing to it. The crate is in every build already, through `wayland-client`.
- A long title makes every line longer while `windows` is watched; a script that needs only the mode should ask for only the mode.
- Titles reach every program of the same user that watches, also while the session is locked, as with the questions.
- Tests: the first line, changes of watched and unwatched parts, many changes in a short time, a reader that stops reading beside one that goes on, a reader that pauses and hears nothing from the time in between, a reader of the pipe that goes while nothing changes, a freed place, a `bach-wm` that says too little or too much, the real program, and Bach's real server with a window that opens, changes its title, goes fullscreen and closes.

## In plain words

`bach-wm msg watch` keeps telling a script what `bach-wm` looks like now. It writes a line at the start and a new one whenever something changes: a window opens, you go to another workspace, you enter resize mode. Each line holds everything, so a script only has to look at the last one. A slow script skips some lines and never slows down your desktop.
