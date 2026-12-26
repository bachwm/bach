# 0680: Bach starts with Aurora

Status: Accepted

## Context

Glow, the theme that Bach started with, fades its borders from #33ccff to #00ff99. That is exactly the border that Hyprland draws when nobody changed it. The defaults of niri, sway, KDE Plasma, GNOME and COSMIC are blue or cyan too. A picture of Bach could not be told from a picture of Hyprland.

## Decision

1. **The built-in theme is Aurora,** green #2ff0a8 to violet #9a86ff, like northern lights, with a dark and a light set. It takes the place of Glow in rules 3 and 5 of ADR 0640: no missing or broken file leaves a program without colours, and without `theme.kdl` it is Aurora in dark. The same goes wherever an earlier decision falls back to Glow or takes it from memory: rules 1 and 3 of ADR 0641, rules 3 and 4 of ADR 0645, and rule 1 of ADR 0648 for the shipped files of the desktop. So a lock that was started again at the same lock wears Aurora, also when the person chose another theme.
2. **Glow stays as a theme to choose,** as the file `glow.kdl` and nothing more. `theme "glow"` brings it back.
3. **The explanation of each colour moves to `aurora.kdl`,** the file to copy for a theme of one's own. A test reads every theme that Bach brings.
4. **The wallpaper and the plain colours of the bar, the launcher, the notifications and the terminal** in `share/bach/desktop` are Aurora's.

## Consequences

- Whoever never named a theme sees new colours after the update.
- With Glow the wallpaper stays green to violet, until a theme can bring a wallpaper of its own.
- GNOME's list of accents has no such green, so apps get the nearest, teal.

## In plain words

Bach looked like Hyprland because it used the same two colours. It now starts green to violet. The old colours are one line away.
