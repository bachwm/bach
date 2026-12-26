# 0644: The screenshot tool follows the theme

Status: Accepted

## Context

The screenshot tool (ADR 0630 to 0632) drew with fixed colours from `bach-look`. Its marks, its card and the bar with the drawing tools have to look like everything else (ADR 0640 to 0643).

## Decision

1. **The theme is read once, at the start.** The tool lives for seconds, and its card for a little longer. It is not worth following a file for that.
2. **All that is the tool's own takes the theme's colours:** the line of hints, the card, the bar, the edge and the glow around what is picked.
3. **The screen behind stays darkened, also in light.** The darkness says "this is a picture, pick from it", and what is picked stands out against it in both modes.
4. **What a person draws keeps its own four colours,** red, yellow, green and white. It becomes a part of a picture that other people see, so it does not depend on the theme. The frame and the knobs of a chosen figure (ADR 0632) keep their blue as well: they lie on the picture too, and that blue is seen on dark and light ones.
5. **Each of these four has a thin ring in the bar,** else white cannot be seen on a light bar.

6. **`always-dark` and `always-light` (ADR 0649) take the name `screenshot`** for the tool.

## Consequences

- In dark the look stays as it was, but for the rings and small differences where Glow's colours are not exactly those from before.
- A mistake in the theme's files is said on the error output, and the tool starts with Glow.
- Tests: the card is drawn in the colours it is given; the whole program against Bach's real server draws its mark in the accent of the mode that `theme.kdl` names.

## In plain words

When you take a screenshot, the card and the drawing tools are light or dark like the rest of your desktop.
