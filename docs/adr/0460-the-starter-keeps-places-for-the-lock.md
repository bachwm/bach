# 0460: The starter keeps places for the lock

Status: Accepted; adds to 0191 and 0450

## Context

Bach starts programs only through its starter, and the starter runs at most 64 at once (ADR 0191). A program beyond that is refused. Most of the time there are about five: the window manager, the lock program with its guard, the program for X11 apps and the one that listens to apps over D-Bus. Bach ends each of them when it lets it go, with a KILL after a second, so they cannot pile up.

One kind can. The emergency key opens a terminal each time it is pressed while the session is open, and Bach never ends those: whatever runs in them may be all the person has left. With 64 of them open, the next lock would find no place for its lock program and none for the guard. Bach would then lock with the padlock alone, and the person would have to go to another console to get in. ADR 0450 left that open.

## Decision

1. **At most 48 programs that Bach does not end run at once.** Those are the emergency terminals. The next one is refused, and the log says that 48 emergency terminals are open and that the other places are kept for the lock.
2. **The other 16 places are for programs that are bound to Bach.** These may also use places that no terminal takes, up to 64 in all.

So there is always room for the lock, its guard, the window manager and the rest, whatever a person did with the emergency key.

## What was left out

- **A place for the lock alone.** The window manager and the guard need one as much. One limit for the only kind that piles up is simpler and helps all of them.
- **Ending the oldest terminal.** A person may have work in it.

## Consequences

- The emergency key opens no 49th terminal. That is one more reason to close the others.
- Tests: with 48 terminals the next one is refused and 16 bound programs still start, and the one after those is refused too (`tests/starter.rs`). In the VM the emergency key is pressed 72 times while the session is open: 48 terminals are open then, and a lock program that speaks `guarded 1` and its guard still start and open the session. A planted bug gives the terminals every place, and that lock must then find none.

## In plain words

Bach starts at most 64 programs of its own at once. The emergency key can open terminals until all places are taken, and then the lock screen would not start any more. Now at most 48 such terminals can be open, and the other places stay free for the lock screen and for Bach's other helpers.
