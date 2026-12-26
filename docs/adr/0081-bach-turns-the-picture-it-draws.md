# 0081: Bach turns the picture it draws

Status: Accepted

## Context

A block of the settings file can say that a monitor is turned (ADR 0056), and the desktop counts a turned screen with its sides swapped (ADR 0057, 0080). The picture Bach draws on a screen, the number of the place in the middle and a frame counter in the corner (ADR 0030), was still drawn as if the monitor stood as it was built. On a monitor standing on its side the digits lay on their side.

Bach draws on the CPU into the buffer the display shows. The display itself is not asked to turn anything: whether a card can do that differs from card to card, and the CPU can always do it.

## Decision

1. **The picture is drawn for the screen as a person sees it, then laid onto the screen.** For a monitor turned to the right or to the left, the picture is fitted to the height as width and the width as height. Each piece of it is then moved to where the turn brings it. `turned right` is a quarter turn clockwise seen from in front (ADR 0056 rule 6): what a person sees in the top left corner is drawn in the bottom left corner of the screen as it was built. For `turned left` it is the top right corner, for `upside-down` the bottom right one.

2. **Bach turns it; the display is asked for nothing.** No property of the display is set for the turn, so a turn can never be a reason for the display to refuse a screen.

3. **The display's part of Bach knows the turn before the screen is lit.** The driver tells it how every connected monitor is turned whenever it has looked at the hardware, before it asks for a screen to be lit. So the first picture on a screen is already turned. A turn needs only the monitor's name and the settings, not the mode.

4. **A scale does not change this picture.** The digits are sized by the screen they are on, so that they can be read from across the room. A scale changes how big the screen counts on the desktop, not Bach's own picture.

5. **Not in this record:** turning what applications draw. Nothing of theirs is shown yet.

## Consequences

- `bach-core`: `counter::picture` gives the pieces of the whole picture for a screen and its turn; `counter::as_seen` and `counter::onto_the_screen` are its two steps. `backend::paint` only draws the pieces. `Display::turned` carries the turns to the card, which keeps them per socket as it keeps the places. The hello world window is never turned.
- The picture of a screen that is not turned is the same as before, piece for piece.
- Tests in `bach-core`: how a turned screen is seen; where the top left corner lands for each turn, and which way right and down go; every piece stays on the screen and keeps its area, and no two pieces become the same piece, for five screen sizes and every turn (pieces that touch or overlap before the turn, as the bars of an 8 do at their corners, still do after it); the whole picture of a turned screen is the fitted picture laid onto the screen, and differs for right and left; the display knows the turn of every monitor before any screen is lit; a monitor that says who it is late is turned from then on, and a monitor that is gone is forgotten.
- The VM test cannot see a picture, so no bug is planted there. Whether right and left are the right way round is checked by the corner tests, and by eye on a real monitor.

## In plain words

When you tell Bach that a monitor stands on its side, the big number and the frame counter Bach draws on it now stand upright for you.

Bach does the turning itself, when it draws. It does not ask the graphics card to do it, because not every card can.

A scale does not make the number bigger or smaller. The number is always sized to be read from far away.
