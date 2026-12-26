# 0117: A frame the busy card refuses is tried again

Status: Accepted

## Context

ADR 0115 and 0116 hold the card while a monitor switches on or off, until the kernel sends the completion of that switch. On a laptop (Intel i915, MST dock, Dec 20) frames of the other screens were still refused with "Device or resource busy" right after that completion: two at 49.8 s, 1.6 s after the 4K was switched off; one at 56.0 s, 2.4 s after it was switched on; two at 85.7 s, 1.6 s after the dock was pulled. The run before, with a switch-off that waited, had one, after a switch-on.

The kernel refuses a non-blocking request on a CRTC while its last commit has not finished (`stall_checks` in the atomic helpers). i915 adds the other lit CRTCs to a commit that switches a monitor when shared resources change (clocks, display buffer, the MST link), and sends the completion of a CRTC that goes dark before the commit is done with the others. Bach asks for the completion of the CRTC it switches only, so it cannot see when the kernel is done with the others. The refusal is harmless: the screen keeps the frame it shows. But Bach counted it as a failed frame, said it in its log and the black box, and counted it toward the three refusals in a row after which a screen is switched off and set up again (ADR 0107).

## Decision

- **A frame refused with `EBUSY` is not a failure**: `dumb::Unshown::Busy`, from the kernel's answer to a flip or a switch-on, on a card Bach drives itself or through Smithay. Every other answer stays a failure.
- **The screen tries again at its next frame**, with a new picture, and keeps showing its last frame meanwhile (`Pacer::busy`). The refusal is not counted toward ADR 0107's three in a row, nor as a display error.
- **The black box records the first refusal of a streak**, so a run shows that it happened; the streak ends with the next frame the card takes.
- **A card that stays busy for longer than a switch may take (5 s, `flip::SWITCHING`) is a failure**: from then on every refusal is counted as any other, until the card takes a frame, so ADR 0107 sets the screen up again after three of them.
- **A screen's first frame still fails when the card is busy**, whether it is handed over at once or after the GPU has finished it (`Screen::fresh`), and so does a mode change in place: the screen is not lit yet, and the model or ADR 0107 tries it again as it does any failed request.
- The hold of ADR 0115 and 0116 stays: without it, every switch would bring such refusals on every screen.

## Consequences

- The busy refusals of the laptop run no longer count as display errors or show in Bach's log. A screen refused this way skips a frame or a few.
- A card that never stops being busy is noticed 5 seconds later than before.
- VKMS never answers busy, so the VM test cannot show this; the next run on that laptop tells.

## In plain words

When one monitor is switched on or off, the Intel driver also redoes the other monitors, and it is busy with them a little after it tells Bach it is done. If Bach sends a frame to another screen then, the driver answers "busy". Bach counted that as an error. Now it just tries again with the next frame; the screen keeps the picture it had for those few milliseconds. Only if the card stays busy for more than 5 seconds does Bach treat it as an error.
