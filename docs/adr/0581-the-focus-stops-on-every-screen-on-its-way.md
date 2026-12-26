# 0581: The focus stops on every screen on its way

Status: Accepted

## Context

Mod and a direction gives the focus to the nearest window on that side, on any screen, and to the next screen only when there is no such window (ADR 0231 rule 5). With three monitors in a row and none of its windows on the middle one, the key went from the left monitor straight to the window on the right one. An empty monitor was jumped over, though a person may want to go there and open something.

The same happened when the middle monitor held only windows that the key does not look for: from a tile, a floating or a fullscreen window.

## Decision

1. **A direction key never jumps over a screen.** A screen is on the way when it lies wholly beyond the screen in use, shares some of the height of the focused window (or of its width, for up and down), and the screen that the key would go to, or on which its window stands, lies wholly beyond it. The one with the nearest edge counts first. Two screens that both stand next to the one in use are not on the way to each other, even when one is wider and its window stands far out: the focus goes to a neighbour and jumps over nothing.
2. **On that screen** the nearest window of the same kind (tiled or floating) gets the focus. When there is none, the screen itself gets it, as when the mouse goes there (ADR 0263): the window used last there gets the keyboard, or none when the screen is empty. New windows and launchers then open there, and the next press goes on from that screen.
3. **A screen that is held** for the grace period (ADR 0206), or that lies above or below the way, does not stop the focus.
4. **Nothing else changes.** The search for the nearest window is as before, over all screens at once. When it finds one on the screen in use, that window gets the focus, whatever lies beside that screen. Moving a window with Mod+Shift and a direction already takes the nearest screen, empty or not (ADR 0374).

## Consequences

- With an empty monitor between two windows it takes two presses to go from one to the other. That is what was asked for.
- `Wm::screen_before` in `crates/bach-wm-model/src/lib.rs` finds the screen on the way.
- Tests: an empty screen in the middle there and back, a tall one beside a window near the top, one with only a floating window, a held one, one that is not in the way, and an empty one under a wide one that both stand next to the screen in use.

## In plain words

Press the key for "go right" and the focus moves to the monitor on the right, also when that monitor is empty. Press it again and it goes on to the window on the monitor after that. Before, the empty monitor was skipped.
