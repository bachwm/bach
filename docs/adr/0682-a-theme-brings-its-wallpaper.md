# 0682: A theme brings its wallpaper

Status: Accepted

## Context

Bach starts with Aurora (ADR 0680) and brought one other theme, Glow. The wallpaper stayed the same with every theme and in light mode, because swaybg cannot be told of another picture (ADR 0648).

## Decision

1. **Bach brings nine themes:** Aurora, Glow, Lagoon, Reef, Ember, Gilt, Dusk, Fern and Ivory, each dark and light. A test reads them all and wants a wallpaper for each.
2. **A wallpaper belongs to a theme by its name.** For the theme `sand` it is `sand-dark.jpg` or `sand-light.jpg`, first in `~/.config/bach/themes`, then in `/usr/share/bach/desktop/wallpapers`. When neither is there, it is `wallpaper.jpg` of the desktop, Aurora in dark. It follows the mode of everything and is no part that can be held dark or light.
3. **`bach-theme wallpaper` shows it,** started from `wm.kdl` in place of swaybg. It starts swaybg itself, looks at the theme once a second as our other programs do, and asks which picture belongs to it, so a theme with the same colours and another picture counts as well.
4. **At a change it starts a second swaybg and ends the first a second later,** when the second still runs. The new picture covers the old one, so an empty screen in between is unlikely. It ends only what it started, so a wallpaper that someone shows another way, or in another session, is never touched.

## Consequences

- `bach-desktop` grows by 2 MB. The new pictures are 2560 by 1440: they are soft and have no edge that a bigger screen would blur.
- A `wm.kdl` from before keeps its wallpaper until its line for swaybg becomes `autostart "bach-theme" "wallpaper"`.
- When swaybg fails, nothing starts it again until the picture changes.

## In plain words

You can choose between nine colour themes, and the wallpaper changes with them, also between dark and light.
