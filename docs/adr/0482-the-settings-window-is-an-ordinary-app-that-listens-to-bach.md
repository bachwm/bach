# 0482: The settings window is an ordinary app that listens to Bach

Status: Accepted, rule 8 superseded by 0683

## Context

The settings window has its rules (ADR 0480) and its drawing (ADR 0481). It needs a window and a line to Bach. RFC 0056 wants every tool of Bach to be replaceable, so this one may use nothing that another program could not use (ADR 0400).

## Decision

1. **`bach-settings` is a Wayland app like any other.** It opens one `xdg-shell` window and uses only protocols that every app is offered. It needs `wl_compositor`, `wl_shm`, `wl_seat` and `xdg_wm_base`. With the protocols for fractional scales it is sharp at every scale, and with the one for pointer shapes it shows a hand; without them it still works. It uses `wayland-client`, `wayland-protocols`, `xkbcommon` and `rustix`, which the lock screen uses too.
2. **It talks to Bach over two lines of `bach-control 1`.** One watches, for as long as the window is open. Each request gets a short line of its own that names the run of Bach it was made for, so a request can never reach a Bach that was started later. Bach takes one request at a time on a line, and a watching line is busy with watching.
3. **Nothing makes the window stand still.** It never waits for Bach. A Bach that is gone is looked for again every second, and the window says so in place of the monitors. A request that is not answered within 5 seconds counts as failed. So does a watching line on which no state came within 5 seconds; after the first state Bach may stay quiet for as long as nothing changes. A line from Bach longer than 1 MiB ends the connection.
4. **Outside a session of Bach** there is no `BACH_SOCKET`. The window then opens all the same and says why it is empty. A program that ends without a word when it is started from a menu would look broken.
5. **The window has one size**, told as its smallest and its largest, so that `bach-wm` lets it float. It is the largest that fits the room Bach names, at most the size of the design. A window manager that gives another size is obeyed: the design is scaled to fit.
6. **A button acts when the pointer is let go on it**, not when it is pressed, so a slip can be taken back. It does nothing when the question, the list or the chosen monitor changed in between, so an answer never lands on a question that came up under the arrow. A monitor in the picture is chosen at the press, because the press may begin a drag.
7. **`Canvas::pixels` in `bach-core` hands out the picture that a canvas drew.** The tests compare it with what the window should show. It is a host's own picture and tells nothing of a session (ADR 0130).
8. **Launchers find it as "Displays"**, through `share/applications/bach-settings.desktop`, and only in a session of Bach.

## Consequences

- Anyone can write another settings window with the same powers.
- The window draws with the processor, at most once for each frame that Bach asks for, and only the part that changed. While nothing changes it does nothing.
- Tests: the whole program runs on a thread against Bach's real Wayland server and a stand-in for the control socket. What stands on the screen is compared with the drawing, dot by dot, beside the arrow. A click, a list, a drag and the keys must lead to the exact lines that `docs/interfaces.md` describes; the window must say that Bach is gone, come back, fit a small screen and end when it is closed.
- The VM test opens the window in a real Bach, on a scaled screen, and works it with a keyboard: a change is tried, put back, tried again and kept, and the program ends when its window is closed.
- Whether the window is sharp on a scaled screen is not compared by a test; `scripts/hands-on.md` asks a person to look.

## In plain words

The settings window opens now. You can click, drag the monitors and use the keyboard, and each change goes to Bach, which asks whether to keep it. It is a normal app: it uses only what any other program could use, so you or somebody else can write a different one. If Bach is restarted, the window waits and carries on.
