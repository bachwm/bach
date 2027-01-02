# 0757: A late graphics card gets less work, not more

Status: Accepted. Changes rule 5 of ADR 0411, rule 4 of ADR 0294 and rule 3 of ADR 0755.

## Context

On a laptop whose Intel chip draws for its built-in screen and for two monitors on the NVIDIA chip, a page that counts its own pictures reached 37 to 39 a second on the 4K monitor, and in better minutes 51. Two rules of Bach made it worse just when the chip had too much to do.

- While effects are left out because the card was late, each screen was drawn whole at every refresh, also one on which nothing changed. The built-in screen and the smaller monitor drew 35 to 60 whole pictures a second with nothing new on them. Bach did so to have frames by which it could tell that the card keeps up again. They kept the card late.
- Bach draws ahead for a carried monitor only while its own part takes at most 20 ms, so that the main loop has time for apps. It counted the whole time until the card had finished the picture, though the main loop is free while it waits for that. With 17.0 ms for that and 3.2 ms to take the picture in, drawing ahead went on and off, and the monitor lost two pictures each time.

## Decision

1. **While effects are left out, a screen rests and is drawn in parts as always.**
2. **While effects are left out, time without frames is calm,** and so is a second with one or two frames that were not late. While effects are drawn, such time still says nothing. What starts the calm over stays as it was. When the effects go or come back, every screen at rest is looked at again.
3. **The limit of 20 ms is for the main loop's own time:** giving the picture to the card, and taking the finished one in. Whether drawing ahead is needed at all is still told by the whole time, with the waiting.

## Consequences

- The effects come back with the first frame after the calm. A screen at rest draws one every 10 seconds (ADR 0410), so they can come back up to 10 seconds later than before.
- On an idle desktop they come back though the card was not tried. When it is late with them again, the next calm must be twice as long (ADR 0294).
- When the processor draws, giving the picture away is the drawing itself, so there the limit counts as before.
- On that laptop, with `under-load keep-all`, which also lets idle screens rest, the page on the 4K monitor reached 48 pictures a second instead of 37 to 39, and its longest gaps went from 50 to 67 ms down to 35 to 40. What point 3 gains is not measured yet.
- One picture there still takes Intel and the main loop about 18 ms, more than a refresh. Nothing here changes that.

## In plain words

When the graphics chip could not keep up, Bach left out shadows and blurs, but at the same time it repainted every screen without a pause to see whether the chip had recovered. That is like asking a tired runner to run on the spot to show that they are rested. Now a screen on which nothing happens is left alone, and a quiet time counts as recovery. Bach also prepared the next picture for a 4K monitor on the second chip only when that kept it busy for less than 20 ms, and it wrongly counted the time in which it just waited for the chip.
