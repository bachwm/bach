# 0707: The bar is three glowing groups

Status: Accepted. Adds three names to rule 1 of 0648 and supersedes the last consequence of 0705, that Bach's own bar keeps its look.

## Context

The bar of `bach-desktop` was one dark strip along the whole edge. It looked like the bar of any other desktop, hid the wallpaper, and wore the theme's colours only in a small spot. The bar is the first thing that is seen in a picture of Bach.

## Options considered

- **See-through groups without colour.** Calm, but it says nothing about Bach. Rejected.
- **An edge that fades from one accent to the other.** The workspace in focus would be filled with the same fade, which the widget cannot draw. Rejected.
- **Glass, a music visualizer and the load of the computer.** It needs a Waybar that Arch does not package, and more in the bar than most people look at. Rejected.
- **Dark groups with a glowing edge.** Chosen: Waybar's own style sheet can draw it, and nothing more has to be installed.

## Decision

1. **The bar itself is clear and holds three groups:** the workspaces, the clock, and the state of the computer. Each has a solid ground, so its text can be read on every wallpaper.
2. **Each group glows in one colour of the theme:** `accent` on the left, `accent-end` on the right, and the middle of both for the clock.
3. **`bach-theme` writes these colours into `bar.css`** as `bach_start`, `bach_middle` and `bach_end`. The clock is written in one of them, so each moves towards the theme's text until its contrast to the ground is at least 4.5. In a light theme that makes them darker.
4. **The workspace in focus is filled** with a pale `bach_start` (ADR 0705). The app in focus has a pale box and its icon in that colour, mixed with 40 % of `bach_strong` so that it can be read on the two fills. The box still tells it where the accent is as white as the other icons.
5. **The title of the window is gone.** The clock takes its place.
6. **The icons of programs, the tray, are behind an arrow** and come out when the mouse is on it. They are seldom looked at, and each brings colours of its own.

## Consequences

- The bar takes 52 units instead of 38, because the glow needs room above and below the groups.
- With a theme of one accent all three groups have the same colour.
- A program that shows something new only by its icon in the tray is not noticed until the mouse is on the arrow.
- Somebody whose `wm.kdl` names the shipped files gets the new look with the update. A copy of the files stays as it is.
- Tried with Waybar on a headless screen: all nine themes in dark and in light, switched while the bar ran, a scrolling row, and the arrow with two icons behind it.

## In plain words

Bach's bar is now three dark groups that glow in the colours of your theme, green, blue and violet at the start, with the wallpaper between them. The clock is in the middle. The small arrow on the right hides the icons of programs until you point at it. A bar you made yourself stays as it is.
