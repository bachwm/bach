# 0438: The icons of the bar are files

Status: Accepted

## Context

The bar shows logos for programs, sites and some apps (ADR 0437). They were built into the plug-in, about sixty of them, and so were the names they stand for. Many were missing. There has to be an easy way to add one, without building the plug-in again, for any waybar in Bach, and Bach should also ship a good set.

## Options considered

- **An icon font,** Nerd Fonts or one of Bach's own. A person would have to install it, look up code numbers, and could not add a picture to it without a font editor. Letters from an icon font still work in `"icons"` (ADR 0436). Rejected as the way to add icons.
- **The icon theme of the desktop.** Its icons are coloured and mostly there for apps, not for programs in a terminal or for sites. Rejected, as in ADR 0436.
- **More built-in logos.** Quick, but the next missing one needs a build again. Rejected.
- **Files in a folder.** Chosen: a set that Bach ships, and a person's own folder that comes first.

## Decision

1. **A person's own icons stand in `$XDG_CONFIG_HOME/bach/icons`,** which is `~/.config/bach/icons` for most. A file `NAME.svg` or `NAME.png` there is the icon of the program, the app and the site of that name: `lazygit.svg` for `lazygit`, `hackernews.svg` for pages of Hacker News. Upper case, spaces and signs in the name do not count. Nothing else has to be written or started again: the plug-in looks at the folder every two seconds.
2. **Bach ships a set in `share/bach/icons`,** which a package installs as `/usr/share/bach/icons`. The plug-in takes the first folder `bach/icons` it finds in `$XDG_DATA_HOME` and `$XDG_DATA_DIRS`, once each time it begins to follow `bach-wm`. `scripts/hands-on.sh --tty` puts a link to it into the person's data folder.
3. **`names.json` beside the files says what else an icon stands for.** It has one entry for each icon with up to four lists: `programs`, `apps`, `sites` (the last part of a page's title) and `starts` (its beginning). A person's own folder can have such a file too, also for icons it does not hold itself: `{"vim": {"programs": ["myvi"]}}`. A shipped file counts only through its entry, a person's own file without an entry by its name.
4. **The person's own folder comes first,** for the names and for the pictures: a `vim.svg` there takes the place of the shipped one, a `terminal.svg` that of the drawn terminal. Behind both stand the drawn kinds of ADR 0436, so without any file the bar still shows an icon for each window. An `icons` line of the bar can name any of these files as well, in upper or lower case; only a word of up to four letters with an upper case letter in it, such as `AB`, stays letters.
5. **An icon is a shape.** Only what is clear and what is not counts, and the bar gives it its colour. A picture without a clear background, one that shows nothing, a broken one or one that is too large, over 1 MiB or, for a PNG, over 1024 pixels a side, is left out, with a line that says why where waybar writes its messages.
6. **SVG files are drawn by `resvg`,** a new dependency, without its support for text, fonts and pictures inside, and without reading any other file that an SVG names. It draws with the same `tiny-skia` that the plug-in already uses. PNG files are read by `png`, which the workspace already has. Each icon is drawn once, 96 pixels wide, and shrunk to the size the bar needs. All of this happens in the thread that follows `bach-wm`, which hands the bar windows with finished shapes, so a slow disk holds up the icons and never the bar.
7. **The shipped set comes from Simple Icons,** as in ADR 0437, about 380 icons. `scripts/icons.py` copies the files that `names.json` names in `from`. The program itself holds no logo any more except that it knows Claude Code's mark in a title.
8. **The value of a line in `"icons"` can be the name of any icon,** a person's own ones included.
9. **An app's own logo comes before its kind,** now also for browsers whose page is not known and for editors. A program is looked up as it is called first, and only then without the digits at its end: `python3.12` is `python`, and `base64` stays `base64`.
10. **The plug-in asks for a height of 20 units,** so that a bar without a `height` and with nothing else in it can be seen.

## Consequences

- An icon can be added while the bar runs, in two seconds.
- A package has to install the folder. Without it only the drawn kinds are left.
- The plug-in grows by about 1 MiB, and `resvg` brings 18 more crates into the build.
- The folder is looked at every two seconds as long as the bar shows the workspaces, one look at each file's size and time.
- The logos remain trademarks of their owners. Eleven of them are not in the newest Simple Icons any more, some at the owner's wish; they have to be looked at again before Bach is given to others.
- Icons in a terminal need a font. One could be made from the same files later.

## In plain words

To give something an icon, put a picture named after it into `~/.config/bach/icons`, for example `lazygit.svg`. Two seconds later the bar shows it, in the bar's own colour. Bach brings about 380 icons of its own for common programs, apps and sites, and yours win over those.
