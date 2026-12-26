# 0209: Bars ask the window manager about workspaces

Status: Accepted

## Context

ADR 0208 shows the window manager's workspaces to bars through `ext-workspace-v1`, but a bar could not ask anything. In that protocol a bar may ask for a workspace to be activated, deactivated, removed or moved to another group, and for a new workspace in a group. It sends its asks and then `commit`, and the compositor takes everything before the commit together. Each group and workspace tells the bar which asks it takes (its capabilities); the compositor ignores the others.

In Bach the window manager owns the workspaces, so the asks are its to answer. Like every other thing it hears, they must come at the start of a manage round, never during an open round (ADR 0192, 0203).

## Decision

1. **The window manager says what bars may ask.** `set_abilities` on a workspace gives a sum of 1 activate, 2 deactivate, 4 remove and 8 assign to another screen; `offer_new_workspaces` on `bach_wm_v1` says whether bars may ask for a new workspace on a screen. Both are render wishes and reach the bars with the round, as their capabilities. Nothing is offered at the start. A bit or value that does not exist is `invalid_workspace`.
2. **A bar's asks wait for its commit.** Each bar holds at most 256 asks until it commits; more are ignored, and so is an ask for a new workspace whose name is over 64 bytes.
3. **At the commit Bach keeps only the asks the window manager offers**, judged by what is shown at that moment: an ask of a workspace that does not offer it, an ask for a new workspace while none are offered, or a name over 64 bytes is ignored. At most 256 asks wait for the window manager; more are ignored.
4. **Kept asks start a manage round** when none is open, and are told at the start of the next manage round, in the order the bars asked, before `manage_start`: `activate_requested`, `deactivate_requested`, `remove_requested` and `assign_requested` with the screen's `bach_wm_output_v1` on the workspace, and `workspace_requested` with the name on the output of the screen the bar asked on. An ask of a workspace the window manager has destroyed since is dropped.
5. **The window manager decides.** Bach changes nothing itself: what the bar then sees is what the window manager does in its rounds.
6. **When the window manager goes, every ask goes with it**: those waiting for it and those bars hold before their commit, so no ask reaches the next window manager. An ask that names a screen, to move a workspace there or make one on it, is dropped when that screen is no longer lit, whether a bar still holds it or it waits for the window manager, also while the screen is held through a blip; a bar's other asks about a group or workspace that is gone are ignored, as the protocol says.

## Consequences

- `bach-model`: `workspaces.rs` gains each workspace's `Abilities`, whether new workspaces are offered, and the bounded queue of the bars' asks (`Asked`), which is cleared at a drop.
- `bach-core`: `protocol/bach-wm-v1.xml` (`offer_new_workspaces`, `set_abilities`, the four workspace events and the output event `workspace_requested`), `wayland/wm/workspaces.rs` (abilities, the offer, telling the asks), `wayland/bars.rs` (capabilities, the asks each bar holds, the commit). Wire tests in `wayland/wm_workspaces.rs`.
- The test window manager still makes no workspaces; the VM test does not check them.

## In plain words

Clicking a workspace in a bar now works: the bar's click goes to the window manager, which switches to it. The window manager first says which clicks it takes, for example switching but not removing, and the bar only offers those. Bach passes the clicks on at the start of the window manager's next round, like keys and mouse clicks.
