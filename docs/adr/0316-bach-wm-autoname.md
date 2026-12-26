# 0316: bach-wm-autoname

Status: Accepted

## Context

Hyprland setups often show on each workspace of the bar the icons of the apps that are on it. ADR 0315 lets a program do that for `bach-wm`. This is the program.

## Options considered

- **A crate of its own.** It would share the conversation, the pattern matching and the reading of files with `bach-wm`, which would need yet another crate for them. Not now.
- **A second program in the crate `bach-wm`.** Chosen. It adds no dependency.

## Decision

1. **`bach-wm-autoname`** names the workspaces until `bach-wm` ends, then ends too. `autostart-always "bach-wm-autoname"` in `wm.kdl` starts it with every start of `bach-wm`. It waits up to 5 seconds for the socket.
2. **`~/.config/bach/autoname.kdl`** is read by `bach-config` with the rules of the other files (ADR 0012): `version 1` first, one form for each setting, every mistake with its line.

   | Setting | Built in | Meaning |
   | --- | --- | --- |
   | `workspace` | `"{number} {icons}"` | a workspace with windows |
   | `empty` | `"{number}"` | one without; a workspace whose windows all have an empty icon is not one of these |
   | `window` | `"{icon}"` | each icon |
   | `focused-window` | `"{icon}"` | the icon of the window in focus |
   | `fullscreen-window` | `"[{icon}]"` | the icon of a fullscreen window |
   | `separator` | `" "` | between two icons |
   | `most-icons` | `6` | 1 to 32, and `more`, `"…"`, stands for the rest |
   | `same-once` | `yes` | equal icons are shown once |
   | `icon` | none | `icon "web" app-id="firefox*" title="*"` |
   | `other-icon` | `"{app-id}"` | the icon of any other app |

3. **The last `icon` line that fits counts**, as with window rules (ADR 0271), with the same patterns. An empty `other-icon` leaves other apps out.
4. **A saved file counts from the next change of the windows on.** A file with a mistake changes nothing, and the program says why. `bach-wm-autoname check` says it beforehand.

## Consequences

- With no file at all the bar shows the app ids, which is of use as it is.
- Two icons that need many bytes can fill the 64 bytes of a name; the rest is cut.

## In plain words

The bar shows which apps are on which workspace, with the icons you choose. You write one line for each app.
