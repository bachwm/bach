# 0556: A default wm.kdl for everybody without one of their own

Status: Accepted. Builds the second part of step 5 of RFC 0054. Adds to 0233 and 0270. The default is the template since 0763.

## Context

Without a `wm.kdl` of the person, `bach-wm` goes by its built-in settings. These have windows and keys, but no bar, no launcher and no wallpaper, because those are programs that `bach-wm` cannot expect to be there. The package `bach-desktop` will bring such programs, and needs a place for the settings that belong to them.

RFC 0054 settled that this is a file for the whole system, that files are never mixed, and that nothing is copied into a home folder unasked. It also settled that an update must not change the settings of a session that runs, since the `bach-wm` of that session is the old one and may not know a new line.

This record says how that is done.

## Options considered

How `bach-wm` knows that a login begins, and not a restart of itself:

- **By the note that Bach keeps for it** (ADR 0237), as for `autostart`. Bach hands the note over only after `bach-wm` has connected, and the settings are needed before that. Rejected.
- **By the Wayland socket of this Bach.** Each Bach makes a new one, so its number and the time it was made name the session. Chosen.

What counts when the person's own file has a mistake at the start:

- **The built-in settings,** as until now. Someone with a typing mistake would lose the bar as well. Rejected.
- **The default, as if the own file were not there.** Chosen.

## Decision

1. **`bach-wm` looks for the person's file first, then for `bach/wm.kdl` in the folders of `XDG_CONFIG_DIRS`,** which is `/etc/xdg` when that is not set. The first file that is there counts, whole. One that is there and cannot be read or used does not make room for the next: `bach-wm` says what is wrong and starts with its built-in settings.
2. **An own file with a mistake at the start** makes the default count, or the built-in settings when there is none.
3. **While `bach-wm` runs,** an own file counts from the moment it is there. When it goes, the default counts again. Without a default the settings stay as they are, as before (ADR 0270).
4. **The first `bach-wm` under each Bach puts a copy of the default into the runtime folder,** as `bach-wm-DISPLAY.default`, also when the person has a file of their own, and also a note that there was none. The copy says which Bach it is for. Each later `bach-wm` under that Bach goes by the copy. The next Bach makes a new one in its place, and a logout empties the runtime folder. So this file stays when Bach ends, and the VM test, which wants nothing left there, knows it by name. When the copy cannot be written, `bach-wm` says so and goes on.
5. **`bach-wm own-settings` begins the person's own file.** It copies the default that counts in the session, or the installed one outside of Bach, makes the folder, and says both paths. It never touches a file that is there, nor a link in its place, and ends with a failure then. The copy is written beside it and gets its name only when it is whole, so an editor that saves in the same moment loses nothing. When there is no default it makes nothing and names the template.
6. **What says where the settings come from knows the default:** `bach-wm msg settings`, whose JSON has `default`, the file or `null`, and the state `default`; `bach-wm check` without a file; and `bachctl doctor`, which looks at the default when the person has no file, at the installed one and not at the copy of the session.

## Consequences

- No package brings such a file yet, so nothing changes for anyone today.
- A change that an administrator makes to the default counts with the next login, not at once as in a person's own file.
- `bachctl doctor` looks at the installed file, not at the copy: what it finds is true for the next login.
- The copy is a file of `bach-wm` alone. It begins with two lines of its own and is no settings file for people.

## In plain words

A Linux distribution, or our own desktop package, can now bring ready settings for windows, keys, bar and wallpaper. They count for everybody who has written none. Whoever wants to change something runs `bach-wm own-settings`, gets a copy in their own folder, and changes that. An update never changes the settings under a session that is running.
