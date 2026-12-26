# 0599: The script of the login can be the text login alone, and says which greetd runs it

Status: Accepted

## Context

A person will choose between two logins with one command ([RFC 0054](../rfc/0054-packaging-and-release/rfc.md), "The login"): the drawn one, with the text login behind it, or the text login alone. The script of [ADR 0593](0593-a-script-stands-between-greetd-and-the-logins.md) knows only the first of the two. greetd could start the text login by itself, but greetd ends when a login ends without a session, and systemd gives up on it after five times. So the text login needs the script as much as the drawn one does.

There is a second need. A package of Bach must not be removed while a greetd runs that starts our login: it read its settings when it started and goes by them until it ends, also after somebody changed the file. Nothing on the computer says from outside which settings a running greetd has read.

## Decision

1. **`bach-login-start --text` leaves the drawn login out.** Everything else is the same: five tries with growing pauses, then the line that asks for Enter. Any other word is ignored, so a mistake in greetd's settings never leaves a computer without a login.
2. **The script writes one line into `/var/lib/bach-login/greetd`** each time it starts: the kernel's number of this start of the computer (`/proc/sys/kernel/random/boot_id`), the process number of the greetd that runs it, the time at which that greetd started, as field 22 of `/proc/PID/stat` gives it, and `gui` or `tui`. The four are separated by spaces. The last one says how greetd was told to start the login, and stays `gui` when the text login had to take over: that greetd starts the drawn one again at the next logout, also when its settings say something else by then.
3. **Who reads that line compares the first three.** When a process with that number and that start time is there in the same run of the computer, it is a greetd that starts our login. A process number alone could belong to another program by then.
4. **A line that cannot be written holds up no login.** The folder belongs to the login's user and can be missing. The script then goes on and says nothing about it. It writes a new file and gives it the name, so it never opens what lies there: a pipe that nobody reads would stop it for good. For that the script now needs `rm` and `mv` too.

## Consequences

- `bachctl login use tui` will write `bach-login-start --text` into greetd's settings, and `gui` the same line without `--text`.
- The user of the login can write anything into that file. It only decides whether a package may be removed, so a false line can at worst refuse a removal or allow one that ends in the text of a missing file. It gives no rights.
- On a system that hides other users' processes (`hidepid`), the script cannot read greetd's start time and writes nothing. A reader then does not know whether a greetd runs with our login, and has to say so.
- Tests: `xtask/tests/login_start.rs` runs the script with `--text` through three rounds of failing text logins, in which the drawn one is never started, and compares the line with what `/proc` says, for both logins, also when an old line or a pipe lies in its place. In all its other tests the folder is missing. The VM test compares the line with the real greetd.

## In plain words

You can now have Bach's text login without the drawn one. For example, on a computer whose graphics card makes trouble you may prefer plain letters from the start. It is as patient as before: when it fails, it tries again and never leaves you with nothing.

The login also leaves a small note that says "I was started by this program, at this time". When you later remove Bach, the package can see from that note that your login still needs it, and says so instead of taking your login away.
