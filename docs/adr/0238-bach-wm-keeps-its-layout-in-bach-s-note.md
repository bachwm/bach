# 0238: bach-wm keeps its layout in Bach's note

Status: Accepted; 0589 writes the share of a split in millionths, 0275 adds the word `at-startup` to the lines of rule 1 and a first note of one line to rule 2, 0246 adds lines to the note of rule 1 and replaces what rule 3 says about a workspace whose screen is not there

## Context

ADR 0237 gave every window a number that stays while Bach runs and gave the window manager a note of up to 64 KiB that Bach hands to the next one. The design of `bach-wm` (Dec 17 to 20, 2026) asked that a restart of bach-wm, after a crash, `bachctl wm restart` or the restart key, bring back the same workspaces, the same windows on them and the same splits. This decides what bach-wm writes, when, and how it reads it back.

## Decision

1. **What is written.** A short text, first line `bach-wm note 1`, then one line for each thing, where SCREEN is a screen's spot on the desktop followed by its monitor's identity, if Bach tells one (ADR 0206): `focus SCREEN`, `output WORKSPACE SCREEN` for what each screen shows, and for each workspace `workspace NUMBER LAYOUT SHARE SCREEN`, its dwindle tree as `tree NUMBER ...` in prefix form (`s RATIO FLIPPED FIRST SECOND`, a window as its number), `float NUMBER WINDOW X Y WIDTH HEIGHT` for each floating window in stacking order, with its spot relative to its screen, and `history NUMBER WINDOWS...` for the focus order; then `window NUMBER FLAGS` for windows that are maximized, fake fullscreen, fullscreen, pinned or floated by hand. A screen is found again by its identity and spot together, else by its identity when one screen alone has it, else by its spot for a screen with no identity, such as Bach's nested window; so two monitors of one model, or a screen with no name, keep their workspaces.
2. **When.** After each render round, bach-wm writes the note again only when it changed, in parts of at most 4,000 bytes, then keeps it. A note longer than 64 KiB is not written, and the last one kept stands.
3. **Reading it back.** bach-wm reads the note when it is told, before its first round, and uses it once, in that first round, for the windows Bach tells it then. A window the note names goes back to its workspace, tile, float spot and states; a split that names windows that are gone closes up around them; a window the note does not name is placed as a new one; a workspace whose screen is not there goes to the first screen; at most one window per workspace is maximized or fullscreen. What an app asks during the restart, to be fullscreen, maximized or brought up, wins over the note: a request to leave a state is applied as the note is read, and a request to enter one is handled after the note, as if it came then, so it takes the state and the focus from the window that held them. A note with another first line, or longer than 64 KiB, is ignored, and so is any line bach-wm cannot read: a tree that cannot be read claims none of its windows, and a window named twice in a focus order counts where it was named last.
4. **The same build.** `bach-wm-v1` is Bach's own protocol and has no versions yet: a window manager must be built from the same tree as the Bach it runs under. Versions with `since` start when the protocol is published.

## Consequences

- `bach-wm-model` gets `note.rs` and `Wm::note`, `Wm::note_read` and `Wm::window_identified`; `Dwindle` can be written and read. The random test restarts the model from its note after every run and checks that each window is back on its workspace, floating or tiled as before, maximized and pinned as before, and that every tile has the same spot.
- What is not in the note starts fresh after a restart: the mode, urgent marks and a drag.
- After a restart of Bach itself, every window has a new number, so bach-wm starts fresh, as it must.

## In plain words

bach-wm now writes down where everything is: which window is on which workspace, how the screen is split, where the floating windows sit, which window is maximized or pinned. Bach holds that note, and when bach-wm restarts, after a crash or when you restart it, it reads the note and puts every window back where it was. Windows opened in the meantime are placed as new ones.
