# 0030: A screen shows the number of its place

Status: Accepted; since 0350 a screen shows no number and no frame counter while a window manager is expected

## Context

ADR 0029 gives every real monitor a place and prints the places when `bach-core --tty` stops. Nobody can watch a last line while pulling cables. Until there are apps (M5), nothing else shows a place.

## Decision

- **After every look, the driver tells the display which place each connected connector has.** The display keeps only the latest list, so it is as long as the card has connected connectors.
- **`bach-core --tty` draws that number in the middle of each lit screen.** The digits are a third of the screen's height and made of the same bars as the frame counter. The frame counter stays small in its corner, and the two never overlap.
- **A screen is told its place before it is lit.** The look that makes the model light a screen is the look that gives it its place, and the driver tells the display first.
- **A number that does not fit is left out**, like the frame counter. The place is also left out on a screen so short that it would reach into the rows the frame counter uses (below 31 pixels of height). The window that `bach-core` opens inside another session shows no place: it is not a monitor.
- **The VM test does not check the picture.** Its guest reads the kernel's state, not the pixels. The size and position of the number and the telling are unit tests; that the right number is on the right screen is seen on real hardware (step 7).

## Consequences

- The adapter's `Display` has one more call, `placed`. It cannot fail and does nothing to the hardware.
- A place that changes while a screen stays lit shows on the next frame, with no new mode set.
- Tests: the number is large, centred, and fits or is left out at any size; at every height up to 130 pixels the place and the frame counter never share a row; the display is told after every look, also when a monitor leaves, comes back or gets a new place; a screen already has its place when it is lit, also the new place of a monitor that came back late.

## In plain words

Bach gives each monitor a place number. Now it writes that number big across the monitor itself.

So you can try it by hand: start Bach on the test machine, pull a monitor's cable and put it back at once, and the same number comes back. Leave the cable out for more than 3 seconds, and the monitor comes back with a new number. Move it to another socket, and a monitor that says who it is keeps its number.
