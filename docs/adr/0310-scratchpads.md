# 0310: Scratchpads

Status: Accepted

## Context

The design of `bach-wm` (Dec 17 to 20, 2026, topic 16) put i3's scratchpad and scratchpads with names into v1. A scratchpad holds windows that are open but out of sight, such as a music player or a terminal for quick notes, and a key brings one over whatever the person is doing. Until now every window that `bach-wm` has placed is on exactly one workspace, and many rules count on that: a workspace vanishes when it is empty, goes home with its monitor, and is told to bars.

## Options considered

- **A hidden workspace for each scratchpad**, as i3 and Hyprland do. Its number or name would have to be kept from bars, from `msg workspaces`, from homes and ties, and from the walk through monitors that come and go, in each of those places. One that is forgotten shows a workspace that does not exist for the person. Rejected.
- **Windows on no workspace at all.** A window in a scratchpad and out of sight is not placed, so everything that looks at workspaces passes over it by itself. Chosen.
- For names: **a second kind of thing for a scratchpad with a name**, or **one kind, where the one without a name is only the one whose name is empty**. Chosen: one kind.

## Decision

1. **Two actions.** `send-to-scratchpad` puts the window with the focus out of sight. `scratchpad` calls one back. Both take the name of a scratchpad or nothing; the scratchpad without a name is one of its own and does not hold the windows of the others. A name is written like that of a mode. A name that nothing was sent to is no mistake, and calling it does nothing.
2. **Keys.** Mod+Shift+minus and Mod+minus, as in i3, for the scratchpad without a name.
3. **What a call does**, in this order:
   - The window with the focus belongs to that scratchpad: it goes out of sight.
   - Another of its windows is on a workspace: it comes to the workspace in view, if it is not there, and gets the focus.
   - Else the window that has been out of sight the longest comes over the workspace in view, so pressing the key again and again walks through them all.
   - A fullscreen window there leaves fullscreen, as when the person jumps to an urgent window (ADR 0236).
4. **It floats.** A window that was a tile stands in the middle of the free area of the screen, half as wide and three quarters as high, as far as the app allows. A floating window comes back at its size, as far from the screen's corner as it was, kept in reach on a smaller screen.
5. **It leaves everything else behind**: fullscreen, maximized and pinned end when it goes out of sight. The app is told so at once. An app that asks for one of them meanwhile changes nothing.
6. **It belongs to the scratchpad until it is tiled**, by the key that ends floating, or sent to another. On its way between workspaces it stays a member.
7. **An app that asks to come up** (ADR 0207) with a trusted token is called back. Without one it is urgent, and the jump to the urgent window calls it back.
8. **A dialog does not go with its window**, as it does not between workspaces.
9. **Bach is told** that the window is hidden and on no workspace. When `bach-wm` goes, safe mode keeps it hidden and Super+Tab brings it up, as every hidden window (ADR 0194). The note (ADR 0238) keeps `pad WINDOW NAME` for each member and `stowed WINDOW X Y WIDTH HEIGHT` for each one out of sight, in the order they are called.
10. **`bach-wm msg windows`** tells them after those on workspaces, each scratchpad under its name. In JSON `workspace` is `null` for one out of sight, and the new name `scratchpad` holds the scratchpad of each member, `""` for the one without a name, else `null`.

## Consequences

- A script that takes `workspace` for a number in every window has to pass over `null`, which ADR 0273 rule 4 allows for.
- `Wm::broken` checks that a window is either out of sight in one scratchpad or placed, never both, and that a member floats. The random test presses the keys among all others and compares who is out of sight after a restart.
- A rule that puts a new window into a scratchpad, and a program that starts when its scratchpad is empty, come next.

## In plain words

Mod+Shift+minus puts the window you are in away. It is still running, but it is on no workspace and takes no room. Mod+minus brings it back, floating in the middle of whatever you are looking at, and pressing it again puts it away. With several windows in there you get them one after the other. You can have more such places with names, for example one for music, each with its own key. Make the window an ordinary tile and it is out of the scratchpad for good.
