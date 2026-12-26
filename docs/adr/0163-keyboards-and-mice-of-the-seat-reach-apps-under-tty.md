# 0163: Keyboards and mice of the seat reach apps under `--tty`

Status: Accepted, amended by 0074 (a switch asked with Bach's keys lets go of the keyboards before it is asked)

## Context

ADR 0162 gave apps a seat, fed only by the nested window. Under `--tty` Bach already reads every keyboard of the seat through libinput, but only for its own keys: Ctrl+Alt+F1 to F12 and Ctrl+Alt+Backspace (`escape.rs`). Since M5 draws app windows on the real screens (ADR 0132), the real keyboards and mice must reach those windows too.

Under `--tty` several keyboards and mice can be plugged in at once, and any of them can go at any time. The seat has one keyboard and one pointer for the apps, so Bach has to join them: a key two keyboards hold is let go only when both have let it go, and a keyboard that goes lets go only of the keys it held. libinput names a device by a string; the input rules of ADR 0160 count a device by a number.

## Decision

1. **Every key, move, button and scroll of the seat's devices goes to the seat** while Bach holds the seat. Nothing reaches the apps while the session is on another console.

2. **Bach's own keys stay Bach's.** The key that completes Ctrl+Alt+F*n* or Ctrl+Alt+Backspace is not passed on, and so its release is not either. The keys held before it (Ctrl, Alt) were passed on; the console switch then lets them go (rule 5), so no app is left with Ctrl down.

3. **Each device gets a number of its own** while it is plugged in, counted from 1 (0 is the nested window), never one that a device had before in this run, and at most as many devices as the input rules take (64). A device beyond that is not heard until one goes. The numbers are forgotten at a console switch: every device is plugged in again for Bach when it comes back.

4. **Each keyboard holds its own keys.** Bach keeps, for each keyboard, the keys it holds, at most 128, and hands Smithay each keyboard as a source of its own, so that a key held by two keyboards stays down for the apps until both let it go. When a keyboard goes, the keys it alone held are let go, each with a serial of its own (ADR 0162 rule 9). A key past the 128 is not passed on, and neither is its release.

5. **A console switch takes the hands away.** When the seat takes the session away, every key and every button still down is let go for the apps, through the same rules as an unplugged device (ADR 0160 rule 9), before libinput is put to sleep. Releases that arrive later find nothing held and reach nobody.

6. **A pointer that moves by steps moves the rules' pointer by that many desktop units; a pointer that gives a place, such as a tablet or the pointer of a virtual machine, is laid over the box that holds every lit screen.** Scrolling is passed on as libinput gives it; a wheel notch also carries a distance (ADR 0162 rule 10), and lifting the fingers off a touchpad, or letting go of the button that scrolls with a TrackPoint, tells the app that the scroll stopped on that axis, and on no other. The app is also told which way the fingers moved, so that one that follows the hand, not the content, goes the right way with natural scrolling.

7. **A key still wakes the screens** after `bachctl screens off` (ADR 0110), and is also passed on. Pointer moves do not wake them yet; that comes with the idle step.

## Consequences

- `backend/devices.rs` numbers libinput's devices. `backend/tty.rs` sends libinput's events to the seat after the escape keys had their look, and takes the hands away at a console switch.
- `wayland/seat.rs` gains `key_from`, the record of each keyboard's keys, `hands_away`, `desktop` and the scroll conversion both backends use.
- No VM test drives a real keyboard or mouse yet: the VM's guest has none, and making one needs uinput in the guest and a test app that binds the seat. Until then the tests are in-process: two keyboards holding one key, a keyboard going with keys down, a console switch with a key and a button down, the cap on keys, the box of the lit screens, and an app that still hears the pointer when there is no keymap.
- Touchpad gestures, tap-to-click and pointer speed are M6's touchpad step.

## In plain words

Under the real-screen mode, the keyboards and mice plugged into the computer now reach the apps, not only Bach's own shortcuts. If two keyboards hold the same key, it stays down until both let go; pulling out a keyboard lets go only of its own keys. Switching to another console lets go of everything, so no app thinks Ctrl is still held when you come back. Bach's shortcuts for switching consoles and quitting stay Bach's.
