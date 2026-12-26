# 0431: A scrolling layout for a workspace

Status: Accepted; rules 2, 3 and 4 changed by 0435

## Context

Dwindle and master (ADR 0231, 0234) share out the screen, so each new window makes the others smaller. On a small screen, such as a laptop's, three or four windows leave none of them wide enough to work in. Other window managers have a scrolling one (niri, mango, PaperWM). After a mockup it comes as a third layout that each workspace can choose, not as a replacement.

ADR 0430 gave Bach what this needs: a window can be kept on one screen, wherever it stands.

## Options considered

- **A scrolling window manager, as niri is.** All workspaces scroll, and dwindle and master go. That gives up what works well on a big screen. Rejected.
- **Scrolling as one more layout of a workspace.** It uses the one list of windows that dwindle and master share. Chosen.
- **For the place of the view: always centre the window with the focus**, or **move only as far as needed**. Centring moves everything at each step, also when the next window is already in view. Chosen: only as far as needed, with a piece of the next window left to see.

## Decision

1. **One strip.** The windows of the workspace stand side by side as columns, each as high as the free area. The strip can be wider than the screen, which shows a part of it. The windows keep the order they have in dwindle and master, so changing the layout and back changes nothing.
2. **Widths.** Each window has its own width, half of the screen at first, so two fill it exactly. It is a share of the screen, so a window keeps it on another monitor. Mod+Shift+w (`next-width`) goes on to the next of a third, a half and two thirds. Resize mode's left and right change it by 40 units, between a tenth and the whole of the screen. The other columns keep theirs. A window keeps its width while it is open, also in another layout and on another workspace.
3. **The view follows the focus.** When a key or a click gives a column the focus, the strip moves only as far as needed to show it whole, with 70 units of the column beside it when there is one and room for it. The view never goes past the ends of the strip.
4. **The view stands on the column with the focus.** When a column left of it opens, closes or changes its width, the column with the focus stays where it is on the screen.
5. **The mouse alone never moves the strip.** With focus following the mouse, a column of which only a piece is seen gets the focus as the pointer moves onto it, but the strip rests. Otherwise the windows would run away under the hand. A click, a key that changes the column or a key that moves the focus brings it into view.
6. **Left and right walk along the strip**, to columns out of view too. Only at its end do they go on to the next monitor. Moving a window with Mod+Shift and a direction does the same. Up and down go only to another monitor. Coming to a strip from another monitor gives the focus to the column that had it last. A window moved there stands at the end it came in by (ADR 0374).
7. **A new window opens right of the one with the focus.** A window dropped with the mouse goes before or after the column under the pointer.
8. **Fullscreen, maximized and floating windows** are as in the other layouts. The keys that split and swap (Mod+v, Mod+Shift+Enter) do nothing in a strip.
9. **Each column is kept on its screen** (`keep_on_output`, ADR 0430), so the strip never reaches the monitor beside. A window that leaves the strip is let go.
10. **Keys and settings.** Mod+w chooses the layout for the workspace (in i3 it is the tabbed layout). `wm.kdl` takes `scrolling` wherever it takes `dwindle` and `master`, and the action `next-width`. A `workspaces` line can give its workspaces a layout to start with, alone or beside a monitor: `workspaces 17 18 monitor="laptop" layout=scrolling`. A number stands in one such line at most. A layout chosen by key counts before the line, and the line before `layout`.
11. **A restart changes nothing.** The note keeps each window's width and where the view of each strip stands.

## Consequences

- `crates/bach-wm-model/src/strip.rs` holds the rules. The random test of the model runs the layout beside the other two.
- `bach-wm msg windows` can tell a place beyond the edges of the screen. `bach-wm msg settings --json` gets a list `layouts`.
- Swipes stay as they are for now. Three fingers up and down for the workspaces and sideways for the strip come next, then a small map of the strip for the bar.
- One window for each column. Columns with several windows, as in niri, can come later if they are missed.

## In plain words

Press Mod+w and the windows of this workspace stand in one long row, each at a comfortable width. The screen is a window onto that row. Go left and right with the usual keys and the row slides just far enough to show where you are, with a piece of the neighbour at the edge, so you see that there is more. Opening another window makes the row longer and no window smaller. Mod+Shift+w makes a window wider, narrower and back. Mod+e and Mod+s bring the other two layouts back. In `wm.kdl` you can say which workspaces start this way, for example those on the laptop's own screen.
