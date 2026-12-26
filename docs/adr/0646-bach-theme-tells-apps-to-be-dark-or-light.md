# 0646: `bach-theme` tells apps to be dark or light

Status: Accepted

## Context

Keeping the look of GTK and Qt apps the same is a pain. Other people's apps follow the theme file (ADR 0640) with dark or light and the nearest accent, and dark and light can be switched by hand, by a command and a key, without anybody rewriting the file. Bach's own programs read the theme themselves. Other people's apps read the settings of the desktop, which `gsettings` changes: GTK, Firefox, Chrome and Electron apps look there, some of them through the desktop portal.

## Decision

1. **A program `bach-theme` in the crate that already reads the theme.** Without a word it runs as long as Bach does and keeps the apps' settings true to `theme.kdl`. It uses nothing of Bach's but the end of its Wayland socket, so it works under another compositor and can be left out.
2. **It sets three keys:** `color-scheme`, `accent-color` with the nearest of the nine colours that GNOME has, and `gtk-theme` as `adw-gtk3` or `adw-gtk3-dark` for GTK 3 apps. The last only when that theme is installed, because GTK 3 falls back to a light look when a theme is missing.
3. **It sets them at its start and when the theme changes, and otherwise never.** So another program that changes them in between keeps its change until then.
4. **`bach-theme dark`, `light` and `toggle` change everything at once,** Bach's own programs too. The choice is one word in `$XDG_RUNTIME_DIR/bach-theme-mode`, which everything that follows the theme reads beside `theme.kdl`. It counts until `theme.kdl` is saved again, `bach-theme file` takes it back, or `bach-theme` starts at the next login. The person's file is never written.
5. **`bach-theme check`** says what is wrong with the file, as `bach-power check` does, and `bachctl doctor` names it. The doctor also looks at the theme that the file names, whether it is there and can be used.
6. **`bach-desktop` starts it and binds Super+F2 to `bach-theme toggle`.**

## Consequences

- Qt apps do not read these settings by themselves. They need a variable that Bach cannot set yet; that is the next step.
- What stands in these settings before is not remembered. Someone who tries Bach beside another desktop finds the last look there.
- After a save has ended a choice by hand, removing `theme.kdl` brings that choice back until the next login. That is left as it is.
- The question that is planned for when another program changes the look (put back or keep) is not here yet.
- An app that starts with a fixed look of its own, such as one with `GTK_THEME` set, does not follow.
- Tests: the real program with a stand-in for `gsettings`: dark, light, the nearest accent, a theme that is not installed, the choice by hand and how it ends, and the end with the session.

## In plain words

One key, Super+F2, turns the whole desktop from dark to light and back: Bach's own windows and other people's apps. It lasts until you log out or change the theme file, and it never writes into that file.
