# 0632: Figures on a screenshot can be changed later

Status: Accepted

## Context

The editor of ADR 0631 had five tools, one line width, and a bar that stood still. What was drawn could only be taken back. Use showed that four things are missing: a width that can be set, straight lines and ellipses whose size can be changed later, text without its background, and a bar that can be moved.

## Decision

1. **Seven tools.** A straight line (L) and an ellipse (E) join the arrow, box, pen, text and blur. With Shift a box or an ellipse is as wide as it is high, and an arrow or a line goes in steps of 45 degrees.
2. **There is no tool for choosing.** What was just drawn is chosen and shows its knobs. A click on a figure chooses it, whichever tool is on, and a drag that begins on another figure draws. With the text tool there is nothing to drag open, so a press on a figure takes hold of it at once. On a blur it writes instead, so that a word can stand on the mist.
3. **What is chosen can be changed.** Its knobs change its size, a drag moves it, colour and width change it, and Delete or Backspace removes it. An arrow and a line have a knob at each end, a text one that changes the size of its letters, the pen four corners, and a box, an ellipse and a blur also the middles of their sides when they are long enough to leave room for a hand between them. No figure can be pulled until nothing is left of it.
4. **A double click on a text writes on in it.** A text left empty is gone.
5. **Four widths, no slider,** in the bar and on `[` and `]`. For a text they are the size of the letters.
6. **The background of a text can be switched off,** in the bar or with F. The letters then have a thin dark rim, so that they can be read on any picture.
7. **The bar has a grip at its start.** One drags it anywhere on the screen, and a double click on the grip puts it back. For the next picture it stands below the picture again: Its place is not remembered.
8. **Ctrl+Z takes back every change,** also a move, a new size, a new colour and a removal. The last 2,000 steps are remembered, also when a saved drawing is continued. What was undone does not come back.
9. **Escape first lets go of a chosen figure.** Only the next one drops the drawing.

This replaces rule 2 of ADR 0631, and adds to its rule 5.

## Considered

- **A tool for choosing, as in most drawing programs.** It is one more button and one more thing to switch between two figures. A click is never needed for drawing, so it is free for choosing.
- **A slider for the width.** Finer, but harder to hit, and it has no key.
- **Turning a figure, putting one above another, copying one.** Nobody asked, and each needs more knobs or keys.

## Consequences

- Pieces are no longer only added at the end. When one changes, everything on its old and its new place is painted again from the clean picture, and nothing else.
- What a blur hides stays hidden: it is still the same grey mist, whatever its size, and takes nothing from the picture.
- Tests: every knob and every kind of figure, undo of each change, and random sequences of all the actions, which compare what the screen was told with the whole picture painted anew and must end at the clean picture when all is undone. The whole program against Bach's real server is tested with a figure that is pulled, moved and deleted, the bar dragged away and back, and a text without background that is written on.

## In plain words

After drawing something on a screenshot you can still change it. Click it, pull its dots to make it bigger, drag it elsewhere, give it another colour or a thicker line, or press Delete. There are now also straight lines and ellipses, words can stand on the picture without a box behind them, and the bar with the tools can be dragged out of the way.
