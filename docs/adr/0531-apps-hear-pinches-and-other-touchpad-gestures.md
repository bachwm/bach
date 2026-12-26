# 0531: Apps hear pinches and other touchpad gestures

Status: Accepted

## Context

On a laptop, two fingers that move apart on the touchpad zoom a web page, a map or a photo. libinput recognises that as a pinch and tells Bach: a start with the number of fingers, each step with the movement, the scale since the start and the turn, and an end, which is cancelled when it was no real pinch. Bach dropped these reports, and offered apps no protocol for them. The same protocol, `zwp_pointer_gestures_v1`, carries two more gestures: a hold, which is fingers that rest on the touchpad (GTK apps stop a page with it that still rolls after a scroll), and a swipe of three or more fingers. ADR 0211 gave swipes to the window manager that binds them and left apps for later.

## Decision

1. **Bach offers every app `zwp_pointer_gestures_v1`, version 3**, with Smithay's code, sandboxed apps too: an app hears only what happens on its own surface. Each gesture object counts as a device in the app's allowance (ADR 0120).
2. **A gesture belongs to the app whose surface is under the pointer when it begins.** Over no surface it is heard by nobody, also when the pointer comes onto one meanwhile. When the pointer leaves the surface, the app is told that the gesture was cancelled, and nobody hears the rest.
3. **A swipe that the window manager has bound goes only to it, as before.** That is decided when the swipe begins. A swipe of fingers it has not bound now goes to the app, and all swipes do in safe mode. This replaces, in point 4 of ADR 0211, that such a swipe reaches nobody. Pinches and holds always go to the app; the window manager cannot bind them.
4. **One gesture runs for the apps at a time, and it belongs to the touchpad that began it.** What another touchpad does meanwhile is dropped. When a touchpad begins a gesture without having ended its last one, the last one ends as cancelled first, whichever of the two was for an app and whichever for the window manager.
5. **A lock, a console switch and the unplugging of the touchpad end the gesture as cancelled**, because libinput's own end may then never come. While the session is locked nobody hears a gesture, the lock program included, since a lock screen has nothing to zoom.
6. **None begins during a drag**, of the window manager or of something an app lets the person carry. A drag that starts takes the pointer from the app, which cancels the gesture (point 2).
7. **A gesture waits like a scroll while the window manager answers a key** (ADR 0196). Steps that wait are joined into one: movements and turns are added, and the last scale counts, because the scale is told since the start. Steps let the pointer's movements and the steps of another touchpad by, so that all at once cannot fill the queue. The joined step stands behind the movements it passed, so an app that the pointer left meanwhile hears none of it. The pointer's own movements are joined as before, so a way out of a window and back while input waits does not count as leaving it.
8. **Pinches and holds count as use**, like scrolling (ADR 0169): they light dark screens and put off the lock.
9. **Only with `--tty`.** The nested window gets no gestures from its host.

## Consequences

- `crates/bach-core/src/wayland/gestures.rs` holds the rules, `wayland/gesturing.rs` their tests on the wire, and `backend/tty.rs` hands on what libinput reports.
- The test that an unbound swipe takes no place in the queue now says how little it takes: its start, one joined step and its end.
- X11 apps hear no pinches: `xwayland-satellite` does not pass them on.
- The VM has no touchpad, so no VM test. The guide `scripts/hands-on.md` has a step for a real one.

## In plain words

Two fingers moving apart or together on the touchpad now reach the app under the pointer, so a browser can zoom the page. Apps also hear when fingers rest on the touchpad, and a swipe with more fingers when the window manager has no use for it. Swiping between workspaces works as before. Nothing of this reaches an app while the session is locked.
