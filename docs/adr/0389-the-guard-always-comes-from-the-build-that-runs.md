# 0389: The guard always comes from the build that runs

Status: Accepted

## Context

The guard of ADR 0388 decides whether a password opens the session. Bach starts programs through its starter (ADR 0191), which so far does two things with every program: it looks the name up in `PATH`, and it passes on Bach's own environment with a few names added.

Both are wrong for the guard. `PATH` can begin with a folder that any program of the person can write to, so another program named `bach-guard` could take its place. The environment can hold names that change what a program does, such as another address for the system's message bus. A third problem comes with updates: Bach runs for weeks, and an update replaces the files on the disk meanwhile. The guard on the disk can then be of another build than the Bach that runs, and the words between them have no version (ADR 0388 rule 2).

A lock program that speaks `guarded 1` needs a small part of this too: `contracts.md` promises it that `WAYLAND_DISPLAY`, `WAYLAND_SOCKET`, `DISPLAY` and `WAYLAND_DEBUG` are not there.

## Decision

1. **The starter opens `bach-guard` once, when it starts itself,** beside its own file, which is `bach-core`, and copies it into memory (`memfd`). The kernel seals the copy: from then on nobody can write to it, the starter included. Every guard is started from that copy (`/proc/self/fd/N`). The starter never looks for the guard anywhere else, and not again later.
   - An open file alone would not do. It outlives an update that puts a new file in its place, but not a program that writes into the old one. The kernel refuses that only while the program runs, and the guard runs only while the session is locked.
   - Some systems forbid to run a program from memory. There, and only there, the starter runs the open file itself: when the kernel refuses to make the copy or to run it for want of permission, or knows no such copies. So only there an old Bach can still meet a new guard, and only when somebody wrote into the old file; package managers put a new one in its place.
2. **When the file is not there, is no ordinary file or cannot be copied, each start of the guard fails and says so.** Opening it never waits, whatever it is. A file is not copied when it is larger than 512 MiB or than any file may become that Bach writes (`ulimit -f`), or when somebody writes to it meanwhile. Bach itself runs on: without a guarded lock program nobody needs the guard.
3. **The guard gets nothing but its line and the language.** Its line to Bach is its standard input. Of the environment it gets `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` and `LANG`, as the checker does (ADR 0387).
4. **Bach asks for it with a message of its own,** which holds a number and the line and nothing else. So no setting and no mistake in Bach can make the starter start another program as the guard, or the guard with other arguments.
5. **The guard is bound to Bach** like the window manager (ADR 0198): the starter ends it when it loses Bach.
6. **A program can be started without some of the names in Bach's environment.** The message for that carries a list of names, at most as many as may be added.

## Consequences

- A package has to put `bach-guard` into the folder of `bach-core`. `cargo build` does so.
- After an update the old guard is used until Bach is started anew, like the old Bach itself.
- Who can write to the folder of `bach-core` can replace the guard before Bach starts, and Bach as well. On an installed system only root can.
- `ps` shows the process with the name `bach-guard` among its arguments. Its short name is the number of the handle, because the kernel names a process after the path it was started from, and its file is shown as `memfd:bach-guard`.
- Bach's starter holds one copy of the guard in memory, about as large as the file.
- Nothing asks for the guard yet. The next ADR does.
- Tests: the starter's messages (`starter/wire.rs`); a real starter beside a stand-in guard, which tells what it was given: its name, no argument but its own, exactly the four names of the language, three handles and its line, also after the file on the disk was replaced by another one or written into; a guard that is missing, too large, or a pipe that nobody writes to, is said, the one in `PATH` does not run, and the starter goes on (`tests/guard.rs`); the sealed copy, the file itself only where the copy may not be made or run, and every other trouble with the copy said (`starter/guard.rs`); a program that is started without two names has the others (`tests/starter.rs`).

## In plain words

The guard is the small program that says whether your password was right. So it matters which file is run. Bach takes the one that lies beside itself, copies it into memory at its own start and seals the copy. Another program with the same name cannot sneak in, and an update of the system while you work cannot mix an old Bach with a new guard.
