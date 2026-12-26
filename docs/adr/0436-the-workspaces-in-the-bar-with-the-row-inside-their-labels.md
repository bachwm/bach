# 0436: The workspaces in the bar, with the row inside their labels

Status: Accepted; rule 6 changed by 0437 and 0438

## Context

The map of ADR 0434 stands in the bar beside the labels of the workspaces, which waybar's own module `ext/workspaces` shows as text. The two belong together: an icon for each window inside the label, and on a scrolling workspace the row itself, so that the label also says which layout the workspace has. For dwindle and master a row of icons is enough. Only the workspace in use opens up to the windows beside the screen; another scrolling one shows the apps it would show when a person goes there.

A mockup settled the look: icons in one colour, one box for each workspace and no lines between them, and the active icon as shown or in a colour of the person's own.

## Options considered

- **Text for `ext/workspaces`**, with icons from a font, as `bach-wm-autoname` can give it. It needs such a font, and text can't show widths, a frame or something that slides. Rejected for the row; it stays for who wants it.
- **The coloured icons of the apps' own**, from the icon theme. The mockup had them, and in the bar they are loud and hard to tell apart at 16 units. Rejected.
- **A second plug-in.** It would share nearly all of its code with the first. Rejected.
- **The same plug-in with one more setting.** Chosen.

## Decision

1. **`"shows": "workspaces"` in the settings of the module makes `bach-map` draw the workspaces.** Without it, it draws the map of ADR 0434.
2. **One box for each workspace of the bar's monitor,** in the order of their numbers. In it stands the number, or the name a person gave it (ADR 0315); a name from a program such as `bach-wm-autoname` is left out, because the icons say the same. The workspace in focus has an edge in the colours of the window border, one that is seen but not in focus a pale edge.
3. **Dwindle and master: an icon for each window,** from left to right and top to bottom, floating windows last. At most ten; more end in a count such as `+3`.
4. **Scrolling, in view: the row.** Each window is a tile of its width with the icon inside, the frame shows what is on the screen, and both glide. At most 252 units of the row are shown, around the frame. A tile that the frame cuts has its icon in its larger part.
5. **Scrolling, not in view: icons** of the windows of which more than half would be on the screen, or of the one that would show most.
6. **Icons are the plug-in's own drawings in one colour,** one for each kind of app: terminal, browser, editor, chat, mail, music, video, pictures, drawing, files, document, calendar, monitor, settings and game. An app is known by a word of its app id. Another app gets the first letter of its name.
7. **`"icons"` changes that,** for example `"icons": { "org.gimp*": "drawing", "kitty": "λ" }`. A `*` stands for any text, upper and lower case are the same, and the pattern with the most letters wins. The value is one of the kinds above or up to four letters, which can also come from an icon font and get smaller when they are wider than their tile.
8. **Colours come from the bar.** Unless told otherwise all of it is the bar's text colour, more or less clear. In waybar's `style.css` a line such as `@define-color bach_focused_icon red;` sets one: `bach_workspace` (the box), `bach_workspace_text`, `bach_edge`, `bach_window` (a tile of the row), `bach_icon`, `bach_focused` (the tile with the keyboard), `bach_focused_icon`, `bach_urgent` and `bach_view` (the frame). Named colours and not CSS classes, because a rule for `*`, which most themes have, would win over any default of the plug-in's own. The font of the text is the module's.
9. **A click on an icon or a tile goes to that window, one on the rest of the box to the workspace.** On the workspace in focus the rest of the box does nothing: with `back-and-forth` (ADR 0247) asking for it would lead away from it.
10. **`bach-wm msg` tells three things more,** to every program (ADR 0273). Each window has its `spot`: where it stands, or would stand if its workspace came into view, its place in the layout also while it is fullscreen or maximized; `null` without a monitor. Each workspace has its `given_name` and, as `monitor_index`, the place of its monitor in the list `monitors`, counted from 0, because two monitors can have the same name or none.

## Consequences

- `ext/workspaces` and this module show the same workspaces; a bar needs one of them. Other bars keep the first.
- All terminals look the same, and so do all browsers. What runs in a terminal and which site a browser shows comes next, from the titles and programs of the windows.
- A program that changes its app id while it runs changes its icon.
- No automatic test loads it into a real waybar. That was done by hand, as for ADR 0434.

## In plain words

The workspace buttons of the bar now show what is in them. Each workspace is one box with its number and a small icon for each window. On a scrolling workspace the box you are in shows the whole row with a frame around what you see, and it slides with the row. Click an icon and you are in that window. The colours can be changed in the bar's own style file.
