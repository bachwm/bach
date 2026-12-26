# 0374: A moved tile stands on the side it came from

Status: Accepted

## Context

Mod+Shift and a direction swaps a tile with its neighbour, or sends it to the next screen when it has none (ADR 0231 rule 6). There it split the tile used last, always on the right or lower half, and in the master layout it went to the bottom of the column (ADR 0234 rule 2).

A window moved from the left monitor to the right one, where one window was, jumped over that window to the far side. The way back did not mirror the way there either: the first press swapped the two windows, and only the second one brought the window home.

A dragged tile has no such trouble. It splits the tile under the pointer, on the half where the pointer is (ADR 0279 rule 4).

## Decision

1. **A tile that a direction key sends to the next screen enters at the edge it crosses.** It is dropped as ADR 0279 rule 4 says, as if the pointer were on that edge, at the height of the tile's middle for left and right, and at its middle across for up and down. So it splits the tile nearest to that point: moved right it stands left of a wide tile, moved left it stands right of it.
2. **One press the other way brings it back** when a wide tile was split, because nothing stands between it and the edge it came over. For that, a direction key asks in this order: a tile directly in the way, which lies wholly on that side and shares a part of the tile's height (or of its width, for up and down); then a screen that lies wholly on that side of the tile's own; then a tile elsewhere on that side, such as one in another row; then any other screen whose middle is on that side. Before, a tile in another row came before the next screen. Where several screens lie on that side, the tile goes back to the one it came from, whatever happened to the tiles around it since, unless that screen is dark or no longer lies on that side; then it goes to the nearest one. Bach-wm forgets where a tile came from when it goes to another workspace in another way, and when bach-wm starts anew.
3. **The tile it splits is the one at the edge**, not the one used last on that screen. A maximized tile covers the edge, so the window shares that one's own place, wherever that is.
4. **A tile that is higher than wide is split above and below**, as always in dwindle. Moved left or right, the window takes the half in which the point of rule 1 lies.
5. **In the master layout** the same drop decides: at the left edge it takes the place of the big window, at the right edge it goes into the column, and beside a window that is alone it takes the side it came from.
6. **Nothing else changes.** Mod+Shift and a number still puts the window beside the one used last, because a number says no direction. Floating windows still move by 40 units.

## Consequences

- `Wm::enters` in `crates/bach-wm-model/src/dragging.rs` works out the point and shares `tile_at` with the end of a drag.
- For a move by a direction key this replaces what rule 1 of ADR 0231 and rule 2 of ADR 0234 say about the place of a window that comes from another workspace.
- Tests: there and back in both directions, a screen with several tiles whose last used one is not at the edge, a maximized tile, a row below whose tile lies nearer to the edge, a tile in another column when no screen lies that way, two screens above each other on the side it came from, the master layout from both sides, and a high screen below. The model's random test moves windows between screens too.

## In plain words

Move a window to the monitor on the right, and it now stands on the left side of what is there, next to where it came from. Press the opposite direction once and it is back on its own monitor, filling it again. Before, it jumped over the other window to the far side, and it took two presses to come back.
