# 0700: The edge that the mouse moves is lit

Status: Accepted

## Context

The mouse resizes a tile in its place (ADR 0589). Which edge comes along is decided at the press by where the pointer stands, and near the middle of a window it is hard to foresee. In dwindle the line that moves can also be longer than the window that is held. A line in the gap that lights up shows both.

The line has to move in the same picture as the windows. When it lags by one picture, it looks as if it stuck to its old place.

## Options considered

- **`bach-wm` draws the line on a surface of its own,** as a bar does: no change to the protocol. Its picture reaches the screen on its own time, not with the round in which the windows change. Rejected.
- **The box of `set_mark`,** which shows where a dragged window goes: it is seen in the overview only, it lies behind the window, it is framed and round, and there is one for each window. A corner that is pulled needs two lines. Rejected.
- **The border of the held window on that side in another colour:** it can't be longer than the window. Rejected.
- **A box that the window manager places in its render round:** chosen.

## Decision

1. **`bach-wm-v1` gets version 5 with `set_light` on a window.** It is a render wish: a plain box in one colour, right over that window, on its own output, placed in units of that output. A window has two of them, so that a pulled corner can light both its edges. A box without a width or a height is gone. In the overview none is seen.
2. **`bach-wm` lights the edges that the mouse moves,** from the press until the button is let go. The line is 4 units thick and stands in the middle of the gap. An edge at the side of the screen is lit right at that side. In dwindle it is as long as the area that the split divides, in the other two layouts as high as the room for windows.
3. **It has the first colour of the border of a window with the focus,** which follows the theme. There is no setting for it.
4. **The held window lies over the other tiles** while it is resized, so that no neighbour covers the line where there are no gaps. Floating windows stay over it.

## Consequences

- A `bach-wm` that runs on an older Bach sends no `set_light` and resizes without the light.
- `set_light` says nothing about resizing, so another window manager can use it for any line it wants to show.

## In plain words

While you change the size of a window with the mouse, the edge that you are moving lights up in the colour of the window borders. The light is a part of the same picture as the windows, so it never trails behind them.
