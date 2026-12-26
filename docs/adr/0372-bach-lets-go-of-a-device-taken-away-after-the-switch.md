# 0372: Bach lets go of a device taken away once the console switch is done

Status: Accepted

## Context

ADR 0074 covered a console switch asked with Bach's own keys and left one started by someone else for later (its rule 4). On 2026-12-23 at 16:14 the laptop showed that case with no keys pressed: a monitor came back, two Hyprland sessions in the background crashed on it, one of them was greetd's, and greetd started its login screen again on console 1. That took the console from Bach, and Bach's main loop stood still for 2.2 seconds "while reading the keyboards", ending with the pause.

It is the cause found on 2026-12-20: logind takes the keyboards and mice away (revokes them) while it switches the console; libinput, inside Bach's reading of the keyboards, finds each gone and closes it; Smithay's libinput interface hands the close to libseat, which tells logind with `ReleaseDevice` and waits for the answer; logind answers only when the kernel has switched the console, about 2 seconds later.

The close itself needs no answer to be safe: the device is already revoked, and Bach reads nothing from it. Only logind's record of what the session holds needs the `ReleaseDevice`, and only before Bach takes that device again, which happens at the return.

## Decision

1. **Bach gives libinput its own interface to the seat.** It opens a device as Smithay's does. When libinput closes one, Bach keeps the device with its device number and tells the seat nothing yet.
2. **Before it opens a device, Bach lets go of every kept device with the same device number,** through the seat. A keyboard unplugged and plugged in again within seconds can get the same `/dev/input/eventN`: seatd would hand back the old device for that path, and logind's later `ReleaseDevice`, which names only the number, would take the new keyboard away.
3. **Bach lets go of the devices it keeps, through the seat, when the display is taken from it,** after libinput is put to sleep at the pause (and before a switch asked with its keys, ADR 0074). logind has then finished the switch and answers each in about a millisecond.
4. **While the display stays Bach's, it lets go of them once 5 seconds have passed without another device kept,** for a keyboard that was simply unplugged. A timer does it and looks again when it fires: a switch that begins just before it would fire keeps more devices, which moves the time on, so the timer does not ask logind in the middle of a switch whose pause comes within 5 seconds of the last device kept. When no timer can be set, Bach lets go at once.
5. **At most 256 devices are kept.** One more is let go of at once, as before.

## Consequences

- `backend/released.rs`: `Held` (the kept devices with their numbers, when they are due, the limit) and `LateRelease` (libinput's interface), with tests: kept until asked, a device opened again let go of first and left open, the due time moved by every device kept, at once past the limit, at once when the list is in use.
- `tty`: `hands_go` lets go of the kept devices after libinput sleeps; `after_dispatch` sets the timer `letting_go` when one is kept, and the timer sets itself again when the due time moved; the work is named "reading the keyboards" for the watchdog.
- ADR 0074 rule 4 no longer holds for a switch whose pause comes within 5 seconds of the last device taken away, which covers the 2.2 seconds measured on the laptop. A switch that takes longer can still make the timer wait for logind until the pause; that limit stays.
- The VM test cannot show it: its seat is seatd, whose answer does not wait for the console. No planted VM bug. The next run on the laptop with a switch from outside, for example `chvt` over ssh, must show no stand-still.

## In plain words

When something other than Bach switches the console, such as the login screen starting again, the login manager takes Bach's keyboards and mice away. Bach used to answer "I let go of it" for each one and wait for a reply, and the first reply only came after the kernel had finished switching, about 2 seconds later. During that time Bach was frozen.

Now Bach just notes which devices it has to let go of, and tells the login manager once the switch is done, when the replies come back in a millisecond. For a keyboard that was simply unplugged, it tells it once 5 quiet seconds have passed, and at once if the same keyboard comes back sooner.
