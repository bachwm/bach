# 0232: How bach-wm starts programs

Status: Accepted

## Context

`bach-wm` starts programs when a key asks for one, such as the terminal on Mod+Enter. Bach starts `bach-wm` through its starter with a connection of its own in `WAYLAND_SOCKET` and `WAYLAND_DISPLAY` set for apps (ADR 0191, 0198), and ends `bach-wm` when it goes or is restarted. A program `bach-wm` starts is an app like any other: it must not hold `bach-wm`'s connection, must not end with `bach-wm`, and must not be left as a zombie.

## Decision

1. **Each program starts in a process group of its own**, so a signal to `bach-wm`'s group never reaches it, with `WAYLAND_SOCKET` removed from its environment and its standard input, output and error on `/dev/null`. `wayland-client` marks the connection's descriptor close-on-exec when it takes it, so the program cannot inherit it.
2. **A thread of its own starts and reaps the programs**, so starting a slow program never holds a round: the main loop hands it each program through a queue of at most 64 and refuses one more, and the thread reaps finished programs at least once a second. At most 256 of them may run at once; another is refused and `bach-wm` says why.
3. **The terminal** is `$TERMINAL`, split at spaces, or else the first of `kitty`, `foot` and `alacritty` found on `PATH`, or else `kitty`.
4. **`bach-wm` writes what it has to say to its standard error from a thread of its own**, through a queue of at most 256 lines; a line that finds the queue full is dropped, so the main loop never waits for whoever reads, and a closed pipe is ignored. Only its last words before it ends wait, for at most a second.

## Consequences

- `crates/bach-wm/src/start.rs` with its tests.
- Under `bachctl wm take`, `bach-wm` runs in the person's terminal and passes on the descriptors that terminal gave it, apart from Bach's connection; under Bach's starter it has none (ADR 0191).

## In plain words

When you press Super+Enter, bach-wm starts the terminal as a separate program that does not die when bach-wm restarts and cannot touch bach-wm's line to Bach.
