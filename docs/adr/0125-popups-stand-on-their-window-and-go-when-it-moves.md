# 0125: Popups stand on their window and go when it moves

Status: Accepted; since 0250 the room of rule 3 keeps clear of the bars, unless the window covers its screen; since 0253 a popup can also stand on a panel

## Context

A popup is a small surface an app opens on top of one of its windows for a moment: a menu, a tooltip, the list of a drop-down box. The window protocol (xdg-shell) lets a popup open on a window or on another popup (a submenu), and lets the app say where it wants the popup with a set of rules: beside which rectangle of its parent, on which side, and what to do when it would not fit (slide, flip to the other side, shrink). Bach works out the place from those rules and from the room there is, and tells the app. Bach may also dismiss a popup at any time; the app is told `popup_done` and takes it away.

ADR 0124 wrote where windows stand as pure rules in `bach-model`. Popups belong to the same rules, because what happens to a window decides what happens to its popups.

## Options considered

- **Work the app's placement rules out in `bach-model`.** Smithay already does this arithmetic (`PositionerState::get_unconstrained_geometry`), and it is tested there. A second copy in the model would have to be kept equal to it.
- **Leave popups to `bach-core` altogether.** Then the rules about which popup goes when, and what is drawn above what, would sit beside Wayland code and could not be tested by the thousand.
- **The model keeps the tree and the fate of popups; Smithay does the arithmetic of one placement.** The model tells the room a popup must stay in, Smithay fits the app's rules into that room, and the model is told the result. Chosen.

## Decision

1. **`Windows` keeps the popups** (`crates/bach-model/src/windows.rs`), at most 4,096 of them, in the order they opened. A popup stands on a window or on another popup, and so belongs to exactly one window.
2. **A popup needs a window that is drawn.** A popup on a window that has no picture yet, or that waits because no screen is lit, is refused, and the caller dismisses it at once. Nobody could see it, and there is no screen to fit it to.
3. **The room for a popup is the screen its window stands on.** `Windows::within` tells that rectangle from the corner of the popup's parent, which is the form Smithay's arithmetic takes. Where the popup ends up inside its parent is told to the model as a rectangle from the parent's corner. The model does not check that it lies within the room: the app's rules may forbid every adjustment, and the protocol then lets the popup hang over.
4. **A popup is drawn right above its window,** after the popups that opened before it on the same window, and below the next window. A window that is raised takes its popups along.
5. **A popup that is put elsewhere takes the popups on it along** by the same distance (the app can ask for a popup to be placed anew, for example when its content changed). The model keeps where a popup stands in numbers wide enough for the longest chain of popups at the farthest places an app can name, and cuts a place to what the protocol's numbers hold only when it tells it. So a submenu that is 20 to the right of its menu is 20 to the right of it again when the menu comes back from far out of reach.
6. **A popup that closes takes the popups on it with it.** The answer names them, so that the caller can tell their app. The protocol wants an app to close the topmost popup first; an app that does not is the caller's matter (a protocol error), and the model stays whole either way.
7. **When a window moves or goes, its popups are dismissed.** That is: the window closes, its picture is taken away, it moves to another screen, it is put back in the middle because it hung over an edge, or every screen goes. Their places were worked out for the spot the window had. A window that only moves together with its screen, when the screens are arranged anew, keeps its popups; they move with it.
8. **Every answer of the rules now carries two lists** (`Told`): the apps to be asked for a size, and the popups that were dismissed.
9. **Left for later:** a popup that takes the keyboard and the mouse while it is open, and is dismissed by a click elsewhere (a "grab"), is M6's, with the input. A popup is not placed anew by Bach when its screen changes size under a window that stays; it keeps its place until the app or the user closes it.

## Consequences

- A menu that is open when its monitor is unplugged for good closes. The app is told, and can open it again on the new screen.
- The cost of an event stays a walk over the windows and the popups, at most 4,096 each.
- `Windows::broken` also checks the popups: each stands on something that opened before it, of the same window, and that window is drawn.
- CLAUDE.md's sentence on `bach-model` now tells about ADR 0124 and this one.
- Tests, in `crates/bach-model/src/windows/tests.rs`:
  - Six cases: the order of drawing and the room told, for a popup on a window and on a popup; a popup put elsewhere; a popup that closes with others on it; each way a window moves or goes, and each way it stays; everything that is refused, the 4,096th popup and the largest numbers; popups put far out of reach and back, which must keep their distances.
  - The random test now also opens popups on windows and on popups, puts them elsewhere and closes them, between the same window and screen events as before. After every step it checks, in plain sentences written apart from the code: a popup is there exactly when its window stands where it stood and nothing below the popup went, the dismissed list names exactly the others, each popup is drawn above what it stands on and below the next window, and where a popup is drawn is its parent's place plus what was told.
  - 23 more planted bugs each fail a test; three of ADR 0124's were re-worded for the changed lines.
- Not checked: nothing in `bach-core` calls these rules yet. That Smithay's arithmetic takes the room in exactly this form was read in its source, not run; step 4 runs it.

## In plain words

A popup is a menu or a tooltip: a small picture an app puts on top of its window for a moment. This PR adds popups to Bach's window rules.

For example, you click "File" in an editor and the menu opens, then "Recent" opens a submenu beside it. Bach draws both right above the editor's window, and tells the app how much room the screen leaves so that the menu flips to the other side when it would hang over the edge. If the editor's window has to move, because its monitor was unplugged, both menus close, and the app is told so.

Bach does not work out the flipping itself. The library it uses already does that; Bach's rules say how much room there is and what happens to the menus afterwards.

Not yet: closing a menu by clicking somewhere else. That needs the mouse, in M6.
