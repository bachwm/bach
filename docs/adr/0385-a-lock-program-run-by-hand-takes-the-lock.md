# 0385: `bachctl lock take PROGRAM` gives the lock to a program run by hand

Status: Accepted

## Context

Bach locks first and then starts the lock program of the settings (ADR 0383). `bachctl lock take`, run on another console, starts that program anew when it hangs or failed too often. That does not help in three cases:

- The program itself is broken, for example after an update.
- The settings name no lock program, or none any more.
- Bach's starter is gone (ADR 0191). Then Bach can start nothing at all, and only ending Bach was left, which costs the session.

RFC 0055 promises that a person who can log in on another console always gets back into a locked session (goal G4). For the window manager the way is known: `bachctl wm take` gets a connection from Bach and runs the program itself (ADR 0205).

## Decision

1. **`bachctl lock take PROGRAM ARGS...` runs that program in the person's terminal and gives it the lock.** Bach makes a new connection and hands one end to `bachctl`. The program finds it in `WAYLAND_SOCKET`, with the names of the session around it as `bachctl wm take` sets them. Bach starts nothing for this, so it works without the starter. `bachctl` does not wait beside the program, as it does for a window manager: its own process becomes the program (`exec`). So the process that asked Bach is the one that has the lock, and the terminal sees how the program ends.
2. **It works in every locked state and in no other.** Bach may have given up, wait for a restart, or have a program that holds the lock but does not open it. The lock may also be one that some program took while the settings had no `lock` block. While the session is open, the request is refused and the program is not run.
3. **The session is locked all the way through.** The program before loses the lock and its connection in the same step in which Bach takes the request. The new connection is handed over once the first process of the program before has ended, or after 3 seconds, as between two programs that Bach starts itself (ADR 0383 rule 5). `bachctl` waits 8 seconds for that.
   - This holds when the program before was run by hand as well. Bach asks the kernel which process stands behind the request and keeps a handle on it (a pidfd), which can never mean another process later. When that program is over, Bach does what its starter does for the others: it cuts the connection, sends TERM half a second later and KILL a second after that, and hands the lock on as soon as the process has ended. It looks every 50 milliseconds, for 3 seconds at most, and never lets go of a process that still runs without the KILL, also when Bach itself stood still meanwhile. So the emergency key and the next `bachctl lock take` also get rid of a program run by hand that hangs or was stopped.
   - Bach signals no other process than the one that asked for the lock, and only after that one got it.
4. **The last request wins.** One request waits at a time. When another `bachctl lock take` comes meanwhile, with a program or without, the one that waits hears that it got nothing. A connection that was handed to nobody is closed and counts as a program that failed. When Bach cannot make the connection, the asker hears that, and not that somebody else was quicker.
5. **From then on the program is a lock program like any other.** It alone may ask for the lock and has 10 seconds for that. Only its yes opens the session, and not while another console is shown. So the person goes back to Bach's console before typing the password. Bach knows it by its connection, never by a name.
6. **When it goes without opening, the program of the settings follows,** as after a crash, with all the restarts of the settings minus this one. When the settings name none or the starter is gone, Bach gives up as before, and `bachctl lock take PROGRAM` works again. `Ctrl+Alt+Shift+Return` ends it as well and starts the one of the settings.
7. **It speaks the contract `plain`,** so it checks the password itself. `--contract plain` may be written before the program. Every other contract is refused by `bachctl`, with the word that it cannot do that yet: `guarded 1` comes with the guard.
8. **What is told.** `bachctl status` says that the lock is held by a program of `bachctl lock take` and what follows it. Wherever Bach has no program to start, the status, the answer of `bachctl lock take` and the message about giving up name this command, with `swaylock` as an example. The status names its process while that runs. The black box records that a lock program run by hand was asked for, and, once the connection really went out, that the lock was handed to one, with its process and never its name.

## Consequences

- G4 of the RFC holds for programs that check the password themselves. Any lock program that is installed will do; `swaylock` is the usual one. Without any installed, only ending Bach is left.
- What counts for Bach is the program's connection. A program that stays in the foreground ends with the terminal in which it was started. Then Bach goes on as in rule 6, still locked. So the person logs out there only after the session is open. A program that goes into the background, as `swaylock -f` does, gives the terminal back at once and keeps the lock, also when that terminal closes. The process that Bach knows has ended then, so of such a program Bach can cut the connection but not wait for its end, as in ADR 0383 rule 5. Whoever wants to see in the terminal how the lock ends, or wants Bach to be able to end it, starts it in the foreground. And they should not forget to: a console that stays logged in is an open door beside the lock.
- Whoever can run programs as the person can take the lock this way. That is so for `bachctl lock take` already, and such a program could end Bach as well (RFC 0055, Security considerations). An app from a sandbox does not reach the socket.
- A request to Bach has a third kind of answer that comes later, beside the screenshot and the lock that is shown. Each has one bounded place to wait.
- Tests: a program run by hand after giving up, during a pause, beside a program that hangs or does not end, with no block at all, with the starter gone, with all 256 places taken, while another console is shown, with several requests at once, with nobody to fetch the connection, with one that never asks for the lock, with a connection that cannot be made, with a program that hangs and one that stays after it opened, and the emergency key against it (`wayland/lockers.rs`); the signals with real processes, one of them stopped (`wayland/life/runner.rs`); the answers and the status (`control.rs`); the words of the command, its wait, and that the process that asks becomes the program (`bachctl`, `tests/lock.rs`). The VM test kills Bach's starter and the lock program, takes the lock by hand, stops that program and takes the lock from it with a second one, kills that one, takes the lock again and opens. One new planted VM bug, caught.
- Not tried: `swaylock` and `hyprlock` themselves on a real console. The hands-on guide has the step.

## In plain words

When your lock program is broken, you no longer lose your session. Log in on another console, for example with Ctrl+Alt+F4, and run `bachctl lock take swaylock`. Go back to Bach: swaylock is there and opens with your password, and all your apps are still running. Log out on the other console afterwards. This works even when Bach itself can no longer start programs.
