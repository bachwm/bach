# 0073: The loop names the work of the seat, the keyboards and the plugs

Status: Accepted

## Context

ADR 0109 rule 4 has the main loop name its work before a call that can wait, so that the watchdog can say what the loop was doing when it stood still. Work without a name is said as "between two pieces of work".

Both runs on the laptop on 2026-12-19 show the main loop standing still for 2.0 seconds "between two pieces of work", right before a console switch, ending when Bach hears that the seat took the display away. The seat's own work happens inside the event source that reads the seat (libseat's dispatch, which answers logind's "pause this device" with a call that waits for logind), and Bach's own answer to the pause lets go of the keyboards and the card. None of that had a name, and neither had the reading of the keyboards, of plugged devices, or the output model's turn.

## Decision

1. **An event source can carry a name for all of its work.** `watchdog::Named` wraps a calloop source and sets its marker for the whole of its dispatch, the library's own reading included, not only for Bach's callback.
2. **The seat's source is named "asking the seat",** the keyboards' "reading the keyboards", and the source that hears devices plugged in or out "hearing what was plugged in or out".
3. **Bach's answer to a pause names its two waits:** letting go of the keyboards ("reading the keyboards") and letting go of the graphics card ("letting go of the graphics card"). Taking the keyboards back when the display is Bach's again is named "reading the keyboards" too, also when it happens on a later tick, outside the seat's source.
4. **The output model's turn is named** "while the output model decides". Calls the turn makes that have their own name keep it.

This only names; it changes no wait. Once a run on the laptop says where the 2 seconds go, a fix gets its own decision.

## Consequences

- `watchdog`: `Doing::{Keyboards, Plugs, LettingGo, Turning}`, and `Named<S>`, which forwards every call of calloop's `EventSource` to the source it wraps.
- `tty`: the libinput, seat and udev sources are inserted named; the `Pulse` is made before them and handed to the card.
- Tests: a named source is marked while it is dispatched and not after; every kind of work is said differently. Taking the marker out of `Named` was tried once and the test failed.
- The VM test cannot show it: its stall is the seat that does not answer when a card is opened, which already has its name (ADR 0109). No planted VM bug.

## In plain words

Bach has a helper that writes down when Bach stood still and what it was doing. On the laptop, right before you switched consoles, Bach stood still for 2 seconds and the helper could only say "between two pieces of work": the step it was stuck in had no name.

Now the steps around a console switch have names: talking to the seat, reading the keyboards, letting go of the graphics card, noticing plugged devices, and deciding what the screens should do. Your next X1 run will tell us which one takes the 2 seconds, and then we fix that one.
