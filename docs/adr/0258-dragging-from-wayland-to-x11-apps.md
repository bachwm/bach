# 0258: Dragging things from Wayland apps to X11 apps

Status: Accepted

## Context

People drag files between apps, whatever they use to talk to the screen. Between Wayland apps that works (ADR 0255). X11 apps open through `xwayland-satellite` (ADR 0256), which passes copied text on but no drag: over an X11 window a dragged file is refused.

X11 apps have a protocol of their own for this, called XDND. The two are close: an offer with the names of the data, an answer whether the app takes it, the drop, and the data on request.

## Options considered

- **Bach speaks XDND itself.** Bach would become a client of the X server that `xwayland-satellite` starts, and would have to know which X11 window is which of its own. `xwayland-satellite` knows both already. Rejected.
- **Wait until `xwayland-satellite` does it.** There is an open pull request for it, https://github.com/Supreeeme/xwayland-satellite/pull/534, which nobody has decided on. Rejected.
- **Take that pull request into Bach's own build** as a fourth patch (ADR 0257). Chosen. Its author stays named in the patch.

## Decision

1. **`04-wayland-to-x11-drags.patch` is the change of that pull request,** put on top of the first three fixes, with the corrections of rule 6. For an X11 app, `xwayland-satellite` plays the app that drags; for Bach, it plays the app that receives. The comments in it are its author's and stay.
2. **The X11 window under the pointer is asked, also when it names another window to answer for it** (`XdndProxy`). Bach's drag shows what it answers.
3. **The action is always "copy".** With "move", the Wayland app would delete the file once the X11 app says it has it. An X11 app that answers with another action, such as "move", counts as one that refuses, because it could move the file itself. "Private" counts as "copy", as the X11 protocol says.
4. **The data goes over in one piece.** More than one X11 message can hold, usually 16 megabytes, is refused. Files are dragged by their names, so this limits only pictures and long text.
5. **What is dropped has the same limits as what is pasted** (ADR 0257): the X11 app is told that there is no data when the Wayland app is silent for 2 seconds, after 10 seconds in total, or after 256 megabytes.
6. **The pull request is corrected where it went wrong.**
   Which window is asked:
   - A window that answers for another one counts only when it says so itself, as the X11 protocol asks. Otherwise the window under the pointer is asked. When another window starts to answer during the drag, the drag leaves the old one and asks the new one.
   - A window whose note that it takes drags is malformed, or names a version of the X11 protocol before 3, is passed over. A malformed note made `xwayland-satellite` stop, and every X11 app closed.
   - A drag that offers no kind of data is never taken. Here too `xwayland-satellite` stopped.

   What Bach is told:
   - When an X11 window refuses, or the pointer goes on to a part of the window that takes nothing, `xwayland-satellite` takes back both the kind and the action. It names no action that it does not give, because that breaks the protocol, and Bach would end its connection, and every X11 app with it (ADR 0255 rule 11).

   When the drop is handed over:
   - Only once the X11 app has answered about the last place of the pointer. When it refuses there, or says nothing for 2 seconds, the drag is cancelled. An answer that comes later than that counts for nothing, also when it waited because `xwayland-satellite` was busy.
   - An X11 app can refuse one place while Bach already drops, and then take the last one. Bach is then told the kind of data again, because an app that ends a drop without a kind breaks the protocol, and every X11 app would close with it.

   How a drag ends:
   - The Wayland app is told that it is done only when the X11 app says after the drop that it could use the data. Versions 3 and 4 of the X11 protocol do not say this; for them a drop counts as done.
   - It is told that the drag was cancelled when the window that took the drop closes, also while that window pastes something long, and when another X11 app takes over the X11 record of what is dragged, because the drop would then bring that app's data.

   Two drags in a row do not mix:
   - Each drag speaks through a new window of its own and carries the time at which it began. An X11 app that is slow with the first drag and asks for its data during the second gets nothing, unless it names no time, and what it says about the first is never taken for an answer about the second.
   - A drag that goes on to another X11 window before the last one answered goes on through a new window too, so that the late answer is not taken for one of the new window.
   - The last 16 of these windows are kept, because an answer to a window that is gone is an error that ends simple X11 apps. The oldest goes first.
   - A window whose drop an X11 app has not finished is kept beside those until the app finishes it or closes. While 16 drops wait like that, no X11 app is offered a drag.

This widens ADR 0257 rule 4: a patch may bring a feature that `xwayland-satellite` lacks, not only a fix.

Not part of this: dragging from an X11 app to a Wayland app, which follows, and dragging with a finger.

## Consequences

- Nothing changes in Bach itself. Without Bach's own build of `xwayland-satellite`, X11 apps still refuse what is dragged onto them.
- When the pinned commit has the change, the patch is dropped, or shrinks to the corrections that are still needed.
- An X11 app that hangs after the drop keeps the Wayland app waiting until it closes or the next drag begins.
- Tests: 1 that comes with the change: a file is dragged onto an X11 window, taken, dropped and handed over. It now refuses in between, and the test compositor checks the preferred action. 12 of ours for the other corrections and for rule 5. All run with a real `Xwayland`.
- Tried by hand on Bach's server with `bach-wm` at scales 1 and 1.5: a box dragged from a Wayland Chrome into an X11 Chrome, and a small picture from a Wayland GTK app into an X11 one. That is no test in the repository.

## In plain words

You can drag things from a newer app onto an older one.

For example, you take a file in your file manager, which uses Wayland, and drop it onto an older app that still uses X11, such as an image editor. The app opens the file, and the original stays where it was. For the other way round, a further step follows.
