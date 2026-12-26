# 0648: The bar and its neighbours wear the theme

Status: Accepted, partly superseded by 0680 (rule 1: the shipped colours are those of Aurora) and 0681 (rule 4: how mako is told)

## Context

The bar, the notifications, the launcher and the terminal of `bach-desktop` (ADR 0559) are other people's programs, each with a settings file of its own kind. Their colours stood in those files, dark and fixed. They should follow the theme (ADR 0640) and turn with `bach-theme toggle` (ADR 0646).

## Decision

1. **`bach-theme` writes four small files with nothing but colours** into `$XDG_RUNTIME_DIR/bach-theme`: `bar.css`, `mako.conf`, `fuzzel.ini` and `kitty.conf`. The first three begin by naming the shipped file, which keeps the shapes, the font and the dark colours of Glow. So everything works as before where the new files are missing.
2. **A small script `themed` starts a part of the desktop with them.** It has `bach-theme write` put the files there and hands the program the path of each word that begins with `@`: `themed mako --config @mako.conf`. A line in `wm.kdl` knows no variables, and the bar can start before `bach-theme` has looked at the theme; the script settles both. While `theme.kdl` has a mistake, `write` leaves the files as they are.
3. **The terminal needs no script.** Its shipped settings name the file with the colours, and after it the person's own `kitty.conf`, which goes on counting before ours.
4. **After a change** Waybar notices the new file by itself, `makoctl reload` tells mako, and kitty gets the signal with which it reads its settings again. Only kitty windows with the shipped settings get it, and mako only when it runs.
5. **The sixteen colours of the terminal are the same in every theme,** one set for dark and one for light. A theme does not name them.

## Consequences

- The wallpaper does not change. swaybg cannot be told of another picture, so it would have to be started again.
- Someone with a `wm.kdl` of their own from before keeps the dark bar until they take over the new lines.
- The dark colours are the ones of the theme now and differ a little from those before: the notes in the bar are lighter, and the battery's colours are those of the settings window.
- Tests: what the files say in dark and in light, and that the shipped bar has the same dark colours. Tried on a stage with the real Waybar 0.16, mako 1.11, fuzzel 1.15 and kitty 0.51, dark first and then light while they ran. Not on real screens.

## In plain words

The bar, the notifications, the launcher and the terminal now have your theme's colours and turn light and dark with everything else, while they are open. The wallpaper stays the same.
