# 0131: App windows hear about the real screens

Status: Accepted

## Context

The window rules of `bach-model` (ADR 0124, 0125) stand each app window on the desktop made of the screens they are told about. In the nested window that desktop is the one window (ADR 0129). With `--tty` the rules were never told about the real screens, so every window waited "in the dark" and was asked to fit 1280 by 720 whatever was lit, and the VM test checked exactly that (ADR 0128).

Drawing the windows on the real screens is the next step and needs this one first: a window must stand on a real screen before Bach can draw it there. The files that run the real screens, `backend/tty.rs` and `adapter/driver.rs`, belong to the work of M3 and M4, so this step changes them as little as it can.

## Decision

1. **The desktop the rules are told is the one Bach shows.** Whenever the driver arranges the desktop anew (the hook `Display::arranged`, called when the shown arrangement moves), `--tty` keeps the spots it was given: each screen on the desktop with its place, its corner and its size in desktop units, after its scale and turn (ADR 0057). A monitor that mirrors another is not on the desktop (ADR 0084), so it is not among them.
2. **They reach the rules after the step that changed them.** At the end of each turn of Bach's loop, `--tty` hands the spots it keeps, if any are new, to the Wayland server (`Server::screens`) and sends the answers the rules give at once. The driver's code does not call the server.
3. **Before the first arrangement, windows stay in the dark.** With no card or no screen yet, nothing is handed over, and a window gets the room for no screen, 1280 by 720, as before.
4. **A window is told when its room changes.** Whenever the server is handed the screens, every window whose room is then another than before gets a new answer with its new room, even when the rules ask nothing else of it. A window that opened before the first arrangement, as an app started with the session may, is told the room of its real screen as soon as there is one, and a window on a screen that gets another mode or scale is told its new room. The rules of ADR 0127 still bound the answers a window is owed.
5. **Nothing is drawn yet.** The windows stand on the real screens, get their room and their place, and are answered; the screens still show only the number of their place and the frame counter. Drawing them is the next step.

## Consequences

- The VM test's app is now told the room of a lit VKMS screen, 1024 by 768, not 1280 by 720; this replaces that check of ADR 0128. The test app reports every room it is told and the test waits for the last one, so a window that was answered just before Bach arranged its first screens passes once it is told the new room.
- In the VM run with `bachctl output 1 mode 800x600`, the test app's window must be told 800 by 600 while the trial runs and 1024 by 768 when it is put back.
- Two planted VM bugs: "app windows never hear about the real screens" drops the spots in `Display::arranged`, and "a window is not told that the room of its screen changed" tells no window of a new room; the VM test catches them by the rooms the app is told.
- `backend/tty.rs` gains one field of `Card`, the body of `arranged`, and one call at the end of `after_dispatch`. `Server::screens` compares each window's room before and after.
- Decision 4 is told by the server, not by the window rules of `bach-model`: the rules already say each window's room (`Windows::room`), and what is sent to an app stays the server's work.
- Not checked here: a window when every screen is asked off or the session is on another console. The arrangement does not change then, so windows keep their screens, which is what the rules want while nothing is shown.

## In plain words

Bach already decides where an app's window stands and how big it may be, but on the real screens it did not know which screens there were, so it treated every window as if no screen was lit. Now it tells its window rules about the screens it really shows, each time they change. A window that opens on a 1024 by 768 screen is told so, and a window that was already open, or whose screen changes its mode, is told its new room too. Nothing new is drawn yet; that is the next step.
