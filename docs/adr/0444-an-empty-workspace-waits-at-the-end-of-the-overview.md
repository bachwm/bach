# 0444: An empty workspace waits at the end of the overview

Status: Accepted

## Context

In the mockup of the overview each monitor's column of workspaces ends with an empty card, "New workspace". It is where one goes for a fresh start, and where a window can be dropped to have a workspace of its own (ADR 0445). In `bach-wm` a workspace exists only while it is in view or holds a window (ADR 0230), and Bach draws a card only for a workspace that the window manager told it of (ADR 0439).

## Options considered

- **Make the workspace for real when the overview opens.** Then it would be in `bach-wm msg workspaces`, in the note, in the file of homes and in every bar for as long as the overview is open, and would have to be taken out again without a trace. Rejected.
- **Bach draws an empty card by itself.** Bach knows no numbers and no rules about which workspace belongs where. Rejected.
- **`bach-wm` works out which number comes next each time it is asked, keeps it nowhere, and tells Bach of it as a hidden workspace.** Chosen.

## Decision

1. **When.** While an overview is seen, each lit monitor whose last workspace holds a window gets one more card. A monitor whose last workspace is empty has its empty card already.
2. **Which number.** The first one after the last of that monitor that no workspace has, that the settings tie to no other monitor (ADR 0247) and that no other monitor offers.
3. **What it is.** It is a card like the others: a click, the arrows, Enter and three fingers go there. Only then does it become a workspace, on that monitor. Its frame is grey, and white when it is in view.
4. **Bars do not see it.** Bach is told of it in the state "hidden", which `ext-workspace-v1` has for this. No program is told of it in any other way.
5. **When the overview closes**, Bach is told that the workspace is gone only a second later, so that its card does not vanish in the middle of the closing motion. `bach-wm` wakes itself for that, since nobody may touch anything after closing the overview (`later.rs`).

## Consequences

- A person sees one card more on each monitor, so a column of three fits where one of two did.
- A bar that shows hidden workspaces shows this one while the overview is open. Waybar shows them only when it is asked to.

## In plain words

At the end of a notepad there is always one blank page. You do not have to ask for it, and it is not counted until you write on it. As soon as you do, there is a new blank page behind it.
