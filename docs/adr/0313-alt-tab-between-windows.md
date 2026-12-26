# 0313: Alt+Tab between windows

Status: Accepted

## Context

W4 asks for Alt+Tab: windows in the order of their last use, as on other desktops. One quick press goes to the window used before. While Alt is held, each further Tab goes one window on. The order changes only when Alt is let go, and for that the window manager must hear it. A binding of `bach-wm-v1` hears its own key only, never a modifier (ADR 0196 rule 8). Many setups also have keys that walk through the workspaces by number, which `bach-wm` could only do with a script around it.

## Options considered

- **Let bindings match modifier keys**, so that a release of Alt is an event like any other. Apps would then miss a key they hear today, and two Alt keys, sticky keys and keys pressed before the binding began would each need a rule of their own. Rejected.
- **A list on the screen that shows the choice.** It needs drawing in `bach-wm`, which draws nothing yet. It can come later on top of this. Not now.
- **Bach tells once when given modifiers are all let go.** Chosen. The apps go on hearing every modifier.

## Decision

In the protocol:

1. **`watch_modifiers`**, a manage wish of the seat with a sum of modifiers. From the end of that round on, Bach waits until none of them is held on any keyboard, then sends **`modifiers_let_go`** once. When none is held already at that moment, or none was held for a moment since the wish, it sends it at once, so neither a quick press nor a short lock is ever lost. A later watch takes the place of an earlier one, 0 ends it without a word, and a bit that is no modifier is `invalid_modifiers`.
2. **It counts as a key event**: a manage round follows, and input waits for it (ADR 0196 rule 9). A lock, a console switch and an unplugged keyboard let go of modifiers too.
3. **The protocol stays at version 1** (ADR 0254). Both are last in their interface.

In `bach-wm`:

4. **`switch-window next` and `switch-window previous`**, on Alt+Tab and Alt+Shift+Tab. When `Mod` is Alt, these keys stay with the way back between workspaces (ADR 0247) and the actions have no default key.
5. **The order is that of the last use**, over all workspaces and monitors, and goes around at its end. Windows that never had the focus come last. Those out of sight in a scratchpad are left out, and so are those on a monitor that went away and is held for the grace period (ADR 0206), as long as another screen is lit; they keep their place in the order.
6. **Each step shows the window**: its workspace comes into view, it comes up and has the keyboard. **Windows only passed keep everything as it was**: which workspaces are in view, what is fullscreen, also in what their apps were told, where a dialog waits to be put, the order of floating windows, which window is urgent, also one that asked for attention during the switch, and where Mod+Tab leads.
7. **The switch ends** when the modifiers of its key other than Shift are let go. It also ends where it stands when anything else happens that changes windows, screens or settings: another key of `bach-wm`, a click, a window dragged or resized with the mouse, a window that opens or closes. The mouse takes no focus while it runs.
8. **A key without such a modifier, and `bach-wm msg`, make one step each**, a whole switch of its own: `next` then goes back and forth between two windows. A key that repeats takes further steps only while its switch runs, not after the modifiers were let go.
9. **The order is kept in the note** (ADR 0238), so it lives through a restart: a line `used WINDOWS...`, the last used one last, as in `history`.
10. **`workspace next` and `workspace previous`** go to the next workspace there is, by number, on whatever monitor that is not held as in rule 5, and around at the end. They have no default key.

## Consequences

- `Manage` of the model carries the modifiers to watch, and only when they change.
- For a switch the model keeps a copy of its windows, workspaces and screens until it ends.
- Apps hear Alt going down and up without the Tab, as with every binding. A few apps open their menu then.

## In plain words

Press Alt+Tab once and you are in the window you used before; again, and you are back. Hold Alt and press Tab several times to go further back, with Shift to turn around. You see each window as you come to it, and the ones you only passed are left just as they were. Letting go of Alt is the choice.
