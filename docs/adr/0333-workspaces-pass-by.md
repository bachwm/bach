# 0333: Workspaces pass by when a screen changes to another

Status: Accepted, partly superseded by 0432 (workspaces pass one above the other)

## Context

ADR 0330 to 0332 let windows glide, open, fade and close. What is left of the fixed list in `docs/bach-wm-roadmap.md` is the change to another workspace. Until now the windows of the one vanish and those of the other are there. The swipe with three or four fingers that W4 plans moves workspaces the same way, only led by the hand, so the two should be one thing.

## Options considered

Who says that a workspace is changed:

- **The window manager asks for each slide**, naming both workspaces and the direction. It would have to be told apart from hiding and showing windows for other reasons, and every window manager could get it wrong. Rejected.
- **Bach sees it.** It knows which workspace each screen shows (ADR 0208) and which windows each holds (ADR 0210). Chosen.

What is drawn of the workspace that leaves:

- **A picture of the whole screen**, taken at the change. It would hold the wallpaper and the bars, which stand still, and films on it would freeze. Rejected.
- **Its windows, live**, as they stood. Bach holds their surfaces anyway, because hidden windows are not closed. Chosen.

What happens on a quick second change:

- **The first one ends at once** and the second starts. The picture jumps. Rejected.
- **The workspaces stay side by side in a row** and the view turns to the new one from where it is. Chosen.

## Decision

1. **A new kind** in the enum `animation`: `workspace` (5), with a pace of its own. A new render wish `set_workspace_style(style)` (opcode 16) says how: with `slide`, the start, the windows of both workspaces pass by side by side, one screen width apart; with `fade` the ones turn clear in their place while the others turn solid; a menu that is opened meanwhile is solid at once, because menus never turn clear with their window (ADR 0293). A style that does not exist is the error `invalid_animation`.
2. **Bach sees the change by itself**: in a round that is shown, another workspace of the same screen is active than before. The one with the higher number comes from the right, the one with the lower number from the left. Workspaces without a number, or with the same, go by the order in which they were made.
3. **Which windows pass**: those of the new workspace, and those of the old one that this change hid. A window that is shown before and after, such as a pinned one, stands still, and so does one that is on no workspace. The wallpaper, bars, launchers and notifications stand still too. What the old workspace had hidden before stays hidden.
4. **The windows that leave are live**, in the places and the order they last had, with border, shadow, glow and blur. Their menus are gone at once. A move or a new order that comes with the change or during it does not show on them. A window that its app takes away goes at once, and it does not come back on the way when the app opens it anew.
5. **A window that passes is drawn only on the screen of its workspace**, so nothing runs over the monitor beside it. With `slide` it is also cut where its workspace ends, and so are its border, shadow, glow, blur and menus: a workspace is a sheet as wide as the screen that moves with its windows, so a window that hangs over the edge of the screen is seen on the way as far as it was seen before, and nothing of it is left over when its sheet is out of sight.
6. **Only the picture passes.** The keyboard, the pointer, what bars are told and the places of the windows change at once, as with every motion. A window that leaves hears nothing.
7. **A row for each screen.** The workspaces that are in sight stand in a row, and the view moves over it. A change on the way starts from what is seen, with its speed when the pace is the same. A workspace that is still in the row keeps its spot, so going back halfway turns the view round. A new workspace with the number of one that is gone takes its spot, because a window manager may make a workspace anew each time. Only what the view touches stays in the row, so it never holds more than three workspaces after a change.
8. **The change is made at once** when `workspace` has no pace, when a window of either workspace covers the whole screen, when the old workspace went to another screen instead of making room (one that is taken off every screen does make room), when the screen was not lit before, and whenever windows jump by rule 7 of ADR 0330. Another style than the one on the way ends it too.
9. **Closing windows** (ADR 0332): on a screen that changes its workspace or is on the way there, the picture of a closed window ends at once and a new one is not begun. It would stand still among windows that pass.
10. **Screenshots**: while a window hidden from capture is still seen leaving, `bachctl screenshot` is refused, as while it is shown.
11. **`wm.kdl`** gets `workspace` in the `animations` block, with `style=slide|fade`. It is `off` unless the file says otherwise. With `motion reduced` workspaces fade.

## Consequences

- During a change the windows of two, for a moment three, workspaces are drawn. This is motion, so it is the first thing that gives way when the graphics card is late (ADR 0294).
- An app whose window leaves is asked for pictures until it is out of sight.
- W4's swipe can hold the view at a spot in the row and let it go with a speed. The wishes for that come with the swipe.
- Workspaces pass from side to side only. Up and down is not a style yet.

## In plain words

Until now the windows of a workspace vanished and those of the next one were there. If you ask for it in `wm.kdl`, they now pass by like two sheets side by side: a higher workspace comes from the right, a lower one from the left. The wallpaper and the bar stand still, and what you type goes to the new workspace at once. If you turn back halfway, the picture turns back too. With `style=fade` nothing travels, and one workspace fades into the other. It is off until you write it into the file, because your Hyprland setup has it off.
