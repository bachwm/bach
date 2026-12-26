# 0371: Bach runs until it is ended

Status: Accepted

## Context

`bach-core --tty` stopped by itself after 60 seconds, or after the time `--for` gave it, a day at most (ADR 0007, 0046). That was right while Bach was something to try for a minute. Now it is used for daily work. A session that ends by itself after a day takes every open app and its unsaved work with it, which is exactly what Bach is there to prevent.

The limit was no protection against a Bach that hangs either: its clock is part of the main loop, so a loop that stands still never reaches it.

A run without an end also means that nothing may grow without an end. Bach's black box holds 8 MiB at most (ADR 0045). What Bach prints had no limit: `scripts/hands-on.sh` writes it into `bach.log`, together with what the window manager, `xwayland-satellite` and `Xwayland` print, and one of them that complains about each frame could fill the disk in time.

## Decision

- **Without `--for`, `bach-core --tty` runs until it is ended**: by Ctrl+Alt+Backspace, by a stop signal, or by a fault. This replaces the 60 seconds of ADR 0007 and 0046.
- **`--for SECONDS` stays, from 1 to 86400.** Every run that nobody sits in front of gives it: the VM test, the long run and the test on real screens do so already.
- **`scripts/hands-on.sh --tty` gives no limit unless `--minutes` asks for one.** `--minutes` without `--tty` is refused, where it was ignored before.
- **`hands-on.sh` keeps its logs small.** Once a second, and once more at the end, it looks at `bach.log` and `terminal.log`. One that is over 4 MiB has its last 4 MiB copied to `<name>.old`, in place of an older copy, and is emptied. When the copy cannot be written, the log is left as it is until the next look. The programs keep writing into the same file, which is open for appending, so none of them notices.

## Consequences

- Whoever types `bach-core --tty` by hand gets the screens back with Ctrl+Alt+Backspace, no longer by waiting.
- Lines written between the copy and the emptying are lost, and a program that writes very fast can take the log over 4 MiB until the next look. The logs are for reading after trouble; the black box is the complete record.
- Someone who starts `bach-core` without the script and sends its output into a file has to keep that file small themselves.
- Bach has run for 24 hours in the VM without growing (ADR 0046), and no longer than that anywhere. The seven-day run on real hardware stays with M8 (T8.06).

## In plain words

Bach used to stop by itself: after a minute, or after a day when the script started it. Now it runs until you end it with Ctrl+Alt+Backspace. Tests still tell it when to stop.

Because it can now run for weeks, the script also keeps its log files from growing for ever: each one keeps about its last 4 to 8 MB.
