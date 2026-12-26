# 0070: A failure while the kernel says the display is not Bach's

Status: Accepted

## Context

ADR 0018 rule 4 holds every display failure for one second. When the seat takes the display for a console switch, it does so a moment before it tells Bach, and a frame sent in between fails with "permission denied". If the notice of the switch arrives within that second, the held failures are dropped. Otherwise they are counted as display errors.

The second is measured on the clock. A test on a laptop on 2026-12-19 (Intel, three monitors, a console switch with Ctrl+Alt+F4) showed where that goes wrong:

- About 222.1 s into the run the main loop stood still for 2.0 s ("between two pieces of work"). The seat took the display during that time.
- At 224.332 s the loop turned again. Three frames failed with "permission denied", and the tick right after found them older than a second and counted them: "display errors: 3".
- At 224.340 s, 8 ms later, the notice "taken away" was read. Nothing was left for it to explain.

The notice had been waiting while the loop stood still. A clock-measured second cannot tell "nobody explained it" from "the explanation was not read yet". The same can happen the other way round: if the notice is read first after such a stand-still, failures from before it are older than a second and are counted too (ADR 0018 rule 4, last sentence).

ADR 0026 gave Bach a way to ask the kernel directly whether the display is its own: a test-only commit with nothing in it, which the kernel refuses with "permission denied" when Bach does not own the display (`Display::owned`).

## Decision

1. **Bach asks the kernel when a display failure happens.** Before the failure is held, Bach asks whether the display is still its own (ADR 0026's question).
2. **If the kernel says the display is not Bach's, the failure waits for the seat's notice, however long that takes.** The seat has taken the display and owes Bach a "taken away" notice. When that notice comes, the failure is dropped like any other held failure, whatever its age. The one-second limit does not apply to it. A card that goes away does not end the wait either: it explains only the failures of its last second (ADR 0041), and only those from while the display was Bach's. The seat's notice is about the session, not the card, so it can still come after the card has changed.
3. **Such a failure is still counted when the notice never comes.** It is counted when it is pushed out by more held failures than ADR 0018's limit of 16, or when Bach stops. A seat that takes the display without ever telling Bach is therefore still seen, at the latest when Bach ends.
4. **A frame refused while the display is not Bach's does not count toward "three in a row".** ADR 0107 switches a screen off and sets it up again after three refused frames in a row, and counts a display error then. Such a frame is asked about first: when the kernel says the display is not Bach's, the screen waits the usual second before it tries again (ADR 0018 rule 5), but the refusal is not counted, so it can neither start that recovery nor count its error. A refusal while the display is Bach's counts as before, and the count is not started over.
5. **If the kernel says the display is Bach's, everything stays as in ADR 0018.** The failure is held for one second and counted unless the notice of a switch arrives in time.
6. **A card where the question has no answer keeps the old rule.** On a card without atomic mode setting, or with no card at all, `owned` answers yes (ADR 0026), so the failure is held as before.

## Consequences

- `bach-core`: `Driver::doubt` asks `display.owned()` and passes the answer to `Driver::doubt_as`, which tells `Doubts::hold` whether the failure waits for the seat. For a refused frame, `State::frame_failed` in `tty.rs` asks once, before anything else, and uses the answer twice: `Pacer::refused` counts the refusal while the display is Bach's, `Pacer::refused_by_the_seat` only waits; then `doubt_as`. `Doubts` keeps that mark with each held failure: `unexplained` passes over the waiting ones, `explained` drops them, `card_gone` (what `Driver::card_replaced` calls) keeps them, `rest` and the limit of 16 count them. The question is asked only when something failed, so it costs nothing while frames succeed. A screen that keeps failing asks once a second at most, because a refused frame is tried again after a second (ADR 0018 rule 5).
- Nothing new is printed: a failure the seat explains disappears silently, as before.
- What it does not change: the one-second rule for failures while the display is Bach's, and the main loop standing still for a second when a screen is set up or switched off. That stand-still is the subject of M4's work on requests that do not wait for the screen.
- Tests: the pacer waits after a refusal by the seat as after any refusal and does not count it, so two refusals and one by the seat are not three in a row. `Doubts` passes over a waiting failure however old, drops it at the notice, keeps it when a card goes away and counts it at the end. On the driver: a failure while the stand-in display says it is not Bach's is no error at the tick two seconds later, at the "taken away" notice or at the stop after it; with no notice it is counted when Bach stops, also when the card was changed five seconds after it, and a notice that comes after such a change still explains it; a failure while the display is Bach's is still counted when nothing explains it.
- `State::frame_failed` itself has no unit test, as nothing in `tty.rs` that needs a real card has; it is two calls on the tested pieces.
- The planted VM bug "the seat is believed about a display that the kernel denies" (ADR 0026) used to be caught also by its display errors: frames sent on a display the kernel denied were counted. Now they wait for the seat's notice, which comes later in that run, so the bug is caught only by Bach not saying that the kernel denied the display, and the list now expects that alone.
- No new planted VM bug: the VM test cannot make the main loop stand still at the moment of a console switch, so it cannot show the race. ADR 0026 saw the same race in the VM now and then ("display errors: 1" after quick switches); that run may now pass where it failed before.

## In plain words

When you switch to another console, the system takes the screens from Bach first and tells Bach a moment later. A frame Bach sends in between is refused with "permission denied". Bach knows this happens, so it waits a second for the "taken away" message before it calls the refusal an error.

On the laptop Bach was stuck for 2 seconds just as you switched. When it got going again, the refusals were already "more than a second old", so Bach counted three errors. The "taken away" message was right behind them in the queue, 8 milliseconds later.

Now, when something fails, Bach first asks the system directly: "is the display still mine?" If the answer is no, Bach waits for the "taken away" message however long it takes, and then forgets the failure. Only if that message never comes does the failure count, at the latest when Bach stops. If the answer is yes, it waits the second as before.
