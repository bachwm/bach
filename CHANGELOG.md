# What is new in Bach

Newest version first. New settings are named, because an older Bach does not know them: whoever goes back one version takes those lines out of the settings files.

## 0.1.0

The first version, a beta for Arch Linux.

- Monitors can be plugged in, pulled out, switched off and moved to another dock while you work. Windows and apps stay, and a monitor that comes back gets its windows again.
- Monitors are arranged in a settings window or in a file: place, size, turn and mirroring. Profiles remember the arrangement for each desk.
- Windows arrange themselves in three layouts: each new one halves the last (`dwindle`), one large beside a stack (`master`), or a row that scrolls to the side (`scrolling`). They can also float.
- Workspaces, an overview of all of them, rules for windows, and the keys of i3 from the start.
- Apps made for X11 run as well.
- `bachctl logout` asks every app to close, so that each can still save, and then logs you out. If one stays open, it names it and you stay logged in.
- A menu to lock, log out, sleep, restart or shut down, on Super and Escape. Before anything ends, the apps are asked to close.
- A lock screen, which also locks before the computer sleeps, and a login screen that you can switch on.
- Screenshots with a small editor, and sharing of screens and windows.
- Light and dark colours for Bach and for the apps. Bach starts in Aurora, green to violet. The settings window has a page with eight other themes and with dark or light, one click each; `theme` and `mode` in `theme.kdl` do the same. In `bach-desktop` the wallpaper changes with the theme.
- `bach-desktop` brings a bar, a launcher, a terminal, notifications and a wallpaper.
- `bachctl doctor` looks at the whole setup and says what is wrong.
- Bach's own windows and screens speak English, Russian and Hebrew.
