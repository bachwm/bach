# 0440: The overview opens with a key or four fingers

Status: Accepted

## Context

Bach can show the workspaces of a screen as cards (ADR 0439), but nothing asks for it yet. The mockup of the overview says: Super+O or four fingers up open it, the usual keys and swipes work inside, and a click or Enter goes to a window. This record says how `bach-wm` does that. Labels and icons on the cards, typing to find a window and dragging windows between cards follow in records of their own.

## Options considered

How `bach-wm` hears Enter, Escape, arrows and clicks while no window hears the keys:

- **A launcher of its own over the whole screen**, which hears every key and click as any launcher does. That is needed once letters are typed. For five keys and a button it is a second way to hear the same thing, and it would have to draw. Left for the search.
- **Bindings that are on only while the overview is open.** Bach already tells the window manager about bound keys and buttons, and nothing has to be drawn. Chosen.

A button bound without a modifier would also take the clicks meant for the bar, which stays in reach during the overview:

- **`bach-wm` asks what is under the pointer and gives the click back.** Bach has no way to give a click back, and the bar would hear it late. Rejected.
- **Bach leaves a plain button to bars, launchers and notifications.** Chosen. A window manager that wants a button everywhere binds it with a modifier.

What happens to a workspace that is not there yet:

- **An empty card at the end that is not a workspace.** It would need a kind of card of its own in the protocol. Rejected for now.
- **Down from the last workspace makes the next one**, as going there by number does. It goes away by itself when it is left empty. Chosen.

## Decision

1. **Opening and closing.** The action `overview`, on Mod+o, opens the overview on every screen at once and closes it again. Enter and Escape close it too. `wm.kdl` can bind it to another key, and `bach-wm msg overview` does the same.
2. **By hand.** Four fingers up open it and four fingers down close it, and the zoom follows them: 300 units are the whole way. Let go, it opens or closes, whichever is nearer 0.3 seconds later at the speed of the hand. A cancelled swipe goes back. `overview-swipe 3|4|off` says how many fingers it takes. The two swipes need different numbers: a file that gives both the same is refused, and when the file names one, the other takes the number that is left.
3. **The cards** are 28 of 100 as wide as the screen and stand one above the other in the middle of the room that the bars leave, in the order of their numbers. When the column is longer than that room, the card of the workspace in view is in the middle, except near the ends of the column, which rest at the edges of the room. Behind them the wallpaper is dimmed by 45 of 100, and blurred unless `wm.kdl` turns blur off.
4. **The keys** do what they always do, because the workspace in view and its windows are the real ones. Three things differ:
   - The arrows also work without a modifier.
   - Up and down go to a window only when one lies straight that way in the same workspace. Otherwise they go to the workspace above or below, to the window that is nearest to the side one came from. At the end of the column they go to the screen that lies that way, or nowhere, and never to a window beside. A window moved up or down goes along the same way.
   - Down from the last workspace that has a window makes the next one.
5. **Closing goes to the window with the keyboard.** The view has followed it all along, so there is nothing to go back to: Escape and Enter are the same until there is a search to clear.
6. **Three fingers** up and down move the column and stop at a workspace, and to the side they move a row that scrolls, as fast as the small picture.
7. **A click** goes to the window under the pointer, where the cards are drawn at that moment, also while a hand pulls the column, or to the workspace when it hits a card and no window, and closes the overview. That counts when the button is let go within 8 units of where it went down. A click beside the cards does nothing. Mod and a button drag nothing while it is open.
8. **Looking around leaves no trace.** While the overview is open, the order of Alt+Tab, the workspace for Mod+Tab and the mouse stay as they were. Once it closes, the place one ended at counts.
9. **A plain button stays with the bar.** In Bach, a button bound without modifiers is not heard over a bar, a launcher or a notification, which hear it instead. While a menu is open it is not heard either: it closes the menu. The wallpaper does not count as a bar.

## Consequences

- `bach-wm-model`: `overview.rs` holds all of this, `swiping.rs` the hand. Windows on every card get a place and a size while it is open, also on workspaces that are out of sight, so their apps may be told a new size when it opens. `Wm::broken` and the random test cover it.
- The keys of the overview are in no mode of `wm.kdl` and cannot be changed there yet. A key that `wm.kdl` binds to a plain arrow, Enter or Escape rests while the overview is open.
- Three fingers change the workspace as before unless `wm.kdl` says `workspace-swipe 4`: then three open the overview, where they did nothing until now.
- `bach-wm` does not say on a card which workspace it is. The bar does. Labels come with the next step.
- `docs/interfaces.md` lists the protocol as before: rule 9 stands in the text of `get_pointer_binding`.

## In plain words

Press Super+O, or put four fingers on the touchpad and move them up: the screen steps back and you see all your workspaces, one above the other, with everything in them still running. Walk through them with the arrows. Enter takes you to the window you are on, and a click takes you to the one you click. Nothing you only look at is remembered: Alt+Tab still knows where you were before.
