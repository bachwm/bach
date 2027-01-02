# 0411: A screen is drawn only where it changed

Status: Accepted, rule 5 partly superseded by 0757 (while effects are left out, a screen rests and draws parts as always)

## Context

Since ADR 0410 a screen on which nothing changes is not drawn. As soon as anything changes, though, all of it is drawn: a cursor that blinks in a terminal has Bach paint a whole 4K monitor, more than 8 million pixels, for a change of a few hundred. A mouse that moves does the same at every refresh. This is what most of a working day looks like, so it matters more than the still desktop.

Two things make drawing a part harder than it sounds. A screen has several buffers that take turns, so the buffer Bach gets for the next frame does not hold the last picture but an older one. And a change can reach further than its own place: a blur shows what lies around it, a shadow lies outside its window, and a window that moved leaves a hole where it was.

ADR 0410 gave Bach a full description of what a frame shows, which can be compared with another.

## Decision

1. **Each buffer carries the description of what was last drawn on it.** The next frame that gets this buffer is compared with that, not with the last frame. So it does not matter how old the buffer is. A buffer whose description is missing is drawn whole.
2. **The comparison gives one rectangle, and only that is cleared and drawn.** Pictures are matched from the bottom and from the top by who they are, and what is left between counts as changed. A picture that is the same but for its content counts only where the app says it drew (ADR 0301), a little wider when it is shown scaled. Any other difference, such as a new place, opacity, border or shadow, counts with all that the picture covered before and all that it covers now.
3. **A blur that shows a changed part is drawn anew as a whole,** with all it reaches, and so is the next blur that this touches. The blurred wallpaper is kept as before (ADR 0295); when the wallpaper changes while something shows it blurred, the whole screen is drawn.
4. **What is decided about a whole screen is still decided about the whole screen:** which windows are hidden, which blurs are real, how much Bach can afford. Only the drawing is limited, so a part can never look different from the whole. Bach has limits on what it blurs, on the pictures it joins for see-through windows and round corners, and on its copies of enlarged pictures; what finds no room is left out or drawn more simply (ADR 0290, 0293, 0295, 0297). So a window that goes away can give its room to another one far from it. Therefore a part is drawn only when everything on the whole screen finds room, both now and in the frame the buffer holds.
5. **These draw the whole screen:** a window, a workspace or a colour on its way, a window that closes, a locked session and after it every buffer from before, the padlock, Bach's own numbers, the sign of life of ADR 0410, a change of the screen's scale, turn or size, a screen on which something finds no room (rule 4), and every frame while effects are left out because the card was late (ADR 0294).
6. **A frame that went wrong leaves no description.** When a picture was refused, left out or missing, something found no room, or the drawing failed, that buffer counts as unknown and is drawn whole the next time. After a frame that never completed, all buffers of that screen do, and after a restart of the graphics driver those of every screen. A new mode brings new buffers. When something turns out to be missing while a part is prepared, that same frame is prepared again and drawn whole. When the renderer refuses a picture only while a part is drawn, the screen draws a whole frame right after it.
7. **While a screen is recorded, all of it is drawn** for each picture the recorder gets (ADR 0351).
8. **A frame that draws a part shows the whole screen.** Apps that ask when their picture was seen (ADR 0413) hear it from that frame also when their window lies outside the part, because the buffer already held it, and also when another window's picture is refused in that frame. When nothing at all changed and an app still waits for that answer, the whole screen is drawn once.
9. **`bachctl status` says how much is drawn:** for each screen the number of frames, as many whole screens as they come to, and the average share of the screen that was drawn in each.

## Consequences

- One rectangle is simple and enough for the common case, where one thing changes. When two things change far apart at once, such as the mouse in one corner and a clock in the other, nearly the whole screen is drawn, as before. Several rectangles are possible later without changing the rest.
- Timed on a cloud machine with Mesa's software renderer, at 1920 by 960, two windows, a debug build: a whole frame took 11 to 14 milliseconds, one of 5 % of the screen about 2, and one of 30 % about 6. Drawing with the processor went from 1.5 to 0.5 milliseconds for 3 % of the screen. What a real card gains is still to be measured on the laptop.
- An app that says it changed everything, though it changed little, still costs its whole window. An app that says too little shows old content in the rest of its window, on Bach as on every other compositor that believes it.
- A fault here shows as old or torn pixels, not as a crash. So random tests do what apps and the window manager do, and compare each frame drawn in part, on a buffer one to three or more frames old, with the same frame drawn whole: with the processor and with the graphics card, over turned, flipped and scaled screens, with every look, and with so little room that some looks are left out. Each of the rules above was taken away once by hand, and the tests noticed each time. The sign of life repairs a wrong pixel within 10 seconds of rest.
- The VM test has a small square move in a window and checks that no more than a quarter of the screen is drawn for each step. A planted bug has the whole screen drawn again.

## In plain words

When only your cursor blinks, Bach used to repaint the whole monitor. Now it works out which rectangle changed and repaints only that. It is careful in two places: the screen's memory is used in turns, so Bach writes down what each piece of memory still shows, and blurred windows show their surroundings, so a change near them repaints them too. While something glides or fades, everything is repainted as before, because that is safe and short.
