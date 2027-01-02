# 0763: The template of wm.kdl is the desktop, and one command copies the templates

Status: Accepted. Changes rules 3 and 4 of 0580 for `wm.kdl`, and its last consequence. Builds on 0556.

## Context

After a clean install `~/.config/bach` is empty. Each settings file has a template that explains every setting (ADR 0580), but nothing on the way says where the templates lie.

There were two files for `wm.kdl`. The template explained everything and switched nothing on. The default of `bach-desktop` switched on the bar, the wallpaper and the launcher, and explained nothing. A person's file counts alone (ADR 0556), so whoever copied the template lost the bar and the wallpaper, and whoever copied the default did not find the keys of the windows in it.

## Options considered

- **Put the default's lines into the template when `bachctl` writes the file.** A copy made by hand would still be an empty desktop. Rejected.
- **Write the files at the first start.** Nothing is put into a home folder unasked (RFC 0054), and an own `wm.kdl` no longer gets the changes that an update makes to the default. Rejected.
- **One file that is both.** Chosen.

## Decision

1. **The template of `wm.kdl` is the default of Bach's desktop.** `share/bach/desktop/wm.kdl` is gone. The same file is installed as `/usr/share/bach/templates/wm.kdl` and, with the desktop, as `/etc/xdg/bach/wm.kdl`.
2. **What the desktop needs is switched on,** and the text says what happens without the line. So are the keys that `bach-wm` has by itself: they do the same as without the lines, and a person finds all keys in one block. Everything else stays behind `/-` as before. Tests name what may be switched on, and compare the rest with what `bach-wm` does by itself.
3. **`bachctl config init` writes `config.kdl`, `lock.kdl`, `power.kdl`, `theme.kdl`, `autoname.kdl` and `wm.kdl`,** each only when nothing has its name yet, and says for each file what it did. It can be run again. `login.kdl` belongs to the whole computer and is left out.
4. **The first five are built into `bachctl`,** so they fit its version. For `wm.kdl` it runs `bach-wm own-settings`, which copies the default that counts in the session, also that of another distribution.

## Consequences

- Without the desktop's package there is no default. `bachctl config init` then writes the other files, says that there is no default for `wm.kdl`, and ends with a failure. A copy of the template made by hand names programs there that are not installed.
- An own `wm.kdl` no longer follows the default. That was so before.
- A setting that a later version adds is not in a file that was written before. The installed template has it.

## In plain words

Run `bachctl config init` once, and the settings files are there, with every setting explained. Your desktop looks as before, because the file for the windows begins as that desktop, with all its keys. Files that you had stay as they are.
