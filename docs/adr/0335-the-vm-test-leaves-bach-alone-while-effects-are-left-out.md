# 0335: The VM test leaves Bach alone while effects are left out

Status: Accepted. Supersedes point 5 of ADR 0298.

## Context

Twice on one day the run that looks at the looks failed: the shadow, the round corners and the blur were not back within 60 seconds after fullscreen. `bachctl status` said that all effects were left out because the graphics card was late (ADR 0294).

Bach brings effects back one step at a time, each after 10 seconds in a row in which fewer than one frame in ten was late. Shadow and blur are back after two such steps. While they were missing, the test took a screenshot two or three times a second. In the VM the "graphics card" is the processor, and Bach missed about 3 refreshes for each screenshot: 434 for 137 of them in one failed run, 318 for 142 in the other. Six late frames in a second are enough to start the 10 seconds anew. So the test itself can keep the effects away for which it waits. The numbers fit that, but they do not prove it: a runner that is busy with other work could do the same.

## Decision

1. **While the same effects are left out, the test takes no screenshots.** It only asks `bachctl status`, at most ten times a second. It looks again as soon as that line changes or goes. It also looks after 12 seconds without a change, because the picture it waits for may have come without one, then after 24 more, and so on, each time twice as long. A change starts that at 12 seconds again. So a pause that Bach has doubled to 20 seconds gets its room as well.
2. **It waits for up to 120 seconds in all while effects are left out**, not 60. Two steps take at least 20 seconds, and Bach doubles the pause each time an effect that came back made it late again.
3. **Without strain nothing changes.** When `bachctl status` does not say that effects are left out, a look must still be there within 15 seconds.
4. **The run says how long each picture took**, so that a run that passes late can be seen.

## Consequences

- The looks must still come back in the picture. When Bach never brings them back, or says that nothing is left out and does not draw them, the run fails as before.
- A runner so busy that Bach is late without any screenshot for two minutes still fails the run.
- A strained run can take up to two minutes longer.

## In plain words

When the test machine is busy, Bach switches its pretty effects off and waits for a calm moment to switch them on again. The test kept asking for screenshots, and that alone may have been work enough to make the calm moment never come. Now the test waits quietly and looks again when Bach says that something changed.
