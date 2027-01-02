# 0761: With focus click, launchers and new windows open where the mouse is

Status: Accepted

## Context

A launcher that names no screen opens on the one that `bach-wm` names, and that is the screen in focus (ADR 0254 rule 6). With `focus follows-mouse` the focus goes to the screen the mouse goes to (ADR 0263). With `focus click` it does not, and a click on an empty screen does not move it either. The settings of `bach-desktop` say `focus click`. So with several monitors the launcher stays on the one with the window clicked last, wherever the mouse is. New windows do the same (ADR 0231).

## Options considered

- **With `focus click`, the screen the mouse goes to gets the focus.** Then the keyboard leaves the window the person types in, which is what `focus click` is there to prevent. Rejected.
- **`bach-wm` names no screen with `focus click`.** Bach then takes the screen of the window with the keyboard, which is the same wrong one. Rejected.
- **Only launchers go by the mouse.** Then an app opens on another monitor than the launcher that started it. Rejected.
- **Launchers and new windows go by the mouse.** Chosen.

## Decision

1. **With `focus click`, `bach-wm` names the screen that the person last moved the mouse to,** onto a window or onto a bare part. The focus and the keyboard stay where they are.
2. **A key or `bach-wm msg` that changes the focus or brings the mouse along counts as newer, and so does a window dragged to another screen.** From then on the screen in focus is named, until the person moves the mouse onto something else.
3. **While the monitor of that screen is gone,** the screen in focus is named.
4. **A new window opens on that screen too and gets the keyboard,** also when an app opens it by itself. A dialog still goes to its parent, a window whose rule names a place goes there and takes the focus along as before, and a scratchpad goes to the screen in focus. A window that opens there with `focus no`, or under a fullscreen window without such a rule, leaves the focus where it is.
5. With `focus follows-mouse` nothing changes.

This changes ADR 0231 and rule 6 of ADR 0254 and adds to rule 8 of ADR 0263.

## Consequences

- It holds for everything that names no screen: launchers, notifications, and the area of a drawing tablet (ADR 0730).
- An app that takes long to start opens where the mouse is by then.
- The protocol stays as it is: `bach-wm` hears of these moves already.

## In plain words

Bach's desktop gives a window the keyboard when you click it. The launcher went by that too: it opened on the monitor where you clicked last. Now the launcher opens on the monitor where the mouse is, and so does the app you start with it. Moving the mouse alone still takes the keyboard from nobody.
