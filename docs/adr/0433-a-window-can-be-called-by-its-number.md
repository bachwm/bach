# 0433: A window can be called by its number

Status: Accepted; since 0434 a number also does nothing while the monitor of its window is held and another one is lit (rule 2)

## Context

`bach-wm msg windows` and `bach-wm msg watch` tell each window with its number, the `id` that Bach gives it and no other window gets while Bach runs (ADR 0273, 0277). Until now no command took that number, so a program could show the windows but not go to one. The map of the scrolling layout for the bar, which comes next, needs just that for a click, and so does any launcher or script that lists windows.

## Options considered

- **The words `focus 12`**, beside `focus left`. One word less to learn, but one word would then mean two things in `wm.kdl`. Rejected.
- **Through Wayland, by the taskbar protocol** `wlr-foreign-toplevel-management`. Bars know it, but with it an app can also close windows and move them about, and a click needs only the focus. Rejected.
- **An action of its own, `focus-window ID`.** Chosen.

## Decision

1. **`bach-wm msg focus-window 12`** goes to the window whose `id` is 12. It does what an app's trusted request to be brought up does (ADR 0207): the workspace of the window comes into view on its screen, a window from a scratchpad is called, a fullscreen window that covers it goes back to its place, and the window gets the keyboard. In a strip its column comes into view, also when it already has the focus (ADR 0431).
2. **A number that no window has does nothing**, as a key that has nothing to act on. A window can close between the look and the command.
3. **It is an action like the others**, so a `bind` line takes it too. That is of little use, since the numbers are new after each login, but it keeps one list of actions for keys and commands (ADR 0272).

## Consequences

- `Action::FocusWindow` in `bach-config` and `bach-wm-model`. Nothing in Bach or its protocol changes.

## In plain words

`bach-wm msg windows` lists the windows, each with a number. `bach-wm msg focus-window 12` now takes you to number 12, wherever it is. The small map in the bar will use this when you click a window in it.
