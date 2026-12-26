# 0261: A window is told once its app has said what it is

Status: Accepted

## Context

ADR 0193 rule 7 tells the window manager about every window that opens. Bach did so at the moment the app made the window object. An app says what the window is only after that: its name, its title, which window it belongs to and the sizes it allows are requests of their own, and the first commit ends them. When no round was open, the manage round started between the two, and the window manager heard of a window with no name, no title and no parent.

Two things went wrong with real apps. A dialog, such as the "Open File" dialog of draw.io, was tiled first and floated a round later, with half the screen as its size. And `bach-wm` looks at its window rules in the round in which it places a window (ADR 0271 rule 4), so a rule for an app's name could miss that app's window. Whether it happened depended on whether an earlier round was still open, so the tests did not show it.

Three ways out were looked at. The window manager could wait for a name, but some windows never get one, and every window manager would need the same trick. Bach could wait for the first picture, but then a window manager could not give the window its size before the app draws. The first commit is the moment xdg-shell itself sets for "the app has said everything, now answer", and River tells its window managers at the same moment.

## Decision

1. **Bach tells the window manager about a window at the window's first commit**, in one manage round, with the name, the title, the parent and the sizes. This says more precisely what "every window that opens" means in ADR 0193 rule 7.
2. **What the app asked for before that is kept.** A window that asks to be fullscreen or maximized, or to be brought up, before its first commit has the request told in the round in which the window is told. An activation (ADR 0207) rests on something the person did, so its trust does not wait for ever: it is told as untrusted when it waited for more than 10 seconds, or when the session was locked meanwhile.

   A request to be moved or resized with the pointer (ADR 0197 rule 6) is not kept: before the first commit of its window it is ignored. The person cannot hold a window that was never shown, xdg-shell lets the compositor ignore such a request, and wlroots answers it with a protocol error, so no app can count on it. Keeping it was tried, and needed a limit, an end and an order of its own, for a request that `bach-wm` does nothing with. After the first commit it is told in the next manage round, as before, which is the round of the window itself when that still waits. A lock now ends every such request that was not told yet.
3. **A window manager hears the same whether it was busy or idle.** When an earlier round is still open at the first commit, the window waits for its own round. It is then told with the name and the title the app had said at the first commit, and with what the app had asked for by then. A name, a title or a wish that came after it follows in the round after, as it would have with an idle window manager; `bach-wm` decides by the first ones how the window opens (ADR 0271). The parent and the sizes are told as they are when the round starts, because the parents of all windows are one tree: an old link beside new ones could make a loop. A window manager that takes over is told every window as it is then.
4. **A window that goes before its first commit is never told**, neither as opened nor as closed. A window manager that takes over hears only of the windows that had their first commit.
5. **Nothing else waits.** The app still gets its first answer from Bach at once, without waiting for the window manager. Bach's own window rules know the window from the moment it is made, as before.
6. **A window that takes its picture away and commits again is not told anew.** The window manager has known it since its first commit and goes on knowing it until it closes.

## Consequences

- A dialog floats from its first round. A window rule sees the app's name and title that were set before the first commit, for Wayland apps and for X11 apps alike, because `xwayland-satellite` also says them before it commits.
- An app that makes a window object and never commits it no longer takes room among the tiles.
- A name or title that an app sets only after its first commit still comes with a later round. ADR 0271's rule stands: how and where a window opens is decided once.
- `bach-wm` starts no drag for a window that comes with a request to be moved: it drags only windows that float in place already, and a new one has no place yet. Another window manager may use it.
- Tests: in `crates/bach-core/src/wayland/managers.rs` a window is told in one round with all its app said, a request to be fullscreen included, and not a moment earlier, a window that goes before its first commit is never told, a window manager that takes over is told a window only once it was committed, a title and a wish that come after the first commit while an earlier round is open are told in the round after the window, and a dialog and its parent that swap roles meanwhile never look like a loop; in `activations.rs` beside it an activation made before the first commit comes with the window, untrusted after 10 seconds or a lock; in `wm_mouse.rs` a request to be moved or resized made before the first commit is ignored, with a round open or not, and one made after it comes with a window that still waits, unless the session was locked meanwhile; a planted bug for that lock; in `crates/bach-wm/tests/bach.rs` a dialog whose app takes half a second to say whose it is never gets the size of a tile, and the window beside it keeps its size, and a window rule for an app's name fits a window that opens while nothing else happens.

## In plain words

When an app opens a window, it first creates it and then says what it is: "I am draw.io, my title is Open File, I belong to that other window". Bach told the window manager too early, between the two. So a file dialog was first treated as an ordinary window and squeezed into half of the screen, and only then recognised as a dialog. Now Bach waits until the app has finished saying what the window is, which takes a few thousandths of a second. Dialogs float right away with their own size, and your window rules always see the app's name.
