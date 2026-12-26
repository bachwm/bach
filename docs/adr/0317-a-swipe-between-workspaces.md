# 0317: A swipe between workspaces follows the fingers

Status: Accepted, partly superseded by 0432 (a swipe up or down changes the workspace, one to the side scrolls a strip)

## Context

The last part of W4 in `docs/bach-wm-roadmap.md` is a three-finger swipe between workspaces that follows the fingers. Bach already tells the window manager about swipes (ADR 0211), and it lets the windows of two workspaces pass by side by side when a screen changes its workspace (ADR 0333). What is missing is a way to hold that picture halfway, and rules for when a swipe counts.

## Options considered

- **Bach moves the picture by itself during a swipe.** The picture would follow the fingers without a round for each step. But Bach would have to know which workspace is next, when a swipe counts and what is past the last one, and that is the window manager's business. Rejected.
- **The window manager moves each window.** It would have to show the windows of the other workspace, which gives them the keyboard and the pointer, tells their apps about outputs and would draw them on the screen beside. Rejected.
- **The window manager says how far the view has gone, and Bach draws it** with the row of workspaces of ADR 0333. Chosen. It takes one round for each step, as a window that is dragged does.

## Decision

1. **Two render wishes on `bach_wm_output_v1`.** `hold_view(beside, by)` holds the view of a screen between its active workspace and the one beside it, `by` logical units away, positive towards the higher number. `let_go_of_view(speed, duration, bounce)` lets it run: on to the new workspace when the same round makes another one active, otherwise back. It runs along a spring of its own, so it works when `workspace` has no pace, which is how `bach-wm` starts. A bad duration or bounce is the error `invalid_animation`.
2. **Only the picture moves while it is held.** The active workspace, the keyboard, the pointer and what bars are told stay as they are. The windows of the workspace beside stay hidden for everything but the picture. They are seen where the window manager last put them, on their own screen only.
3. **The speed of the hand goes on**, but never so much that the picture would run too far because of it, and never against the way.
4. **A view grabbed on its way** goes on from what is seen, without a jump. When another workspace is still in view on the side the hand goes to, the one asked for comes after it, and the hand moves the view as much faster as it takes to reach it. What was in view when the hand took it stays until the hand lets go, so that turning back shows it again. A workspace that is still leaving on the wrong side stays there while it is in view, and comes in on the side of the hand once it is not.
5. **Everything else follows ADR 0333**: with the style `fade`, and so with `motion reduced`, the one workspace is as clear as the hand has gone; a window on no workspace stands still; and nothing follows the hand while a window of either workspace covers the whole screen or while Bach jumps (CPU drawing, a lock, a drag, a graphics card that is late). The workspace then changes at the end of the swipe, at once.
6. **`bach-wm` decides what a swipe does.** It works on the screen in focus. The first 10 units the fingers go say whether the swipe is one to the side; one up or down does nothing. Then 300 units are one screen's width. Fingers to the left bring the next workspace of that screen by its number, fingers to the right the one before. There is no way around from the last to the first. Past the last one the view gives a sixth of the way and goes back.
7. **A swipe counts** when it is past the middle at its end, or would be 0.15 seconds later at the speed it has. The speed is that of the last 100 milliseconds, but only since the fingers last turned round. So a short quick flick is enough, and one turned back at the end does not count. A cancelled swipe goes back. The change itself is the same as with a key, and the mouse goes along to the new workspace (ADR 0370).
8. **The view is let go early** when something else changes the workspace or the focused screen, when the screen goes, when a window is dragged and when new settings are read. The rest of that swipe does nothing.
9. **A pinned window** is on no workspace for Bach while the view is held, so that it stands still.
10. **Bach tells the steps on the way.** A round can wait 200 milliseconds for an app, and until now the window manager then heard only the last distance. So the first direction and the speed of a swipe depended on how busy the apps were. The new event `passed(msec, dx, dy)` on `bach_wm_swipe_binding_v1` tells each step with its time since the swipe began, by the clock of the touchpad, and one more at the end. At most 64 wait; of more, the first 32 and the last 32 are kept, because the first say the direction and the last the speed. `moved` stays as ADR 0211 has it.
11. **A swipe and a key keep their order.** The window manager hears of a key at once, also during a round, and until now a swipe that began before that key was told after it, and so changed what the key had just done. Bach now tells what a swipe did so far right before the event of a key or button binding, as it does for the mouse (ADR 0312). This changes ADR 0211, where a swipe was never told during an open round. The other way round, what a swipe does while keys or clicks before it still wait for a manage round (ADR 0196) waits behind them, with its own times. It is for the binding that was on when it began, or for none. Its steps take one place in that queue, at most 64 of them, and as in point 10 it is the middle ones that are joined. That holds also when the mouse moves at the same time: moves of the mouse and steps of a swipe are joined past each other, but never past a key or a click. A swipe that no binding was on for, or of a second touchpad while one swipes, takes no place at all. The mouse keeps its order too: what it did before a swipe began or ended is told before that, and what it did after is told after. So a mouse that goes to another screen during a swipe ends the swipe (point 8) and does not take it along, also when a round waits for an app.
12. **`workspace-swipe 3|4|off`** in `wm.kdl` says how many fingers it takes. It is 3 unless the file says otherwise. With `motion off` the workspace changes only at the end of the swipe.

## Consequences

- `bach-model`: `View` in `motion/slide.rs`, `Wish::View` in `rounds.rs`, with planted bugs. `bach-core`: the two requests in `wayland/wm.rs`, with tests that look at the drawn pixels. `bach-wm-model`: `swiping.rs`; the random test swipes too. `crates/bach-wm/tests/bach.rs` swipes through Bach's real server.
- When one swipe ends and the next begins before the same round, that round lets go of the view and `bach-wm` asks for one more round, which holds it again.
- The windows of the workspace beside are given their sizes and places when the swipe reaches them, because they may have changed since it was last in view. A floating window that was never in view gets its place then.
- Bach tells about a swipe only with `--tty` (ADR 0211), so it cannot be tried in the nested window. No automatic test has a real touchpad. Step E8 of the hands-on guide covers that.
- 300 units, the middle and 0.15 seconds are guesses to be tried on the laptop.
- A swipe over a fullscreen window is not followed by the picture, only its end counts.

## In plain words

Put three fingers on the touchpad and move them to the side: the next workspace comes in and goes with your fingers. Lift them past the middle, or flick quickly, and you are there. Lift them earlier and the picture runs back. If there is no workspace on that side, the picture gives a little and comes back. `workspace-swipe 4` in `wm.kdl` makes it four fingers, and `off` turns it off.
