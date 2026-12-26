# 0435: A window in the middle of the strip, and one as wide as the screen

Status: Accepted

## Context

In the scrolling layout (ADR 0431) the view never goes past the ends of the strip. So a single window stands at the left edge with an empty half beside it, and the first and the last column of a long strip always stand at an edge. The first day with the layout showed that two things are missing: a window that takes the middle of the screen, and a width that fills the screen.

`next-width` ended at two thirds. More was possible only in resize mode, 40 units at a time.

## Options considered

- **Always centre the column with the focus.** Then the first and the last are centred too, with no key. But the whole strip moves at each step, also when the next column is already in view. ADR 0431 rejected it for that. The two rules below answer it.
- **A setting for it.** Can come later if the key is not enough.
- **Maximize in place of a full width.** A maximized window covers the strip, and swipes do nothing while it does. A wide column keeps its place in the row, with the gaps, and the next one is a key or a swipe away. Both stay.

## Decision

1. **A strip that is shorter than the free area stands in the middle of it.** So does a single window. When another window opens, the others move aside. This changes rule 4 of ADR 0431 for a short strip: the column with the focus moves when the strip gets longer or shorter.
2. **Mod+Ctrl+w (`center-window`) puts the column with the focus into the middle**, also when that shows an empty part beside the first or the last one. Pressed again, it lets go, and the view moves as far as it needs, as in rule 3 of ADR 0431.
3. **It stays in the middle until another column gets the focus** by a key, a click or a new window, or until a swipe moves the strip. Until then it stays there when its width, its place in the strip or its neighbours change. The mouse alone still moves nothing (rule 5 of ADR 0431): a column that gets the focus as the pointer moves onto it leaves the strip where it is.
4. **A swipe starts from where the strip stands**, also with an empty part in view. Further into the empty part the strip gives a sixth of the way, as past its ends. It rests as before, at the edge of a column within the strip, and a short strip goes back to the middle.
5. **The whole width of the free area is the fourth preset.** Mod+Shift+w goes on from a third to a half, two thirds and the whole. No piece of the neighbours is seen beside such a column: the gap next to it is at least as wide as the one between the free area and the edge of the screen.
6. **`center-window` does nothing** for a floating, fullscreen or maximized window and in the other layouts.
7. **A restart finds it again.** The note has a line `middle WORKSPACE WINDOW`.
8. **The map in the bar shows the empty part**, so the frame stands around what is on the screen. It does so from a sixth of the screen on. A smaller part, as when a swipe pulls the strip past its end, leaves the map as long as it is, so that the bar does not twitch under a swipe.

## Consequences

- The rules are in `crates/bach-wm-model/src/strip.rs` (`Eye::middle`, `Strip::ends`), and the random test runs the new key like all others.
- `bach-wm msg center-window` does the same as the key.
- This changes rules 2, 3 and 4 of ADR 0431, rule 4 of ADR 0432 and rule 4 of ADR 0434.

## In plain words

One window alone now stands in the middle of the screen, and so does a short row. In a long row, press Mod+Ctrl+w and the window you type in comes to the middle, even when it is the first or the last. Press it again, go to another window or swipe, and the row moves as it always did. Mod+Shift+w has one more step: a window as wide as the screen, with its neighbours one key away.
