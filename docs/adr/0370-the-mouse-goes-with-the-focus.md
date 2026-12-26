# 0370: The mouse goes with the focus

Status: Accepted

## Context

Someone with three screens moves between windows with the keys. The keyboard went to the new window and the mouse stayed where it was, often on another screen. "When I change focus, the mouse should go with the focus" (Dec 23). It also matters for what comes next: the first small move of a mouse that was left behind takes the focus back to the window under it (ADR 0312).

`bach-wm` could not do it: it never knew more than which window the pointer is over, and the protocol gave it no way to move the pointer.

## Options considered

- **`bach-wm` computes a spot and asks for it.** It doesn't know what menus, bars, launchers or safe mode's leftovers lie over the window, so it would put the pointer on something else. It would also be a way for a window manager to move the pointer anywhere, at any time. Rejected.
- **Bach moves the pointer whenever the keyboard goes to another window.** Then a window that opens, or an app that closes, would pull the mouse from under the hand. Bach doesn't know why the focus changed. Rejected.
- **`bach-wm` names the window or screen, Bach finds the spot.** Chosen.

## Decision

1. **Two new requests of the seat, `pointer_to_window` and `pointer_to_output`.** They belong to a render round. The last one of a round counts, and it is carried out once the round is shown, so the window stands at its new place already. A window that closed in the meantime is left out.
2. **Bach picks the spot.** If the pointer is over that window or a popup of it, or on that screen, it stays where it is. Otherwise it goes to the middle of the part of the window that is on a screen, the window's own screen first. If something covers that middle, it goes to the middle of the largest rectangle of the window that nothing covers. A bar or an overlay covers only where it listens to the pointer. If all of the window is covered, the pointer stays. For a screen it is the middle of the screen. A screen whose monitor went away and is only held for the grace period gets no pointer. The search looks at 256 covering pieces and keeps the 64 largest free ones; each spot is checked with the same rule that decides who hears the pointer, so with more than that the pointer may miss the largest part or stay, but never lands on something else.
3. **Bach leaves the pointer alone while something has a hold on it**: a button is down, also one that only the window manager hears, a menu is open, something is carried, an app holds the pointer (ADR 0262), the window manager drags, or the session is locked. The request is then dropped, not kept for later.
4. **It is not a move of the hand.** The window under the pointer is told with `pointer_enter`, and the app hears that the pointer came in. `pointer_moved` and `pointer_output` (ADR 0312, 0263) still wait for the person.
5. **`bach-wm` asks after what the person did with a key or with `bach-wm msg`**, when that changed the focused window or the focused screen, or when it moved the focused window or swapped it with the big one. An empty workspace gets the mouse in the middle of its screen. Alt+Tab brings the mouse once, when Alt is let go. A focus that the mouse, a click, a bar, an app, or a window that opens or closes changed leaves the mouse where it is, and so does a drag. What an app or a bar gives the focus to after the key leaves the mouse where it is. A mouse that the hand moves elsewhere before the round is shown is not brought back: `bach-wm` drops its wish when it hears of it in time, and Bach drops the request when the hand went to another window or screen, or clicked, since the manage round began.
6. **`mouse-follows-focus no` in `wm.kdl` turns it off.** It is on when the file doesn't say, also with `focus click`.
7. **The protocol stays at version 1**, as in ADR 0312. The requests are the last ones of their interface.

One fault came up on the way and is fixed here: when a button went down while an app held the pointer, Bach still told the window manager for a moment that the pointer was over that app, although another window lay over it.

## Consequences

- With both this and focus that follows the mouse on, the arrow and the keyboard are in the same window after every key.
- In the nested window of `bach-core` the arrow comes back to where the desktop's own mouse is with its next move, because the desktop tells Bach places and not ways. On real screens it stays.
- Safe mode's Super+Tab doesn't bring the mouse.
- Whatever later changes the focus by hand, such as a swipe, goes through the same helper (`Wm::led`) to bring the mouse along.

## In plain words

When you go to another window, workspace or screen with the keys, the mouse arrow now goes there too, into the middle of the window. If the arrow is in that window already, it doesn't jump. When you use the mouse itself, or when a window opens by itself, nobody moves your mouse. If you don't like it, write `mouse-follows-focus no` in `wm.kdl`.
