# 0750: Windows do not swallow each other

Status: Accepted. Supersedes 0314, apart from its rule 1, and rule 9 of 0434. Ends what 0315 rule 2 and 0279 rule 7 say about swallowed windows.

## Context

ADR 0314 let an app take the tile of the terminal that started it and give the tile back at its end. It was off until a rule asked for it.

The feature is small to describe and large in the code. A window behind another one is a third place beside a workspace and a scratchpad, so each part of the window manager had to know it: dialogs, attention, fullscreen, the order of last use, the overview, what a bar is told, and the note that outlives a restart. With its tests it was about 1,400 lines. It could also be wrong in ways that cannot be repaired, because nothing tells for certain which window of a program started an app.

Bach keeps a small set of features and does each of them well. This one has a near replacement: a maximized app covers the terminal too, and a key brings it back.

## Decision

1. **Swallowing is gone**: the lines `swallow` and `swallowed` of a rule, the action `unswallow`, and `behind` in `bach-wm msg windows --json` and `msg watch`.
2. **A `wm.kdl` that still has one of them is refused like any file with an unknown word.** `bach-wm` names the line. There is no message of its own for it and nothing is read over in silence. During the alpha a name may go, and the changelog says what to edit (ADR 0709).
3. **A note from before is still read.** A terminal that stood behind an app when `bach-wm` was replaced gets a place like a new window.
4. **The event `process` of the protocol stays** (ADR 0314, rule 1). The overview and the widget for the bar use it to tell what runs in a terminal. `bach-wm` no longer reads who started that process.

## Consequences

- Each window is on a workspace, in a scratchpad or not placed yet.
- Whoever used the feature sees the app open beside the terminal again.

## In plain words

Bach could hide a terminal behind the film or picture that you opened from it. Few people turn such a thing on, and it touched nearly every part of the window manager. It is gone, and an app that you start in a terminal opens beside it, as it did unless you had asked for the other way.
