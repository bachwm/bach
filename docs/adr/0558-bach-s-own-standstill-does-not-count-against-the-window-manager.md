# 0558: Bach's own standstill does not count against the window manager

Status: Accepted. Changes how rule 5 of 0192 counts the second of a round.

## Context

A window manager has one second to finish a round (ADR 0192). Bach counted that second by the clock. When Bach's main loop itself stood still in the meantime, for example while the graphics card was slow to show the first frame, it did not read what the window manager had already answered. Once the loop turned again, it found the second over and let the window manager go.

This was seen on Dec 25 with the package in a virtual computer without hardware help: showing the first frame took 2.8 seconds, and Bach dropped a `bach-wm` that had done nothing wrong. The next `bach-wm` found the note of the first one, took itself for a restart as ADR 0275 says, and did not start the `autostart` programs. The person had a session without a bar and without a wallpaper.

## Options considered

- **A longer limit for a round.** A window manager that hangs would then hold the screen longer each time, and a slower computer would still go over it.
- **Read what the clients said before looking at the clock.** It helps only when the answer has already come. After a standstill the window manager may not even have been sent the round yet.
- **Leave the time out in which Bach stood still.** Chosen. Bach already measures every piece of work of its main loop (ADR 0300).
- **Start the `autostart` programs again when the first `bach-wm` went early.** ADR 0275 decided against it, because a second bar is worse than none. It stays so. With this change the case it accepts is again as rare as it was thought to be.

## Decision

1. **A piece of work of the main loop that takes 100 milliseconds or longer is a standstill.** Work inside other work counts once. An ordinary frame stays below that, also on a slow computer. Work that still goes on counts with what it took so far: the window manager's answer is often read late in the same piece of work that kept Bach from reading it.
2. **An open round gets the time of a standstill back,** and so does the wait of at most 200 milliseconds for apps that draw anew. A round that began during the standstill has its whole second from the end of it.
3. **A round gets at most 10 seconds back in this way,** so a window manager that hangs is let go also when Bach stands still again and again. A round gets back only what lies between its start and now. Bach therefore remembers when each standstill began and ended, at most the last 16 that no round has asked for.
4. **The time that `bachctl status` and the black box tell of a round** is that of the window manager, without the standstill. The standstill has its own line there (ADR 0109, 0300).
5. **Work that the main loop does outside the pieces it measures** is not known and still counts.

6. **A program that hosts Bach's Wayland server may give each round more time,** with `Server::gives_rounds_more_time`. The tests of `bach-wm` do. They run `bach-wm` and the server on threads of one process, beside other jobs of CI, and there it can happen that the machine gives neither of them a turn for more than a second. Bach itself never asks for more time.

## Consequences

- A slow first frame, a driver that takes seconds to light a monitor or a disk that wakes up no longer costs the window manager.
- The other limits stay as they are: 10 seconds to take control (ADR 0198), and 256 waiting events (ADR 0196).

## In plain words

Bach gives its window manager one second to answer. Until now that second also ran while Bach itself was busy and could not listen, so on a very slow start Bach could send a healthy window manager away, and the bar and the wallpaper did not come. Now the second runs only while Bach can listen.
