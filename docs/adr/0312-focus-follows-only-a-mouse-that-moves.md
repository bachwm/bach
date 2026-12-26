# 0312: Focus follows only a mouse that moves

Status: Accepted; what rule 4 says about the news of a drag is replaced by rule 7 of 0279

## Context

Focus follows the mouse in `bach-wm` (ADR 0231 rule 5): when Bach says that the pointer came onto a window, the window gets the keyboard. Bach says so also when the pointer lies still and a window opens, closes, moves or comes into view beneath it (ADR 0197 rule 3). So a person who changes windows with the keys could lose the keyboard at once to whatever now lies under a mouse nobody touched. ADR 0271 names one such case, a window with `focus no` that opens under a still pointer. Switching windows with Alt+Tab, which comes next in W4, would meet it all the time.

## Options considered

- **`bach-wm` guesses**, for example by ignoring the pointer for a moment after each key. It would lose real moves and still be wrong after a slow app. Rejected.
- **Bach tells `pointer_enter` only when the pointer moved.** Then the window manager would not know which window is under a still pointer, which it needs to know for a drag that starts there. Rejected.
- **Bach tells both**: which window is under the pointer, as today, and that the person moved the pointer there. Chosen.

## Decision

1. **A new event `pointer_moved` of the seat.** It follows `pointer_enter` when the person moved the pointer while it was over that window, in the same manage round when the move brought it there, else in the round after the first move on it. It comes once for each `pointer_enter`, and once more when the person moved to something else and back before a round could say so. Like that one it starts a manage round and input does not wait for it.
2. **Moved by the person** means a mouse, a touchpad or the like. A screen that comes or goes and takes the pointer along does not count, nor does a report that leaves the pointer where it is, nor a drag of the window manager, during which nothing is under the pointer (ADR 0197). While a held button, a menu or something carried keeps the pointer with another window, a move onto a window is kept, and told once that window hears the pointer, unless the layout put another one there first. A move made while an app holds a button or something is carried is told only once that ends, also one back onto the window where it began (ADR 0255 rule 7); one made before the press is told as usual.
3. **`bach-wm` gives the focus on `pointer_moved` only.** `pointer_enter` just says what is under the pointer. A click focuses as before.
4. **What the hands did first counts first.** Moves and clicks are told in the order they happened. Bach tells a bound key at once, also while a round is open (ADR 0196), but the news of the pointer waits for the next manage round. So when a binding is heard while such news waits, Bach tells which window the pointer is over, the moves and the clicks right before the binding's event. An app's request to be moved or resized and the news of a drag keep waiting for the round: they go with a window that may not be told yet, and a lock takes them back (ADR 0261). The other way, that the window manager keeps the key until the round starts, was tried and dropped: by then the layout may have put another window under the pointer, or the window that the key was meant for may be gone.
5. **The protocol stays at version 1**, as in ADR 0254: `bach-wm` and Bach are built together. The event is the last one of its interface, so the numbers of the others stay.

## Consequences

- After a change of workspace, of windows or of sizes by the keys, the keyboard stays where the keys put it until the mouse moves. The first move onto that window, or on it when it came under a still pointer, gives it the focus. A window that already had its move told keeps quiet: who moves onto a window, goes elsewhere with the keys and then moves within that window gets it back only by leaving it and coming again, or with a click.
- A window with `focus no` that opens under a still pointer no longer gets the focus, which ADR 0271 had left open.
- A window that closes under the pointer no longer gives the focus to the one that shows up beneath, but to the one that had it last.

## In plain words

Until now the window under the mouse could take the keyboard although you never touched the mouse: you pressed a key, the windows changed places, and another one happened to end up under the arrow. Now only moving the mouse does that.
