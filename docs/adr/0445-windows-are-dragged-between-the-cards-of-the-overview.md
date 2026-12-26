# 0445: Windows are dragged between the cards of the overview

Status: Accepted

## Context

The last part of the overview's mockup: in the overview a person takes a window with the mouse and puts it elsewhere, on another workspace, beside a certain tile, between two windows of a row, or on the empty card at the end (ADR 0444), and sees beforehand where it will go. So far a press in the overview goes to the window under it (ADR 0440).

## Options considered

- **When the window changes its place. While the hand moves,** as a tile that is dragged on the desktop does not either (ADR 0279): the tiles of every workspace on the way would jump about, and their apps would be told new sizes that hold for a moment. Rejected. **When the button is let go:** chosen. Until then only the picture of the window follows the hand.
- **How the place is shown. The other tiles make room:** apps would have to draw again in the middle of the drag. Rejected. **A blue box where the window will be:** chosen, as in the mockup.
- **Who draws the box. A small panel or a label of the window manager:** neither moves with a card nor lies behind the window in the hand. Rejected. **Bach, told of a box by the window manager:** chosen, one request more in `bach-wm-v1`.
- **How the hand reaches a card that the monitor does not show. The column steps on by a timer while the hand rests at an edge,** as in the mockup: the window manager would need a clock of its own and rounds without a cause. Rejected. **The column goes along with the hand:** chosen.

## Decision

1. **Press and move.** A press that moves less than 8 units is a click as before. One that moves further lifts the window under the place where it began. Nothing is lifted beside the windows. Lifting empties the search field.
2. **In the hand** the window follows the pointer at the size it has on its card, can be seen through a little, has the border of the window in focus and lies over all others. The card nearest to the pointer is the goal and alone has the white frame, also where a card has none otherwise. On another monitor the goal is one of that monitor's cards.
3. **The mark.** `bach-wm-v1` gets the last request of `bach_wm_window_v1`, `set_mark(x, y, width, height, color)`: a box on the window's screen that Bach draws right behind the window, on its card, framed and half filled with the colour, only in an overview. A size of 0 takes it away.
4. **Where it goes.**
   - Dwindle: the half of the tile under the pointer that is nearer to it, left and right or above and below, as that tile is split once the window has left its old place.
   - Master: over the big tile, it becomes the big one; over one of the column, above or below it.
   - In both the box is exactly where the window will stand, with the other tiles already moved, also when a fullscreen window now covers that workspace.
   - Scrolling: a column of its own, between the two whose gap is nearest.
   - An empty workspace: all of it. In a scrolling one the window then keeps the width of a column, in the middle.
   - A floating window stands where it is let go, without a mark.
5. **Letting go** puts the window there. A window that was fullscreen or maximized becomes a tile, also one that floated before. Its workspace comes into view, another window that is fullscreen there no longer is, and it has the focus, and the overview stays open for the next one. Let go over its own place, it stays as it was; for a window that covers its whole screen that is its whole card.
6. **Back.** Escape puts the window back and leaves the overview open. So does whatever closes the overview, or the window's own end.
7. **A long column** follows the hand: when the pointer comes within 8 percent of the top or the bottom, the first or the last card is there.

## Consequences

- `carrying.rs` in `bach-wm-model` holds all of it. The layouts say which gap a point means (`dropped` in `dwindle.rs`, `gap` in `master.rs` and `strip.rs`), and the model changes only when the button is let go, so nothing has to be undone.
- A `bach-wm` built before this runs on this Bach, since the request comes last.
- Only one window at a time can be taken, and only with the left button.

## In plain words

The overview is a wall of photos, and now you can take a window out of one and stick it into another. While you hold it, a blue box shows where it will land. If you change your mind, press Escape and it is back. The photos themselves stay still until you let go, so nothing else gets shuffled about on the way.
