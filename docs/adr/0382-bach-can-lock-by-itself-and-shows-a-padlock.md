# 0382: Bach can lock by itself, and a locked screen shows a padlock

Status: Accepted

## Context

Until now the session is locked only when a lock program asks for it (ADR 0173). RFC 0055 turns that round: Bach locks first, and the lock program comes after. So there will often be a locked session without a lock program: from the lock until the program's first picture, after a crash until the next one starts, and for good when none starts.

What such a screen shows today is no good for that. It is black, or it carries Bach's own place number and frame counter when no window manager is expected (ADR 0173 rule 2, ADR 0350). Somebody who comes back to a black screen takes the machine for broken or switched off.

There is also a frame too many. When the graphics card draws, a finished frame waits until Bach hands it to the display. A frame of the desktop that was drawn just before the lock was still handed over after it. `locked` waited for the next one (ADR 0173 rule 4), so nobody was told too early, but the desktop stood on the screen a moment longer than it had to.

## Decision

1. **Bach can lock without a lock program** (`Server::locks`). It is the same step as for a lock program's request: from that moment no app hears a key, the pointer or a swipe, held buttons are let go, a drag ends, and the lock gets a number of its own. A lock program that asks later takes this lock over, as it takes over one whose lock program went away, under the same number. The session is not open for a moment in between. The part of Bach that drives the screens sees the lock at once (`LockNow`), so a screen that is set up or changes its mode in that same moment starts black and not with Bach's own number.
2. **"Asked" and "shown" are two things.** `lock_is_shown` is true once every lit screen has shown a frame drawn under this lock, by rule 4 of ADR 0173. It is found out also when no lock program is there, and it stays true when one takes over later. Whoever has to be told that the machine is locked will go by it.
3. **A frame drawn before the lock and not handed over yet is thrown away.** One that the display already has cannot be taken back. It is waited for, as before.
4. **While the session is locked, only the lock is drawn, over black.** Bach's place number and frame counter are gone too. This replaces the last but one sentence of rule 2 of ADR 0173.
5. **A lit screen on which nothing of a lock program is seen for 0.4 seconds gets a padlock,** which comes up within 0.3 seconds. So a lock program that is quick never makes it flash up. It is gone in the first frame in which a picture of the lock program is drawn there, also when that picture is see-through: then black is behind it and not the padlock. It does not matter why nothing is seen: there is no lock program, it has not drawn yet, or the renderer refuses all its pictures. The 0.4 seconds count anew for each lock, and go on when a lock program takes over a lock that stands. They count from what the display has shown, so a picture that was drawn and thrown away again before it came onto the screen changes nothing.
   - It is a fixed picture in Bach's code (`padlock.rs`), without a file or a font that could be missing. It is made of rectangles, with the round edges in eight steps of brightness. So it looks the same whether the processor or the graphics card draws.
   - It stands in the middle, about a tenth of the shorter side of the screen high, upright on a turned or flipped screen, and in the middle of the copied picture on a mirror. A screen with a side under 180 pixels gets none.
   - It says nothing else: no clock, no name and no word about a wrong password. Those are the lock program's.
6. **`bachctl status` says who holds the lock:** Bach alone, a lock program, or nobody since the last one went away. A screen's line ends with `padlock shown` from the moment the display has shown a frame with the padlock until it has shown one without it.

## Consequences

- Nothing in Bach locks by itself yet. The next step adds the `lock` block, the lock key, `bachctl lock` and the start of the lock program, and calls this.
- What changes today: when `swaylock` or `hyprlock` crashes, the screens show the padlock instead of black or a number. A lock program that needs longer than 0.4 seconds for its first picture has the padlock before it.
- Whether a frame has the padlock is decided while it is drawn (`backend::composed`): first black, then the lock program's pictures, then the padlock when not one of them was drawn, and the pointer over all. No frame has to guess what the next one will show. A frame for which no padlock is due, which is every frame of the desktop, is drawn in one go as before: a window's border and its round corners have to be drawn together.
- `flip::Sight` keeps for each screen since when, and under which lock, the display shows nothing of a lock program. It is told by the display's own word that a frame is shown. The black frame with which a screen starts, and the one with which it changes its mode in place, are frames like any other there: drawn under the lock, they count as locked.
- Tests: four in `wayland/locking.rs` with real apps (Bach locks and a lock program takes over, one that comes before the lock is shown, a button held at that moment, the lock is known at once to who draws), three in `wayland/covering.rs` that draw what a real screen shows: the padlock under the pointer and none behind the see-through surface of a lock program, each with the processor and with the graphics card's drawing library, and one when the renderer refuses the picture, only with the processor, because a test cannot make the other one refuse. The tests of how windows are drawn go through the same function. Then the padlock's shape, size, softness and delay in `padlock.rs`, its place on turned, flipped and mirroring screens and where none fits in `backend.rs`, and in `flip.rs` when a frame counts as drawn before the lock, a padlock as shown and a screen as bare.
- The VM test looks for the padlock on both screens after it killed the lock program, and refuses one while a lock program draws. A planted VM bug takes it away.

## In plain words

A locked screen without a lock program used to be black, as if the computer had died. Now a small padlock appears in the middle after a moment. You see it when your lock program has crashed or takes long to start. Bach also learned to lock without anyone's help. Nothing uses that yet; the next step connects it to a key, to a command and to the lock program that Bach starts.
