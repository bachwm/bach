# 0234: The master layout in bach-wm

Status: Accepted; a tile that a direction key of rule 2 sends to the next screen enters on the side it came from (0374); a third layout stands beside these two (0431); the mouse moves the edge of rule 4 too (0589)

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) chose dwindle and master as the first two layouts. W1a built dwindle (ADR 0231). W1b adds master, the layout of dwm and xmonad: one big window and the rest beside it. The plan doc's W1b section (Dec 21) lays out the keys; i3 has no master layout, so its Mod+e, which flips the split in W1a, needs a new home.

## Decision

1. **Master.** The first tiled window of a workspace is the master and fills the left part of the screen, half of it unless resized; the others stand in one column on the right, with equal heights. One window alone fills the screen. Gaps and the edges each app is told work as in dwindle; each window of the column shows the same height between the gaps, and the inner gap shrinks when it would leave a window no room, so every window stays on the screen.
2. **Order.** Master and dwindle keep the same windows of a workspace in one order. In master a new tiled window, or one tiled again or sent from another workspace, goes to the bottom of the column, wherever the focus is. Moving a window with Mod+Shift and a direction swaps it with its neighbour there, as in dwindle.
3. **Swap with the master.** Mod+Shift+Enter swaps the focused window with the master; when the focused window is the master, with the first of the column. Focus stays on the window. It does nothing in dwindle, on a float or on a fullscreen window.
4. **Resize.** In master, resize mode's left and right move the master's edge by 40 units, between a tenth and nine tenths of the screen, kept in millionths so that repeated steps add up to whole steps; up and down do nothing. Mod+v flips the split in dwindle only.
5. **Each workspace has its layout.** It starts with the `layout` setting of `wm.kdl`, `dwindle` when left out, and keeps the one chosen by keys and its master's share while it exists. Changing the layout changes no window's order, so going back gives the same dwindle tree.
6. **Keys.** Mod+e is dwindle and Mod+s master for the focused workspace (in i3 these choose the split and stacking layouts), Mod+v flips the split (i3's split vertical), and Mod+Shift+Enter swaps with the master. This replaces "Mod+e flips the split" in ADR 0231 rule 6.
7. **wm.kdl** gets the setting `layout dwindle|master` and the actions `layout dwindle|master` and `swap-master` (ADR 0233).

## Consequences

- `crates/bach-wm-model/src/master.rs` computes the tiles; `dwindle.rs` shares its gap code. The tree of a workspace stays the one record of its windows' order.
- A layout chosen by keys is lost when bach-wm restarts; keeping it is W1c's "layout same after restart".

## In plain words

Press Mod+s and the workspace switches to "master": one big window on the left, the rest stacked on the right. Mod+Shift+Enter puts the window you are in into the big spot. Mod+e goes back to the old splitting layout, and Mod+v now flips a split. Each workspace remembers its own choice, and `layout master` in wm.kdl makes master the default.
