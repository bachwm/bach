# 0705: The workspace in focus can be filled with a colour

Status: Accepted, partly superseded by 0707 (Bach's own bar no longer keeps its look). Adds to 0436 and 0554.

## Context

In the bar's widget every box has the same colours, and the one in focus is told by a line around it (ADR 0436). In a scrolling row a second line, the frame, stands inside the first. Many bars tell the workspace in focus by inverted colours instead: a light box with dark text. The named colours of ADR 0436 can't do that, because none of them counts for the box in focus alone.

Many bars also write a character between the number of a workspace and its icons.

## Options considered

- **A setting `style` with a fixed inverted look.** Its colours would still have to fit every bar. Rejected.
- **The whole row filled, with a brighter part for what is on the screen.** It needs one more colour, and the row looks heavier than the other boxes. Rejected.
- **Named colours for the box in focus.** Chosen: they work as the others do, and without them nothing changes.

## Decision

1. **`bach_active_workspace` fills the box in focus.** Its line is then not drawn. A workspace that is seen on a monitor without the focus keeps its pale line.
2. **In a scrolling row it fills the part that is on the screen,** at the full height of the box, and the frame is not drawn. The rest of the box keeps `bach_workspace`, which also shines through a colour that is partly clear.
3. **`bach_active_text` and `bach_active_icon` count on that colour only.** The number of a scrolling row stands beside it and keeps `bach_workspace_text`. An icon changes its colour when its middle comes onto the filled part. Without these two names, the usual colours count.
4. **`bach_window`, `bach_focused` and `bach_focused_icon` stay as they are.** For an inverted look a person makes the first two transparent; `widget.jsonc` has the whole example.
5. **`separator`, one character, stands between the number or name and the icons.** A box without windows has none. More than one character is left out with a line in Waybar's log.

## Consequences

- Without the new names and the setting the picture is the same as before.
- The three names and the setting are stable, as those of ADR 0554 are.
- Bach's own bar keeps its look.

## In plain words

You can now give the workspace you are in a light box with dark icons, instead of a line around it. On a scrolling workspace the light part is what you see on the screen, and it slides along the row. You can also have a colon after the number. All of it is chosen in the bar's own files, and whoever writes nothing sees no difference.
