# 0732: A frame over the screens chooses the drawing area

Status: Accepted

## Context

Bach keeps the part of the screens on which a drawing tablet draws and changes it over the socket (ADR 0731). A person has nothing yet to choose it with. Where such an area should lie is seen only over the windows in which one draws, and it changes with the picture and the app. So it wants a key and a frame on the real screens, and not a small drawing of the monitors in the settings window.

The screenshot tool (ADR 0630) already covers several monitors of different scales, darkens them, lets a person drag a frame or click a window, and lets only one of itself run.

## Decision

1. **`bach-tablet` is a program of its own, the second one of the crate `bach-screenshot`.** It shares that tool's covers, frame, mouse and turns. Like it, it uses only what `docs/interfaces.md` lists, so anyone can write another one.
2. **The screens go on moving behind it.** Its covers are clear in the area and dark around it. The screenshot tool freezes the screens because it cuts its picture out of them; here nothing is taken.
3. **The area always has the proportions of the tablet,** so the pen uses all of it. A drag gives the largest such area that fits into both its sides, but none narrower than 100, which would be hard to take hold of. A tablet that does not say its size counts as 16 by 10. Other programs may ask Bach for other shapes.
4. **The mouse chooses.** A drag beside the area makes a new one on the monitor on which the drag began. A drag in the area moves it, also onto another monitor, where it becomes smaller when it has to. A drag at its lower right corner changes its size. A click on a window takes the area around it, which stays there when the window goes. When that area does not fit on the monitor, and on the empty desktop, a click takes the whole monitor. M takes the monitor under the mouse, A the active monitor again.
5. **Bach hears of an area when the button is let go,** so the pen can try it at once. Enter and "Save" send `tablet keep`. Escape, the right button, and a monitor that goes or changes its size send `tablet revert`.
6. **The pen is shown and chooses nothing.** The program asks for tablets, so the pen does not come as a mouse. A dot shows where it points, on the screen and on a small picture of the tablet. A pen that moved the area would move the place it points to with it, and would run away from itself.
7. **The active monitor is framed where the pen is, and without a pen near where the mouse is.** The state does not tell which monitor is active.
8. **Without a tablet it asks for one** and looks again once a second.
9. **It has no key by itself.** Most people have no tablet. The template of `wm.kdl` shows one.
10. **Its colours are those of the part `screenshot`** in `theme.kdl`.

## Considered

- **A crate of its own.** The covers, the frame and the talk with the session would have to move into a library first, for one small program.
- **The pen instead of the mouse.** See rule 6. A pen could give two opposite corners by tapping, but it reaches only the area it has, so a larger one could not be chosen.

## Consequences

- `choice.rs` has the rules of the mouse and `panel.rs` the bar, both without Wayland. `choosing.rs` talks with Bach. `told.rs`, which asks the socket, is now used by both programs.
- When the program is killed, Bach goes on with the last area it heard of, and does not remember it after a restart.
- Left out: an area over several monitors, one for each tablet, and the tablet's own buttons on its small picture, whose number Bach does not tell.
- Tests: the rules, the bar and the talk with Bach alone; the whole program against Bach's real server with two monitors, one scaled and turned, with a drag, a move onto the other monitor, clicks, keys, a pen, a second start, a monitor that changes its size, and a tablet that is plugged in late; one run in the VM test.

## In plain words

Press a key, and your screens go a little dark, except for the part where your pen draws. Drag a frame over the place you want, or click the window you draw in. You can try it with the pen right away: a yellow dot shows where it is. Enter keeps it, Escape puts everything back.
