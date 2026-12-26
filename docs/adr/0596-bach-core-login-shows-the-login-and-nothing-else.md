# 0596: `bach-core --login` shows the login and nothing else

Status: Accepted

## Context

All parts of the drawn login are there: the guard that speaks with greetd (ADR 0591), the login screen (ADR 0592), the script that greetd starts (ADR 0593), the rules of the login's life (ADR 0594) and the settings file (ADR 0595). What is missing is the mode of Bach that brings them together. RFC 0055 calls it "`--tty` with everything taken away that a login screen does not need".

## Decision

1. **`bach-core --login` takes no other word.** It lights the screens with the same code as `--tty`: monitors that come and go, the seat, a sleep, the lid, the time without use. No second path exists that could go wrong in its own way.
2. **What a login does not need is not switched off, it is never made.** No Wayland socket, no control socket, no window manager, no X11, no emergency terminal, no lock key, no quit keys. The login program is told of the Wayland interfaces that an app in a sandbox is told of, and of the lock's. So it cannot change the monitors, capture a screen or let another program in. Bach asks no other login to lock and tells logind nothing about a lock. The console keys work as always.
3. **It is locked from its first moment and has no way to open.** The screens belong to the login program in the way that they belong to a lock program during a lock. A login program that asks to open them is let go and counts as failed. The only good end is the end of this Bach.
4. **Bach starts the guard and the login program through its starter,** both bound to it. The starter learns one more own program, `bach-login`, and one more guard, `bach-guard --login`. Both files are opened when the starter begins, like those of the lock (ADR 0389), so an update cannot put other files in their place. Only that guard is told where greetd listens. Every other program of a login is started without `GREETD_SOCK`, and the starter of a session does not even keep the variable.
5. **The lines are those of the lock,** with the same limits: the first word within 2 seconds, a sign of life at least every 15 seconds, messages of a given form. The code is shared. What differs between `guarded 1` and `login 1` stands in one place, the `Contract`.
6. **A new pair of programs waits until the one before is gone,** for at most 3 seconds. Two guards at once would speak to greetd at the same time.
7. **The exit code tells the script what to do:** 0 when a session starts, 10 when Bach gave up, 1 for every other end, a stop signal and a fault included. Without a Wayland server or a starter there is no login, so Bach fails at once instead of standing there with black screens.
8. **It reads `/etc/bach/login.kdl` once,** at its start, within 5 seconds. The file counts only when it belongs to root and nobody else can write it, because it can name a program. In doubt, also when the path is a link that leads nowhere, the built-in settings count, and no name is shown (ADR 0595). A person's `config.kdl` is never read.
9. **Its black box lies in `/var/lib/bach-login/bach`,** wherever the user of the login has its home. It says what happened to the programs, without their names and without the reasons that the guard gives, since those can hold a user's name.

## Consequences

- What the login program asks of logind, a sleep, a restart or switching off, is heard and noted, and not passed on yet. That comes next, together with the watchdog that ends a login that hangs, and the picture of who logged in last.
- A line for the lock of a session and one for the login now go through the same code. A change to one is a change to both; the tests of both run on it.
- No answer of one guard means anything to the other: a word of the login's guard ends the guard of a lock and opens nothing, and a word of the lock's guard ends the guard of a login and starts nothing.
- Tests: 18 for the login's life with stand-ins on both lines and a real Wayland connection (`wayland/greetings.rs`), the starter with the real files beside it (`tests/guard.rs`), the settings file, the exit codes. Tried by hand in a VM with greetd 0.9 and PAM. A part of the VM test for it follows in a step of its own.

## In plain words

This is the Bach that you see when the computer has started and nobody has logged in. It lights your monitors as usual and shows one thing, the login screen.

It is a very small Bach. No app can connect to it, no key opens a terminal, and nothing can be asked of it from outside. When you have typed the right password, this Bach ends and your own begins.

If the login screen breaks, Bach starts it again a few times. If that does not help, Bach says so to the script that started it, and the text login comes.
