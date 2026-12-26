# 0520: Programs are told the keyboard layouts and the one that is on

Status: Accepted

## Context

Someone who writes in several layouts, such as `us`, `ru` and `il`, changes them with Alt+Shift, and the bar should show which one is on. In Hyprland it asks `hyprctl`; in Bach nobody could tell it, so it stayed empty. Wayland tells the layout only to the app that has the keyboard, and a bar never has it.

## Options considered

- **An answer from `bach-wm`,** as for workspaces. The layout belongs to Bach's keyboard and not to the window manager. Another window manager would have to offer it anew. Rejected.
- **A module of Bach's own for waybar.** It would work with one bar only. Rejected.
- **A new request in `bach-control`,** for the keyboard alone. A bar would then need a second way to hear of changes beside `watch`. Rejected.
- **A new name in the state of `bach-control`.** Chosen: `watch` then tells each change, `bachctl watch` gives it to scripts, and every bar that can run a command can show it.

## Decision

1. **The state has `keyboard`,** with the list `layouts` and `active`, which counts from 0. It is `null` while apps get no keyboard. `bach-control` stays at version 1, because names may be added (ADR 0400).
2. **Each layout has three names:** `layout` and `variant` as the settings write them, which are short and fit a bar, and `name`, which the keymap gives it, such as `Russian`. Where the settings name no layout, or could not be used, the short ones are `null`. Bach does not guess them.
3. **The names are read once for each keymap** and kept, because a program that watches has Bach make up to 20 states a second.
4. **It is told during a lock as well.** The layout is then the first one (ADR 0398) or the one the person changed to. It says nothing about the password, and the lock screen shows it anyway.
5. **Programs cannot change the layout yet.** Nobody asked for it, and it needs a decision about what holds during a lock.

## Consequences

- `docs/interfaces.md` has a module for waybar that needs only `bachctl` and `jq`. Any other bar can do the same.
- As with everything in the state, a layout that comes and goes within 50 milliseconds may not be told.
- A bar that watches gets a line for other changes too, such as a plugged monitor. It then shows the same layout again.
- Tests (`wayland/layouts.rs`, `control/speaking.rs`): three layouts changed by their keys, during and after a lock, a variant, settings without a layout, and a layout that does not exist, after which the usual one is told. The VM test presses Alt+Shift and reads the change with `bachctl state`.

## In plain words

Bach now tells any program which keyboard layout is on and which others there are. Your bar can show `us`, `ru` or `il` and follows when you press Alt+Shift. It is not tied to waybar: whatever can run `bachctl watch` can show it.
