# 0266: Bach writes down why an app was let go

Status: Accepted

## Context

When an app breaks a rule of the Wayland protocol, the server tells it so with a "protocol error" and closes the connection. Most apps end then. What a person sees is an app that is gone, or a line such as Chromium's `Fatal Wayland communication error: Broken pipe`, which says the same whether the app broke a rule or Bach itself went away.

Chrome had such a broken pipe in the first days of Bach's daily use. Afterwards nobody could say what it was: Bach's log and its black box had no word about it. Bach wrote a line only when an app went over its allowance (ADR 0120), not when it broke any other rule, and not when the Wayland library closed the connection, for example because the app did not read (ADR 0267). And that line named the number of the process, which means nothing once the process has ended.

## Decision

1. **Every app that Bach lets go gets one line**, whichever part of Bach, Smithay or the Wayland library decided it. The library tells Bach the reason when it closes a connection, so there is one place for all of them. An app that closes the connection itself, or that is killed, gets none.
2. **The library says its own reasons too.** When it closed a connection for a reason of its own, it called that "closed", as when an app goes by itself. Now it says which it was: the app did not read and too much or too many files waited for it, the app sent too many files or not all of them arrived, the app sent something that is no valid request, Bach could open no file to send, or the system refused to hand the app a file. When Bach gives a reason and the app has no room left to be told it, that reason counts, and not that the app did not read. This is a sixth fix in Bach's copy of `wayland-backend` (ADR 0121).
3. **The black box** gets what Bach itself says: the number of the process, the kind of object and the number of the error, or the reason in Bach's own words. For example `a Wayland client (process 4711) was disconnected: it broke a rule of xdg_surface (error 3)`, or `…: it did not read what it was told, and too much waited for it`. It gets neither the program's name nor the text of an app's error, because a text can hold what an app wrote (ADR 0045 keeps that out).
4. **Bach's log**, which the person who started Bach reads, gets the text of the error and the program's name too: `…: xdg_surface has never been configured; the process is chromium`. The name is what the kernel called the process when it connected, because it may have ended by the time the line is written. Both are cut at 200 letters, and letters that would move the cursor or start a new line are written out.
5. **At most 16 lines wait** for the end of one turn of the loop, as before for the allowances. The lines are the last thing Bach does in a turn, so they are there also when an app was let go while Bach wrote to it. The log stops after as many remarks as for all others; the black box goes on.
6. **The window manager** is called that in its line, without a number or a name: Bach made its connection itself before the program started (ADR 0191), so all that the kernel could say of it is Bach's own number. It gets no line for an error that Bach has said already in words of its own (`Bach let its window manager go: …`, ADR 0193), and one for every other reason.

## Consequences

- `wayland/farewell.rs` holds the lines. The two hosts of the Wayland server, the real screens and the window, ask for them at the end of each turn.
- The line about an allowance is what it was, with the program's name behind it in the log.
- An X11 app never appears here by itself: Bach knows only the one connection of `xwayland-satellite`.
- About ADR 0267: its 37 seconds are for an app that hears only where the pointer is. An app that also asks how far the mouse moved, such as a game, gets 60 bytes instead of 28 for each report, so 1 MiB is full after about 17 seconds of a mouse at 1,000 reports a second.
- Tests: an app that breaks a rule, one that goes over an allowance, one that does not read, one that does not take its files, one that sends too many files or loses some, each of the broken requests of ADR 0120, a window manager, started by Bach or by hand, that sends nonsense, breaks a rule of Wayland or breaks a round, a system that hands over no file, a Bach that can open no file, an app that has no room for the reason, an app that is told twice, more than 16 apps in one turn, an error text with line breaks, control letters and 5,000 letters, and an app that goes by itself. In the VM test an app sends nonsense to Bach on its screens, and the line must be in the log with the program's name and in the black box without it. The two tests about files change what their whole process may open, so they are a test program of their own.

## In plain words

If Bach throws an app out, Bach's log now says which app it was and why: it broke a rule, it asked for too much, or it did not listen for too long. So the next "broken pipe" of Chrome can be explained by reading the log.
