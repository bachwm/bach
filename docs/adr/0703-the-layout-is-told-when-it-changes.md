# 0703: The layout is told when it changes

Status: Accepted

## Context

A key changes the layout of a workspace. With one window, or with two in the usual places, dwindle, master and scrolling look the same, so nobody sees which one is on. The label of a card in the overview says the layout only where the workspace has no name of its own (ADR 0442).

## Options considered

- **Who shows it.** A notification needs a program that shows notifications, comes in its look and stays in its list. A module of the bar needs a bar. Rejected. `bach-wm` draws a small panel itself, as it does the field of the overview (ADR 0443): chosen.
- **How it goes away.** Bach does not fade panels, so a toast that fades is drawn again for each step. Rejected: it ends at once.

## Decision

1. **The toast.** After a key for a layout a panel says which one the workspace now has, with a small drawing of it and its name. It also comes when the workspace had that layout before, because the key was a question then. It stands on the screen with the focus, over every window, and takes no room, no key and no click. Another key while it stands changes it and begins its time again, and when the focus is on another screen by then, it goes there.
2. **`layout-toast`** takes `off`, or any of `show=both|picture|name`, `all=yes|no` for a row of all three with the new one marked, `at=bottom-left|bottom|bottom-right|center`, and `ms=200` to `10000`. Bach begins with `show=both all=no at=bottom-left ms=1200`.
3. **The overview.** The label of a card shows the drawing and the name of the layout after the name of the workspace. `overview-layouts` takes `both`, which is what Bach begins with, `picture`, `name` or `off`. With `off` a workspace without a name is still called by its layout, as before. The empty card at the end shows none.
4. **No toast in the overview,** also with `overview-layouts off`: the cards themselves change there. One that stands goes when the overview opens.
5. **One module for our panels.** The field and the toast share the code that opens a panel, follows its scale and shows a picture on it.

## Consequences

- `bach-wm msg settings` has two new keys, `overview_layouts` and `layout_toast`.
- A layout that is set with `bach-wm msg` is told as well.
- If Bach has no `wlr-layer-shell`, there is no toast, and the layouts change as before.

## In plain words

You press the key for another layout, and for a second a small sign at the bottom left says "Master", with a tiny drawing of how the windows now stand. In the overview the same drawing stands beside the name of each workspace. Two lines in `wm.kdl` say whether you want the drawing, the word, both or nothing.
