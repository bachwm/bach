# 0074: Bach lets go of the keyboards before it asks for a console switch

Status: Accepted, amended by 0372 (a switch someone else asks for no longer waits; rule 4)

## Context

ADR 0073 named the work around a console switch. The laptop run of 2026-12-20 (two switches with Ctrl+Alt+F4, a build that timed every call to the seat and to libinput) then showed where the 1.7 seconds go:

- Asking the seat for the switch takes 16 ms.
- Right after it, logind takes the keyboards and mice away (it revokes them). Bach is still reading the keyboards, and libinput finds them gone and lets go of each, which libseat tells logind with a call that waits for logind's answer.
- The first of those answers takes 1.7 seconds: logind is itself waiting while the kernel switches the console and redraws it on three monitors. The other twenty take 10 to 30 ms each.
- Bach's own letting go of the keyboards at the pause finds nothing left to do.

The kernel's switch takes its 1.7 seconds whatever Bach does; Bach's main loop only must not wait with it. When the keyboards are let go before the switch is asked, logind answers each in about 1 ms (the same run: letting go of them all at Bach's end took 20 ms), and logind then has nothing of Bach's left to take away.

## Decision

1. **A console switch asked with Bach's keys is sent after the turn,** not inside the reading of the keyboards, and only while the display is Bach's and no switch is already waiting.
2. **Before it asks the seat, Bach lets go of every key and button for the apps and puts libinput to sleep,** the same steps a pause takes (ADR 0163 rule 5). The pause that follows finds them done.
3. **When the seat refuses, Bach takes the keyboards back at once.** When the seat accepts but does not take the display away within 5 seconds, for example a switch to the console Bach is already on, Bach takes the keyboards back and says so. When libinput cannot take them back, Bach tries again every second, at most 10 times, while the display stays Bach's; a pause ends the tries, since the return after it takes the keyboards back anyway. After the tenth failure Bach says that the keyboards wait for the seat to give the display again.
4. A switch that someone else asks for, such as `chvt` from another console or over ssh, still finds the keyboards held and still waits as before. Moving the keyboards off the main loop would cover it and is a larger change, left for when it is needed.

## Consequences

- `backend/switching.rs`: `Switching` keeps the asked switch and the wait for the seat, with its tests: sent once, not while away, not twice, the keyboards back after 5 seconds, the wait ended by the pause, a failed return tried again every second, at most 10 times, and the tries ended by a pause.
- `tty`: `escape` only records the switch; `after_dispatch` sends it through `switch_to`; `hands_go` and `hands_back` are the steps the pause and the return share; a timer `give_back` ends a wait the seat never answers and carries the tries of `keyboards_back`.
- ADR 0163 rule 5 still holds for a switch Bach did not ask for.
- The VM test cannot show it: its guest has no keyboard. No planted VM bug. The next run on the laptop must show no stand-still at a switch made with Ctrl+Alt+F*n*.

## In plain words

When you press Ctrl+Alt+F4, Bach now lets go of your keyboards and mice first, while the login manager still answers in a millisecond, and only then asks for the switch. Before, it asked first, and the login manager took the keyboards away itself and then made Bach wait for an "I let go" answer for each, the first of which took 1.7 seconds while the kernel redrew the console.

If the switch never happens, for example you pressed the key of the console you are already on, Bach takes the keyboards back after 5 seconds. A switch started from somewhere else, like `chvt` over ssh, still makes Bach wait; that needs a bigger change and can come later.
