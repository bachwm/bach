# 0413: Apps hear when a picture reached the screen, and when a key was pressed

Status: Accepted

## Context

In daily use Bach felt clunkier than Hyprland. What makes a compositor feel slow is the delay between a key press or a movement of the mouse and the moment the answer is on the screen. Nothing measures that delay in Bach today. `scripts/compare.py` counts work and evenness, not delay.

An app can measure it itself, in any compositor, when it knows two times by the same clock:

- **When the kernel heard the key.** `wl_keyboard` and `wl_pointer` give each event a time. Bach put the time there at which it passed the event on, so whatever Bach had wasted before that was invisible.
- **When the picture the app drew for that key was on the screen.** The standard protocol `wp_presentation` tells that. Bach did not offer it. Chrome, mpv and games use it as well, to show each picture of a video at the right moment.

## Decision

1. **Bach offers `wp_presentation`, version 2, on real screens only, also to sandboxed apps.** When Bach runs in a window of another session it does not know when its own window was shown, so it does not offer it there. The code is Bach's own (`wayland/presented.rs`), like that of the other protocols that depend on how Bach keeps waiting commits (ADR 0123, 0244).
2. **A picture counts as presented by the first frame that shows it, once the kernel says that this frame is on the screen**, with the time and the number of the refresh that the kernel gives. When the driver gives no time, Bach takes its own clock and leaves the mark "by the hardware's clock" out. The kernel's number has 32 bits and starts over after some months; Bach goes on counting.
3. **What a frame shows is what the renderer really drew of it.** A surface counts when its own picture lies on the screen, not when only its window does. A picture that the renderer refuses never counts. A window that is drawn as one joined picture, or whose corners are, counts for the parts that lie in the pictures that were really drawn. One that lies wholly under another window counts, because Bach draws it all the same. When a window stands on two screens, both frames hold its picture, and the first that reaches its screen counts. A mirror never does.
4. **A frame that fails or is thrown away decides nothing.** The pictures it held wait for the next frame that shows them, because that is when they are first seen. The frame itself holds a token; when the frame is dropped, on whatever way, the token goes with it, and its pictures wait again unless another frame still holds them.
5. **Bach says `discarded`** when a newer picture took the place of one that no frame had brought to the screen, and when the surface goes, also while a frame with it is on its way. When only the window, menu, bar or lock surface goes and the `wl_surface` stays, everything that was committed before is answered so at once, except a picture that a frame on its way still holds: that one hears what becomes of the frame. It does not matter who ends it: the app, or Bach, which dismisses a menu, takes a bar away with its screen, and forgets the lock's surfaces when the session opens.
6. **A window that nobody sees hears nothing** until one of these things happens.
7. **An app that leaves more than 64 requests of one surface unanswered is let go**, like one that asks for too many frames (ADR 0120). Requests of a frame on its way count too. Bach never drops single requests, because all requests for one picture must hear the same.
8. **Keys, clicks and movements of the pointer carry the kernel's time**, in milliseconds by the clock `CLOCK_MONOTONIC`, which is also the one `wp_presentation` uses. They keep it while they wait inside Bach for the window manager (ADR 0196); movements that were joined there carry the time of the last one. Events that Bach makes itself, such as a movement because a window went away under the pointer, carry the time at which they were made.
9. **`cargo xtask wayland-delay [--seconds N]` measures the delay** in the compositor it is started in. It opens a window, changes a small part of it for each key, click and movement of the mouse, waits for the compositor's word before it draws again, as apps do, and says how long it took until the app heard of the event and until the answer was on the screen: usually, for 95 of 100, and at worst. A picture that was never shown, or that left the screen as it was, hands its events to the next one, so each event counts with the first picture that really changed something for it. It ends in time also when the compositor stops answering. The whole window has to be in view on one screen: with a window on two screens, the first of them may show only the part that does not change (rule 3). Bach tells an app which outputs its window is on, so the test app leaves out, and counts, what it drew while that was not exactly one, or while that changed. After that it first draws one picture that counts for nothing, because only then it knows again what that screen shows. The output says that this is right only in a compositor whose events carry this clock, and events with a time that cannot be right are left out and counted.
10. **`xtask` may use `rustix`**, which Bach itself already uses, to read that clock.

## Consequences

- The number leaves out what happens before the kernel hears a key, inside the keyboard, and after the picture is handed to the monitor, inside the monitor. Both are the same for every compositor on the same machine.
- The times of events are whole milliseconds, so each delay is up to one millisecond too long. That is so in Hyprland too.
- When Bach learns to rest while nothing changes, a request that waits must have the screen drawn once, because only a frame can answer it.
- Tests: the order of asking, committing, waiting, showing and replacing as pure rules; the same over the wire, with frames that the CPU really draws, for two screens that show the same window and finish in either order, a hidden window, a locked session, a surface inside a window and one that lies off every screen, a frame that was lost, and a surface, a window, a bar or a lock that goes before or while its frame is on its way; which surfaces a frame shows, also of windows that are drawn as one picture; the time of a key, a click and a movement, also after they waited for the window manager; what the test app counts. In the VM a key is pressed five times and the app must say that all five were on the screen, with a planted bug beside it.
- Tried by hand on 2026-12-23 in Sway without a screen, with a made-up mouse of 200 movements a second: 0.8 ms until the app heard and 24 ms until the answer was on the screen, at 60 pictures a second.
- Not checked: a real graphics card, and that a completion which Bach reads while it resets another screen is told too. That takes a card with two screens of which one stalls. Both ways go through the same function. The comparison on the laptop follows.

## In plain words

To find out why Bach feels slower than Hyprland, we have to measure how long it takes from pressing a key until something changes on the screen. For that an app needs two times: when you pressed, and when its picture was really visible. Bach now tells apps both, the second one through a standard protocol that video players use as well. A small test program uses them: start it in Bach and in Hyprland, move the mouse, type a little, and it says how many milliseconds each took.
