# 0756: A display reset does not wait until every screen is dark

Status: Accepted. Goes on with ADR 0114 and 0116, which took the waiting out of switching a single screen on and off.

## Context

When Bach starts, comes back from another console or starts over, it first switches every screen of the card off, because nobody knows what the program before it left. Smithay does this with one blocking request (`reset_state`).

On a laptop with an Intel chip that request took 1.0 to 2.4 seconds. Bach's main loop stood still for that time: apps, `bachctl` and the monitors of other graphics cards waited with it. Cards that only show are not concerned, since each is reset in its own thread (ADR 0753).

## Decision

1. **The request does not wait.** `kms::all_dark_later` sends the same change, every connector and plane let go and every lit CRTC off, with the flags of ADR 0116. The kernel sends a completion for each CRTC when it is off.
2. **The reset is done when all of these completions have come** (`flip::Resetting`). Until then the output model has its reset under way, as it has for a card that answers from its own thread (ADR 0753): it lights nothing on this card, a lock is not reported as seen, and screens asked off are not reported as off. Other cards go on, and this card draws for them meanwhile. After 5 seconds the model asks again, and since a completion is then still owed, that request waits (point 4).
3. **Before a sleep Bach still waits**, because the computer may sleep as soon as Bach says that it is ready. So does the end of a run. The driver says which of the two it needs (`Until`).
4. **Bach falls back to the request that waits** when a CRTC still owes the completion of an earlier frame, when the card takes only legacy requests, and when the kernel refuses, for example because a frame of the program before is still on its way. A refusal is written to the log.
5. Where no CRTC is lit, nothing is sent.

## Consequences

- The screens of that card are dark for as long as before. What goes on meanwhile is everything else.
- The virtual graphics card of the VM test answers at once, so the VM test shows that the way works, not that it saves time. That needs a real card.

## In plain words

When you come back to Bach from another console, Bach first asks the graphics card to switch everything off. Some cards need two seconds for that, and Bach stood still until they were done. Now it asks, goes on with its other work, and lights the screens when the card says that it is ready.
