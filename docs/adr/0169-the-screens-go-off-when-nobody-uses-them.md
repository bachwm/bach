# 0169: The screens go off when nobody uses them

Status: Accepted, partly superseded by 0718 (rule 1: on battery a second setting can count, and the picture gets darker half a minute before the screens go off)

## Context

ADR 0110 lets `bachctl screens off` switch every screen off and left the timer that does it by itself to M6: its rule 5 lights the screens again with any key, "until M6 gives Bach input and an idle rule". Bach now hears every keyboard and mouse of the seat (ADR 0163). Bach by itself only switches the screens off, after 10 minutes by default, set in the settings file; locking when idle is the lock tool's job.

Apps that show a video and tools like `swayidle` take part through two Wayland protocols; they follow in the next PR. This one is the clock.

## Decision

1. **A top-level setting `screens-off-after-minutes`** takes a whole number from 0 to 1440. Left out, it is 10. Zero means never.
2. **Use is a key pressed, a button pressed, a move of the pointer or a scroll,** on any device of the seat, also on the keys Bach keeps for itself (the console switch, the quit keys). A key or a button let go is no use: the Enter that runs `bachctl screens off` must not light the screens again when it comes up.
3. **When nobody used the seat for that long, Bach switches the screens off** exactly as `bachctl screens off` does (ADR 0110), and says why in the black box. The clock is looked at once a second.
4. **Any use lights the screens again,** whoever switched them off, and starts the clock over. This replaces ADR 0110 rule 5, which counted only keys. `bachctl screens on` also starts the clock over.
5. **The clock stands still while the session is on another console** and starts over when it comes back. While the machine sleeps it stands still too, as the system's monotonic clock does.
6. **A saved settings file with another time starts the clock over** (ADR 0088). One with the same time changes nothing.
7. **Safe mode and the nested window have no clock.** Safe mode ignores the settings file and is what the hardware tests run (ADR 0035), which must not see their screens go dark after 10 minutes in which nobody touched the machine; the nested window switches no screen off.

## Consequences

- `bach_config::Settings` gains `screens_off_after_minutes`; tests in `crates/bach-config/src/tests.rs`.
- `crates/bach-core/src/backend/idle.rs` holds the clock, tested on its own; `tty.rs` tells it each use, asks it every second, and calls the driver's `standby` and `rouse` as `bachctl` does.
- The long run (ADR 0046) gives Bach a settings file with `screens-off-after-minutes 0`, so that its two screens stay lit for hours.
- No VM test: the shortest wait is a minute, and the VM has no input device to wake it. The path to the dark screens is the one the VM test already runs for `bachctl screens off`.

## In plain words

Bach now switches the screens off by itself after 10 minutes in which nobody touched the keyboard or the mouse, and any key or mouse move brings them back. The settings file can change the time, for example `screens-off-after-minutes 30`, or switch it off with `screens-off-after-minutes 0`. Video players that keep the screens on come in the next step.
