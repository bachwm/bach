# 0630: Bach has a screenshot tool of its own

Status: Accepted; the editor of point 6 is replaced by ADR 0631, and point 10 by ADR 0742

## Context

A common screenshot script for Hyprland asks a menu which of three things to take, then runs `slurp`, `grim`, `wl-copy` and a notification with an Edit button. Two of the three choices ask `hyprctl` and cannot work in Bach, and the notification needs a program that shows buttons. The flow is good: the image, or a link to it, can be copied right after the shot. So Bach gets a tool of its own with `swappy` for drawing, and of three mockups the one without a menu was taken.

`bachctl screenshot` stays what it is: a copy of what Bach last drew, whole monitors, without questions.

## Decision

1. **`bach-screenshot` is a program of its own** in a crate of its own. It uses only what `docs/interfaces.md` lists, so anyone can write another one and bind it to the key.
2. **The pictures are taken first, before anything is asked.** Each monitor then shows its own picture, dimmed, and what is taken is cut out of that picture. So a menu or a frame of a film stays as it was when the key was pressed, and the tool can never be in its own picture. When one monitor gives no picture, or gets another size while one picks, nothing is taken.
3. **There is no menu.** A click takes the window under the mouse, or the monitor where no window is; a drag takes a part of the monitor on which it began; Enter takes what is marked, which is the active window until the mouse moves; M takes the monitor under the mouse. Escape and the right button take nothing. A line at the bottom says so.
4. **The picture has the monitor's own dots,** upright also on a monitor that is turned or flipped, whatever its scale.
5. **It is saved and copied at once,** as a new file `screenshot_DATE_TIME.png` that only its owner can read, in the folder `Screenshots` of the person's pictures folder. The folder is the one of `user-dirs.dirs`, else `~/Pictures`.
6. **A card at the top right then offers three buttons.** "Copy image" copies the picture, "Copy link" the path of the file, "Edit" opens the file in `swappy`. It goes after 8 seconds in which the mouse was not on it. When the file cannot be saved, the card says why and the picture is copied all the same.
7. **The program stays until somebody else copies something,** because on Wayland the program that copied has to hand the data over at each paste. A paste that began is finished, for at most 30 seconds.
8. **One pick at a time.** A second start while one picks ends without a word. One while a card is shown has that card go first, so it is in no picture. When that card does not go within 2 seconds, no picture is taken.
9. **The windows come from `bach-control 1`,** whose list gets `active`, the window the person works in. Without that answer monitors and parts of them can still be taken.
10. **Print starts it** unless `wm.kdl` says otherwise.
11. **Its look comes from `bach-look`,** its texts from `bach-locale`, in English, Russian and Hebrew.

## Considered

- **Repairing the script.** It would keep five programs that have to fit together, and the card would need another program for notifications.
- **Taking the picture after the pick.** The screen would go on moving, and the tool would have to hide itself in time.
- **Capturing the window alone,** as Bach can (ADR 0352). It would show the parts of a window that something covers, which is not what the person saw and clicked.
- **A drag over several monitors.** They can have different scales, so the picture would have to be scaled.
- **An editor of our own** comes next, in a change of its own. Until then `swappy` does it.

## Consequences

- `bach-desktop` depends on `swappy` until our editor is there.
- A window that hides from capture is black, as everywhere (ADR 0351).
- While the session is locked the key does nothing.
- What is copied is lost when the session ends.
- Tests: the picking, the drawing and the saving alone; the whole program against Bach's real server with two monitors, one scaled, and with every turn and flip, with Enter, a click, a drag, M, Escape, the buttons of the card and two starts at once; one run in the VM test.

## In plain words

Press Print. Everything stands still. Click a window, or drag over the part you want, or press M for the whole monitor. The picture is saved and already copied, so you can paste it. A small card lets you copy the path of the file instead, or open the picture to draw on it.
