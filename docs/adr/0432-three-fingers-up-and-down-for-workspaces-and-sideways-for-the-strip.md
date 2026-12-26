# 0432: Three fingers up and down for workspaces, sideways for the strip

Status: Accepted; rule 4 changed by 0435

## Context

A swipe of three fingers to the side takes the view to the workspace beside (ADR 0317), and workspaces pass by side by side (ADR 0333). Now a workspace can hold a strip of columns that is wider than the screen (ADR 0431), and the hand's natural move for that strip is to the side as well. The two can be split: up and down for the workspaces, to the side for the strip.

What moves under the hand should move the way the hand does. So workspaces have to pass one above the other from now on.

## Options considered

- **Three fingers for the workspaces, four for the strip, both to the side.** Nothing changes for workspaces, but one has to remember how many fingers do what, and four fingers have little room on a small touchpad. Rejected.
- **Workspaces pass by up and down only for a swipe, and side by side for a key.** The same two workspaces would then lie in two different ways. Rejected.
- **A style of its own for up and down**, beside `slide`. It would keep a picture that no longer fits any gesture. Rejected: `slide` now means up and down.

For how the strip follows the hand:

- **Only the picture moves**, as `hold_view` does it for workspaces, and the places change at the end. The pointer, the outputs that apps are told and the pictures they are asked for would all have to be taught about a second place. Rejected.
- **`bach-wm` moves the windows themselves**, a step in each round, and tells Bach that a hand moves them. A column that comes into view is then simply there: seen, drawn by its app and under the pointer. Chosen.

## Decision

1. **Workspaces stand one above the other.** The one with the higher number is below. With `style=slide` it comes from below and the other leaves at the top, one height of the screen apart, by key and by swipe alike. All else in ADR 0333 stays, with height in place of width.
2. **The first 10 units the fingers go decide** what a swipe is: more up or down, or just as much, is one for the workspaces; more to the side is one for the strip. It stays that until the fingers are lifted.
3. **Up and down** goes by the rules of ADR 0317: fingers up bring the next workspace of the screen, fingers down the one before. 300 units are one height of the screen.
4. **To the side** moves the strip of the workspace in view, on the screen in focus. It does nothing in another layout, and nothing while a fullscreen or maximized window covers the strip. The strip goes with the fingers, and 1200 units are one width of the area it has. Past its ends it gives a sixth of the way.
5. **When the fingers let go**, the strip looks where it would be 0.3 seconds later at the speed it has, and rests at the nearest place where a column begins or ends at the edge of the area. So no swipe leaves a column cut at both edges, and a flick goes further than a slow move. After a cancelled swipe it does the same without the speed.
6. **The focus stays while its column is whole in view.** Otherwise the nearest column that is whole in view gets it. When a floating window has the keyboard it keeps it.
7. **The swipe ends early** when something else changes the column with the focus, the workspace, the screen or the layout, and when a window is dragged or the settings are read. The view then goes by the focus, as ADR 0431 has it, and the rest of that swipe does nothing.
8. **Two render wishes on `bach_wm_output_v1`**, each for its round only and for the windows kept on that output (`keep_on_output`, ADR 0430) that the round moves without a new size:
   - `hold_row`: such a window is seen at its new place at once, also when `windows` has a pace. One that was still gliding is carried along and ends its glide.
   - `let_go_of_row(speed, duration, bounce)`: such a window runs there from where it is seen, along a spring, with the speed of the hand. As in ADR 0317, never so much that it would go too far because of it, and never against the way. It works when `windows` has no pace. A bad duration or bounce is the error `invalid_animation`.
9. **The spring** is the one `wm.kdl` gives for `windows`, or 300 milliseconds without bounce. With `motion reduced` or `off` the strip still follows the fingers, because it is the hand that moves it, and stands at its resting place at once.
10. **A restart in the middle of a swipe** finds the strip where it would rest without the hand.

## Consequences

- `bach-model`: `motion/slide.rs` counts in heights; `Row` in `motion.rs`, `Wish::Row` in `rounds.rs`, with planted bugs. `bach-core`: the two requests in `wayland/wm.rs`, with tests that look at the drawn pixels. `bach-wm-model`: `swiping.rs` and `strip.rs`; the random test swipes both ways. `crates/bach-wm/tests/bach.rs` swipes both ways through Bach's real server.
- This changes points 6 of ADR 0317 and 1, 2, 5 and the last consequence of ADR 0333.
- Each step of a swipe on the strip is a round, as with a dragged window.
- Swiping workspaces to the side is gone. There is no setting for it.
- 1200 units, 0.3 seconds and the sixth are guesses to be tried on the laptop. Step E9 of the hands-on guide covers that, since no automatic test has a real touchpad.

## In plain words

Put three fingers on the touchpad. Move them up or down, and the workspaces go by like floors of a house: up brings the next one from below. Move them to the side on a workspace with the scrolling layout, and the row of windows goes with your fingers. When you lift them, the row runs on a little and stops where a window lines up with the edge of the screen. If the window you typed in went out of view, the nearest one you can see whole gets the keys. On the other layouts a move to the side does nothing.
