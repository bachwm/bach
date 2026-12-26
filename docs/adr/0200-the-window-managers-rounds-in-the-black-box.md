# 0200: The window manager's rounds in the black box

Status: Accepted

## Context

ADR 0199 records the window manager's life in the black box (ADR 0045): when it starts, takes control, ends, and why Bach let it go. It says nothing about the rounds it ran (ADR 0192): how many, how long they took, and which round was open when it was let go. When a window manager feels slow or is dropped for a late round, those are the facts a person needs afterwards. A window manager can run sixty rounds a second while windows move, so writing each round would fill the black box, which keeps 4 MiB and one older file. The design of M7's step 5 recommended counting rounds at most once a second, with the longest time, and keeping the last 32 rounds to write when the window manager is dropped.

## Decision

1. **Finished rounds are counted, not written one by one.** `bach-model`'s `Tally`, kept by `Rounds`, counts each manage and render round the window manager finishes, with the time from the round's start to its finish, and remembers the longest. Once a second or more has passed since the first round it has not yet written, the next finished round makes one line: `window manager rounds: 58 manage, 57 render, the longest render 812 at 14 ms`. So the black box gets at most one such line a second, and none while the window manager runs no rounds.
2. **The last 32 rounds are written when the window manager is dropped**, for any reason, stopping by itself included. First the rounds not yet counted get their line, then one line lists the last 32 finished rounds with their numbers and times, and the round that was open, or that the apps were redrawing for, when it was dropped: `the window manager's last rounds: manage 41 3 ms, render 42 1 ms; manage 43 open`. A round that is late is named open, since it never finished. After the drop the count starts again from nothing.
3. **These lines go only to the black box**, under the kind `wm`, never to Bach's printed output. They hold numbers and the words of this ADR, never a name. At most 8 wait in `Rounds` for Bach to take them, and Bach takes them each time it hears what the rounds said, before the news of a drop, so that they stand before the lines of ADR 0199 that say why the window manager was let go. When Bach ends the window manager itself, for a restart or because Bach stops, it takes them at once, before it starts another and before it writes its last lines.

## Consequences

- `bach-model`: `tally.rs` (`Tally`, `Open`, `KEPT_ROUNDS` 32, `COUNT_EVERY_MS` 1000, `COUNTED_LINES` 8); `Rounds::counted`. Six planted bugs check the count, the longest round, the drop, the open round and the redraw.
- `bach-core`: `wm::Life::Counted`, which `wayland/life.rs` records without printing, and `Server::manager_counted`, which takes only those lines when Bach ends the window manager itself.
- A window manager that animates for an hour adds about 3,600 short lines, some 250 kB, to a black box of 4 MiB. That pushes out older lines sooner, which ADR 0045's rotation allows.
- `bachctl wm take`, which ADR 0198 and 0199 place in step 5c-2, moves to its own step, 5c-3, with its own ADR; this PR leaves their accepted text as it is.

## In plain words

The black box now tells how busy the window manager was and how fast it answered, in at most one line a second, for example "58 manage, 57 render, the longest at 14 ms". When the window manager goes away, Bach also writes its last 32 rounds and which one was still open, so a late or broken round can be found afterwards.
