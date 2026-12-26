# 0208: The window manager shows its workspaces to bars

Status: Accepted

## Context

M7 step 7 gives the window manager the "workspaces" part of ADR 0190. In Bach the window manager decides what a workspace is and which windows it holds (`docs/bach-wm-roadmap.md`, W2); Bach does not keep workspaces of its own. But bars such as waybar list workspaces, and they learn them from the compositor through the Wayland protocol `ext-workspace-v1`, which `wayland-protocols` 0.32.13 carries and Smithay has no helper for. In that protocol a compositor tells each bar groups of workspaces, each group with the outputs it is on, and each workspace with a name, coordinates and a state (active, urgent, hidden).

A bar can also ask for a workspace to be activated, created, moved or removed. Those asks belong to the window manager, which must hear them in a round of its own; they are a separate step (ADR 0209).

## Decision

1. **The window manager makes workspaces** with `get_workspace` on `bach_wm_v1`, which gives a `bach_wm_workspace_v1`. It sets each one's name (at most 64 bytes), number (0 for none), screen (a `bach_wm_output_v1`, or none) and state (a sum of 1 active, 2 urgent, 4 hidden). At most 256 live at once.
2. **Each of those is a render wish**: it is refused outside a render round like any other, and reaches the bars, together with the windows, once that round is shown. A window manager dropped before then shows nothing of its round. Destroying a workspace may come at any time; the bars see it go once the next render round is shown.
3. **A broken rule drops the window manager** with a protocol error (ADR 0193): `too_many_workspaces` for the 257th, `invalid_workspace` for a longer name or a state that does not exist.
4. **Bars get one group for each lit screen on the desktop**, with every `wl_output` the bar bound for that screen, also one bound later; when another monitor takes the place, the group stays and leaves the old monitor's outputs. A workspace is in the group of its screen while that screen is lit; a workspace with no screen, or whose screen is held or gone, is in no group, and comes back into the group when the screen is lit again. Before a group is removed every workspace leaves it.
5. **The number is the workspace's coordinate** in its group, and every workspace of a group has one of its own, as `ext-workspace-v1` asks: of two with the same number the one made earlier keeps it, and each one left without a number, in the order they were made, gets the lowest number nobody in the group holds. A workspace in no group is told its own number, or none.
6. **Each bar is told only what changed, then `done`**; nothing when nothing changed. A group or workspace the bar destroyed is told nothing more and not made again for it. A bar that binds is told everything as it stands, then `done`, also when there is nothing.
7. **When the window manager goes, its workspaces go**: the bars see them removed. Safe mode has no workspaces.
8. **The bars cannot ask anything yet**: every group and workspace is told it can do nothing, and a bar's asks are ignored until ADR 0209.
9. **Sandboxed apps do not see the global** (ADR 0172): it tells which workspaces exist and, from ADR 0209 on, moves them.
10. **Also, from ADR 0207's review**: a lock forgets every press heard before it, not only the trusted tokens, so a token made after the unlock with the serial of a press before the lock is not trusted; the protocol's `activation` enum spells out both 10-second limits.

## Consequences

- `bach-model`: `workspaces.rs` (`Workspaces`: made, changed and removed as wishes, applied when a round is shown, cleared at a drop, and listed for the bars by lit screen), `Wish::Workspaces` as a render wish, `Why::Workspaces` and `Why::Workspace`. Planted bugs check each rule of the listing and the limits.
- `bach-core`: `protocol/bach-wm-v1.xml` (`get_workspace`, `bach_wm_workspace_v1`, two errors), `wayland/wm/workspaces.rs` (the window manager's side), `wayland/bars.rs` (the `ext_workspace_manager_v1` global and what each bar was told), followed when a round is shown, when the window manager goes, when the lit screens change and when a bar binds an output. The seat forgets its heard presses at a lock. Wire tests in `wayland/wm_workspaces.rs`, `wayland/locking.rs` and `wayland/sandboxes.rs`.
- The test window manager makes no workspaces yet; the VM test does not check them.
- Which windows a workspace holds stays the window manager's own business: it hides and shows them in its rounds.

## In plain words

A bar like waybar can now show the window manager's workspaces: their names, numbers, which screen they are on and which one is active. The window manager tells Bach about them in the same rounds as the windows, so the bar changes at the same moment as the screen does. Clicking a workspace in the bar does nothing yet; that comes next.
