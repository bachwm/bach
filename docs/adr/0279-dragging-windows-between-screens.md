# 0279: Dragging windows between screens

Status: Accepted; a tile that is resized stays in its place and no longer floats as in rule 6 (0589); no app takes the place of a window any more, so that case of rule 7 is gone (0750)

## Context

Mod with the left button drags a window in `bach-wm` (ADR 0231 rule 6). Three things about it do not hold up on a desk with several monitors:

- The window can't leave its screen. Its spot belongs to the screen of its workspace, and at least 40 units of it always stay there (ADR 0231 rule 2). Whoever drags it on sees it stop at the edge.
- A dragged tile stays floating. Daily use needs dragging between screens. Tiles go Hyprland's way: they tile again where they are dropped.
- A lock of the session ends the drag in Bach (ADR 0197 rule 5) without a word to the window manager. `bach-wm` went on believing in it and refused every later drag, until that window closed.

`bach-wm` knows how far the pointer went during a drag, but not where it is, so it can't tell which screen it is on.

## Options considered

- **Go by the middle of the window** instead of the pointer. No change to the protocol, but a wide window held at its left edge would change screens long after the hand did, and nobody could say which tile it is dropped on. Rejected.
- **Bach tells which screen the pointer is on.** Enough to change screens, not to find the tile. Rejected.
- **Bach tells the pointer's place during a drag.** Chosen.

## Decision

1. **A new event `op_position` of the seat** tells the pointer's place in desktop units during a drag: once it started and each time it changed, before the `op_delta` told with it. Outside a drag it is never told. Neither counts what the pointer does after the last button went up: the last place told is where the window was let go. It is the last event of its interface and the protocol stays at version 1, as in ADR 0312.

   **The place is where the pointer is, the way is what the hand did.** A screen that comes, goes, moves or changes its size can take the pointer along. That changes the place and not the way: `op_delta` counts only what the hand moved, in the whole units of the place, so the place less the way stays the same until a screen changes, also when the hand comes back to where it began. When this happens to the screen of a drag that was let go, before the window manager heard of it, Bach takes the place along with the screen as it does with the pointer.
2. **The window in hand is on the workspace in view where the pointer is.** When the pointer comes onto another lit screen, also one that lit just now or that gets a workspace only because another came free in the same round, the window goes to the workspace that is shown there once the screens and workspaces of that round are settled, takes the focus along and keeps its place under the hand. So it does when a key shows another workspace on that screen, or moves the window's workspace to another one: the window comes along with the next movement. A screen covered by a fullscreen window takes no window; the window stays with the screen it came from. A fullscreen window is not dragged, as before.
3. **While it is in hand a window follows the pointer exactly**, also over an edge or a bar, because the hand is on it and it can't get lost. With its dialogs it is above the windows of every screen, except a fullscreen one, so that it stays in sight where it reaches over an edge. Once it is let go, rule 2 of ADR 0231 brings a floating window back into reach.
4. **A dragged tile tiles again where it is dropped.** It leaves its tile once the pointer went 8 units in one direction. When it is let go it splits the tile under the pointer, on the half of it where the pointer is: left or right for a wide tile, above or below for a high one. The tiles count as they are seen, with their gaps, for their middle and for what is wide or high: in a gap and over a bar the nearest one is taken, a maximized tile is the one under the pointer wherever that is, and an empty workspace is filled. In the master layout it goes into the column before or after the window under the pointer, or takes the place of the big window when it is dropped on that; beside a window that is alone it goes to the pointer's side.
5. **A click changes nothing but the focus**, with either button. A window begins to move or to be resized when the hand moved the pointer by 1 unit, a tile or a maximized window by 8, whatever the screens do meanwhile. It begins from where it is seen at that moment. If it is not under the pointer there, because its screen went dark, its workspace went to another screen or another workspace came, it is taken from the place it had at the press when the pointer is there, or else in its middle. Only a window that stands as it stood at the press keeps its distance, because it can be taken by a menu that reaches out of it. A resize adds to the size and place that the window has on its own screen, also while that is dark or shows another workspace. A maximized window then keeps its size and is no longer maximized.
6. **What was floating stays floating**, where it is dropped, and a window pinned or floated by a key while it is in hand does too. Mod with the right button still makes a tile float and resizes it.
7. **What takes the window from the hand lets go of it first**: a key that moves, resizes or tiles it, sends it to another workspace or into a scratchpad or calls it from one, a wish of the person or of the app to have it fullscreen or maximized or no longer, and an app that takes its place (ADR 0314). What the key does counts from where the window was let go. So that this is where the hand had it, Bach tells the news of a drag before what came after it: before a binding's event when they still wait for a round, as it does with moves and clicks, and in a round after the screens and before the windows, with which an app's wishes come. This replaces what rule 4 of ADR 0312 says about the news of a drag; an app's request to be moved or resized keeps waiting. Only when the screens changed in the same moment and the window manager does not know yet, the place would mean nothing to it: then the key goes alone and counts from the place told last. A resize goes on when the window's workspace or its screen goes elsewhere.
8. **A drag that a lock ends is told as let go.** `op_release` comes once also when a lock ends the drag, after the place and the way that were not told yet, and when `op_start_pointer` came too late because the session was already locked. `bach-wm` then drops the window where the pointer was when the lock came.
9. **An end and a start in one round make a new drag.** Until now `op_start_pointer` was ignored while a drag ran, also after an `op_end` in the same round. The person can take a window again before `bach-wm` could tell Bach the end of the last drag; it then asks for both.

## Consequences

- Rule 6 of ADR 0231 no longer holds for tiles that are moved, and its rule 2 no longer while a window is in hand.
- A place that a rule remembers (`remember yes`, ADR 0276) is written when a floating window is let go, also on another screen.
- Mod with the right button no longer makes a tile float at the press, but once the pointer moved.
- `bach-wm` puts a window in hand by the place of the pointer alone, so it stays under the hand whatever the screens do. The way only says when a drag begins, and how much a resize adds.
- A `bach-wm` that is restarted in the middle of a drag finds the window floating (ADR 0238).
- The code of the drag moves out of `lib.rs` into `dragging.rs` of `bach-wm-model`.
- Tests: tiles and floating windows dragged to another screen and back, both halves, a click that moves nothing, both layouts, an empty, a held and a covered screen, drops in the gaps, a workspace changed or moved in the middle, a screen that comes, goes, moves or changes its size before, during and after the drag, a window clicked on the part that reaches over another screen or by its menu, a workspace moved away before the drag began, a window taken again before the end of the last drag was told, a hand that comes back to where it began, at every tenth of a unit, a window and its dialog on two screens, a window sent away, moved by a key, maximized, pinned, floated or closed in the hand, a click on a window in each state, a lock before and after the start of the drag, a pointer that moves on after the button went up, an app that wants the whole screen after a drop, a tile dropped on a maximized one, a binding in the middle of a round, and drags through Bach's real server onto both halves of a tile on another screen. The random test now also says where the pointer is. Eight planted bugs.

## In plain words

You can now take a window with Super and the left mouse button and carry it to another monitor. A tile goes back to being a tile: let go of it over another window, and the two share that window's place, with yours on the side where the mouse is. A window that floats keeps floating. If you just click with Super held, nothing moves. And if the screen locks while you hold a window, the window is let go instead of staying stuck to a hand that is no longer there.
