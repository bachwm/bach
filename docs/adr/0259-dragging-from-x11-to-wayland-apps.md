# 0259: Dragging things out of X11 apps

Status: Accepted

## Context

Things can be dragged from Wayland apps to X11 apps (ADR 0258), but not the other way round, and not from one X11 app to another when the two windows stand side by side: X11 apps see each window at the corner of the screen, because no Wayland app is told where its windows are. `xwayland-satellite` has no such change in work; its issue 133 asks for one.

An X11 app that drags keeps the mouse to itself, looks for the X11 window under the pointer, and asks it whether it takes the data. Over a Wayland window there is no X11 window to ask. And its own small picture of the thing cannot leave the window it came from.

## Options considered

- **Hand every drag of an X11 app to Bach at its start.** Then drags inside one window, such as sorting a list, would take the long way too, and each fault in it would break them. Rejected.
- **Hand it over when the pointer leaves the app's window.** Chosen.

## Decision

`05-x11-to-wayland-drags.patch` does this in Bach's own build of `xwayland-satellite`:

1. **A drag inside one window stays the app's own affair.** Once the pointer is outside the window with the left button held and the app has said what it drags, whichever comes last, `xwayland-satellite` starts an ordinary Wayland drag with the app's data. Bach's rules for drags hold from there on (ADR 0255).
2. **A drag belongs to one press and to the app that got it.** What an app says about an earlier press starts nothing, and an app in whose window no button is held cannot start a drag.
3. **Over anything that is not X11, a stand-in answers the app.** This is an invisible X11 window over the whole X11 screen. It says yes once the Wayland app under the pointer has chosen both a kind of data and an action, and takes the drop in its name. It is there only during a drag, and goes at the latest a second after the drag is over, whatever the app does, and at once when so much waits for it as rule 5 allows. Then it does not come back for that drag.
4. **Over an X11 window, the two X11 apps deal with each other.** `xwayland-satellite` brings that window to the front of the X11 screen and leads the X11 pointer to the same spot in it.
5. **After the drag, the X11 server hears first that the button went up, then where the pointer is.** Told the other way round, it forgets the held button on its own, and the app never hears of the drop. What the pointer does meanwhile waits, at most 256 events and a second.
6. **A drag outlives the window it began in.** Apps close such windows, for example a menu whose entry is dragged. From then on the X11 pointer is moved directly.
7. **The app's small picture follows the pointer everywhere.** Bach gets a copy of it as the picture of the drag, and the app's own one is taken away. This holds for apps that mark that window as such, as Chrome and GTK do, and only for a window of the app that drags. For others, the picture stays at the edge of the window it came from.
8. **Between an X11 app and a Wayland app, the action is always "copy",** as in ADR 0258. Two X11 apps settle it between themselves, as rule 4 says, and may well agree to move the thing.
9. **A press of Escape, a drop on nothing, and whatever else cancels a drag in Bach is told to the X11 app** as a drop that nobody took. When the Wayland app gives up after the drop, or asked for data after it and got none, the X11 app is told that the drop failed.
10. **Only the X11 app that drags is heard.** What another X11 app says to the stand-in counts for nothing, and so does what a window says that did not enter it first, or a drop before the button went up. `xwayland-satellite` asks what each drag and each copy holds, and for its data, through a window of its own, and takes a new one after a request that came to nothing, so a slow answer about the last thing never becomes the data of the next. The last 16 such windows are kept, because an X11 app ends when it answers a window that is gone. What still arrives there is taken away unread, because an app that sends long data in pieces waits for that before it goes on.
11. **Handing over data never holds up anything else.** The data goes to the reader as fast as it reads, while `xwayland-satellite` does its other work. At most 16 readers wait for the data of one copy or drag, one after the other, and one that sees nothing move for 5 seconds is given up. Data of at most 16 copies and drags is on its way at once; a reader that asks for more than that gets nothing, and none that was there before is cut off. An app that took the drop gets all the data it asked for before the X11 app hears that the drag is over. When something new is dragged or copied meanwhile, data on its way still arrives, and an X11 app whose drop was taken is told so at once. A reader that has to wait its turn then, or that asks for the older thing only then, gets nothing: X11 would hand its request on to the app with the newer thing. That also holds when the new thing comes in the very moment a request goes out: X11 numbers what it is asked and what it tells, so `xwayland-satellite` knows which app a request reached. The number is read with one line of `unsafe` in the patch, because the library `xcb` hides it. The same code carries what is copied in X11 apps, so all this holds for the clipboard too.
12. **At most 64 kinds of data are offered, each once and with a name of at most 256 bytes.** More kinds and kinds with longer names are left out, of a drag and of a copy. Those are the limits that Bach itself sets for one offer (`KINDS` and `KIND_NAME` in `wayland/clip.rs`), and one offer beyond them would end the connection of every X11 app.

Not part of this: dragging with a finger or with another button than the left one, and moving instead of copying.

## Consequences

- Nothing changes in Bach itself.
- The patch adds about 3,600 lines, half of them tests. It is the biggest of the five, and the one most likely to need work when the pinned commit moves.
- An X11 app that closes a window with selected text no longer makes the clipboard forget what another X11 app copied. That was a mistake of `xwayland-satellite` in the lines this patch changes.
- Chrome tells a page it was dragged from that nothing took the data, also when it was taken. It does the same between two X11 windows on a plain X server, so this is Chrome's own.
- Tests: 48, of which 43 with a real `Xwayland`. They cover drops on Wayland and X11 apps, cancelled drags, apps that answer late, wrongly or never, apps that interfere, windows that close on the way, the picture, clicks after a drag, how much may be offered, data asked for once there is something newer, and data that is long, slow to come, slow to be read or never read.
- Tried by hand on Bach's server with `bach-wm` at scales 1 and 1.5: a box dragged from an X11 Chrome into a Wayland one and into another X11 one, inside one window, out of the window and back, dropped on nothing, ended with Escape, and thrown fast; text and a picture from an X11 GTK app into a Wayland one; and text copied from one of these GTK apps to the other, both ways. That is no test in the repository.

## In plain words

You can drag things out of older apps too.

For example, you have a browser that still uses X11 beside a newer file manager. You take a picture from the page and drop it into a folder. The small picture follows the mouse over the gap and over the other window, and letting go drops it there. Press Escape on the way, and nothing happens.
