# 0589: The mouse resizes a tile in its place

Status: Accepted

## Context

Mod and the right mouse button resize a window. A floating one becomes wider and higher with the hand. A tile left the layout and floated (ADR 0279 rule 6), and the other tiles closed up behind it. By key a tile is resized in its place: in dwindle the split beside it moves, in master the line beside the big window, in a scrolling row the window's own width changes. The mouse should do the same.

## Options considered

- **Which edge moves. Always the right and the lower one,** as of a floating window: for a tile at the right side of the screen neither can move. Rejected. **The ones nearest to the pointer:** chosen.
- **What the hand adds to. The sizes of the round before:** what is lost by rounding and at the limits adds up, and the edge drifts away from the hand. Rejected. **The sizes at the press:** chosen.
- **A split whose area becomes higher than wide.** The layout splits a wide area side by side and a high one above and below. Moving a line changes the shape of the areas beside it, so a split in there could turn in the middle of a drag, and all windows in it would jump. Rejected. **The split keeps its direction:** chosen.
- **The row while a window in it is resized. It follows its usual rules,** which bring the window with the focus into view with a piece of its neighbours: the row slides under the hand, and the edge moves twice as fast or not at all. Rejected. **It stands still until the button is let go:** chosen.

## Decision

1. **Mod and the right button resize a tile in its place**, and it stays a tile. The edge left or right of the pointer that is nearer moves, and so does the nearer one above or below. An edge without a neighbour can't move, so the opposite one does. The edges are chosen at the press.
2. **Dwindle.** The nearest split at each of the two edges moves. A tenth of its area stays on each side, as with the keys. Every split of the workspace keeps its direction.
3. **Master.** The line beside the big window moves, whichever window is held. The windows of the column keep equal heights.
4. **Scrolling.** Only the held window becomes wider or narrower. Its other edge stands still on the screen and the windows beyond the moving edge go along. An edge that is out of sight is not chosen. When the button is let go, the row comes to rest by its usual rules.
5. **A tile that is alone in dwindle or master, and a maximized one, stay as they are.**
6. **The resize ends when the tiles of the workspace change meanwhile**: a window opens, closes, moves or floats, or the layout changes. The rest of that drag does nothing.
7. **The share of a split is kept in millionths**, like the other two, and no longer in thousandths. On a screen 5,120 units wide a thousandth is 5 units, and the edge would go in steps. A note (ADR 0238) with thousandths is still read: no share in millionths is as small as 1,000.

Floating windows are resized as before, and a tile whose app asks to be resized by its own edge is still left alone.

## Consequences

- Rule 6 of ADR 0279 no longer holds for a tile that is resized.
- `gripping.rs` in `bach-wm-model` holds the tile in the hand: the tree and the share at the press, and where the tile stood.
- Every move of the hand asks several apps for a new size. Bach shows them together and waits for a slow app as in every round, so a heavy app sets the pace.
- An app may refuse to become as small as its tile, as with the keys.

## In plain words

Hold Super, press the right mouse button anywhere in a window and move the mouse. The edge closest to the pointer comes along, and the neighbour gives or takes the room. Near a corner, width and height change together. In a scrolling row only the window you hold changes, and the others slide along. Before this, such a window jumped out of the layout and floated above the others.
