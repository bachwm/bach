# 0299: An app hears from its screen when to draw

Status: Accepted

## Context

An app that wants to draw again asks for a frame callback, draws when it is answered, and waits for the next. So the answers set its pace. Until now Bach answered all of them from its own timer, every 16 ms (ADR 0040). That was made before Bach drew any app window.

A 60 Hz monitor shows a frame every 16.67 ms. The two clocks drift apart: over 25 frames the app is asked once more than the monitor can show, and now and then a frame is shown twice and the next one never. On a laptop with a 4K monitor the picture jerked (2026-12-23). A monitor of 144 Hz would never have shown more than 62 new frames of an app in a second. And an app on a hidden workspace was asked to draw 60 times a second for nobody.

## Decision

1. **The screen answers.** As soon as Bach has drawn a frame for a screen, it answers the frame callbacks of everything that stands on that screen. The app then has the time until that screen's next frame.
2. **Which screen that is** is decided as everywhere else: a window, with its subsurfaces, stands on one screen, also when it reaches over onto another (ADR 0124). A part of it must be in sight there; when none is, or when that screen is dark because it is held through a blip (ADR 0206), another screen that shows a part of it answers. A menu goes with its window, but it is asked about by itself: one that only the next screen shows hears from that one, because that is the monitor its pictures have to keep up with. A bar or a wallpaper stands on its own. While the session is locked, each screen answers its lock surface and no window. The pointer that an app draws and the picture of a drag are answered by the screen the pointer is on.
3. **A monitor that mirrors another answers nobody.** The copied screen does, so an app is not asked twice for one frame.
4. **What no screen shows is answered 10 times a second:** windows that are hidden, that wait behind the lock, that lie outside of every screen or that have not been drawn yet, a pointer that is too big to be drawn (ADR 0164), and everything while the screens are off, while there are none, or while the session is on another console. A screen that stops drawing for a while is covered by this too. Bach's timer looks for callbacks that have waited 100 ms. Other compositors do not answer such apps at all. Bach does, slowly, because an app that waits for the answer inside its drawing library stands still completely, and because the test of ADR 0042 can then go on telling a living app from a frozen one.
5. **An unseen window whose new size the window manager's round waits for is answered at once,** at the next turn of the timer. While the session is locked that is every window. The round waits at most 200 ms for such an app to draw (ADR 0192), and many apps draw only after their callback is answered. Once the round goes on without the app, the 100 ms count again.
6. **The nested window, the conformance tests and Bach's own tests keep the old way:** each turn answers everybody.

This replaces the sentence of ADR 0040 that frame callbacks are answered at the next tick of the 16 ms timer, and the sentence of ADR 0132 that they are sent on the server's own tick. The limits of both stay.

## Consequences

- An app draws exactly as often as its screen, whatever the monitor's speed.
- When a screen falls behind, its apps slow down with it, instead of drawing frames that nobody sees.
- Bach does not yet tell apps when a frame was really shown. That is what `wp_presentation` is for; video players use it.
- An app that is hidden and animates something will see big steps in time. That is the same with every other compositor.
- The VM test checks both sides: an app on a lit screen must be asked at least 20 times in a second, and at most about 10 times while every screen is off. One planted bug takes each of them away.

## In plain words

Bach told apps "draw your next picture now" by its own clock, and the monitor showed pictures by another one. The two clocks were nearly but not quite the same, so a picture was sometimes shown twice and another one skipped. Now each monitor gives the sign itself, right after it took a picture. Windows that nobody can see get the sign only ten times a second, which also saves battery.
