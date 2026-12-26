# 0267: An app that stands still keeps its connection

Status: Accepted

## Context

Bach tells an app what happens over the app's Wayland connection: the pointer moved, a key went down, draw the next frame. While the app is busy and does not read, this has to wait somewhere. First it waits in the kernel, which has room for about 280 small messages of one connection. Then it waits in the Wayland library inside Bach, which had room for 4,096 bytes. When that was full too, the library closed the connection and said nothing.

A moved pointer is one such message. In a test on `main`, an app that did not read was cut off after 425 movements of the pointer over its window. A mouse that reports 1,000 times a second does that in 0.4 seconds, one that reports 125 times a second in 3.4 seconds. Programs stand still for that long all the time: while they start, load a large page or wait for a disk.

Chromium showed it on Bach. It was stopped for a while with its window under a pointer that moved 500 times, and then went on. It wrote `Fatal Wayland communication error: Connection reset by peer` and ended with all its windows. When it writes before it reads, the same end is called `Broken pipe`. Chrome had a broken pipe in the first days of Bach's daily use; there is no log left to prove that this was the cause.

libwayland had the same limit. Since its version 1.23 a compositor can raise it, and sway and Hyprland set 1 MiB.

## Options

- **Tell an app that does not read about fewer movements.** Bach would have to know how much waits for each app, which the library does not say, and every other kind of message would still fill the 4,096 bytes.
- **No limit.** An app that never reads again, for example one that was stopped with Ctrl+Z, would make Bach grow without end.
- **More room, with a limit.** What the other compositors do.

## Decision

1. **Up to 1 MiB waits for one app** inside Bach, beside what the kernel holds. That is about 37,000 movements of the pointer: 37 seconds of a mouse that never rests at 1,000 reports a second, 5 minutes at 125. The library takes the room only when it is needed. An app for which more would have to wait is let go, as before.
2. **At most 256 files wait for one app.** Some messages carry a file, for example "write what you copied into this file". 1 MiB of those would be tens of thousands of open files in Bach. The library had no limit of its own here, because the 4,096 bytes kept the number near 256. Now it has one: an app for which a 257th file would have to wait is let go. This is a fifth fix in Bach's copy of `wayland-backend` (ADR 0121), and it holds only for the side that also has a limit on bytes, which is Bach's.
3. **`bach-core` names `wayland-server` as a dependency of its own.** It was in the build already, through Smithay. The function that sets the limit of rule 1 is there only when the feature `libwayland_1_23` is asked for, and Smithay does not ask for it. The feature adds nothing else that Bach uses, and no C library.

4. **What was an app's goes away at once when Bach lets it go.** The library clears away an app whose connection it closed only after some app has sent something. An app that is let go because it does not read is noticed while Bach writes, not while it reads. So its window could stay on the screen, and the app was not told, until another app said something. Bach now has the library clear away before it writes to the apps at the end of each turn of its loop.

## Consequences

- When the app reads again, it gets everything in order. Bach hands on what waits at the end of each turn of its loop, and with `--tty` that comes at least every 16 milliseconds.
- 256 apps that all never read could make Bach hold 256 MiB and 65,536 files. Both are bounded. The files fit beside the numbers of ADR 0121 only when Bach may open 524,288 files, as on a systemd system. They are not counted in the room for files of ADR 0120. Where Bach may open fewer, say 4,096, sixteen such apps could take all of them, and then another app can lose a file that it sends or should get, as ADR 0121 says for the files that apps send.
- An app is still let go without a word when the limit is reached. That Bach writes down why is the next step, in a pull request of its own.
- Bach does not tell the person that an app stands still, and does not offer to end it.
- X11 apps: `xwayland-satellite` is one app for Bach and gets the same room. Between it and `Xwayland` the old limit of 4,096 bytes stays.
- Tests: an app that does not read while the pointer moves 10,000 times over its window stays, another app is answered meanwhile, and the first one then hears all 10,000 movements in order; an app that never reads is let go alone, after more than 1 MiB, and then its window and its connection are gone although no app says anything; 306 files at once reach an app that reads; for one that does not, exactly 256 wait, and all of them are closed when it is let go. By hand: Chromium stopped for 20 seconds while the pointer moved 1,000 times over it, then clicked and typed into.

## In plain words

If a program was busy for a moment and you moved the mouse over its window, Bach could hang up on it, and the program died. With a fast mouse, half a second was enough. Chrome died that way in my trial, with the kind of message you once saw. Now a program can stand still for half a minute and more, and goes on where it was.
