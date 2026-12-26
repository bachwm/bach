# 0353: A window to share is picked with the mouse

Status: Accepted

## Context

Since ADR 0352 a browser can share one window. `xdg-desktop-portal-wlr` lets the person pick a screen by pointing at it with `slurp`, and that works well. For windows it opens a text list, because `slurp` cannot know where the windows are. The portal can call another chooser instead: it writes one line for each screen or window to the program's input and takes the line that the program prints.

So something has to say where each window of that list stands. Only Bach knows.

## Decision

1. `bach-control` gets one more request, `windows`. It answers with the windows of the list of ADR 0352, topmost first, each with its identifier, its title, its app and the part of it that is on its screen, or `null` when it cannot be seen. A window that others cover completely, one alone or several together, cannot be seen either. At most 200 are told, so that the answer keeps its limit of 1 MiB. The request adds to `bach-control 1` and changes nothing in it; an older Bach refuses it with `unknown`.
2. `bachctl choose` is a chooser for the portal. It works with what `docs/interfaces.md` says and can be replaced by any other program.
   - An app such as OBS can ask for a screen or a window at once. Then a list with the two lines "A screen" and "A window" comes first. Otherwise a click on a window that fills its screen could share the whole screen.
   - For screens it starts `slurp` as the portal does by itself.
   - For windows it asks Bach where they stand and hands `slurp` their rectangles. The person clicks the window. The rectangles are asked for right before that and once more after the click. When they changed meanwhile, as when the person went to another workspace, the click counts for nothing and `slurp` starts anew, at most three times; after that the list opens.
   - Escape opens a text list when there are windows that the mouse cannot reach, such as those on another workspace, or a window of which every seen part lies in the rectangle of a smaller one, which `slurp` prefers. Escape there shares nothing. When the mouse can reach all of them, the first Escape already shares nothing. When no window can be seen, the list opens at once.
   - The list is shown by the first program it finds of `rofi`, `wofi`, `fuzzel`, `wmenu`, `bemenu` and `mew`.
   - It prints only a line that the portal gave it.
3. `share/xdg-desktop-portal-wlr/Bach` names that chooser. A package installs it as `/etc/xdg/xdg-desktop-portal-wlr/Bach`. The portal reads the file with the desktop's name before its general one, so other desktops keep theirs. `hands-on.sh --tty` writes the file into the person's settings folder with the path of the `bachctl` it built, and leaves a file alone that it did not write. When the person has a general `config` there, the script writes nothing, because the portal would then no longer read that one, and says which two lines to add.
4. `bachctl` gets a small reader of JSON of its own, with a limit on the depth, and no new dependency.
5. `bachctl doctor` (ADR 0420) knows this chooser. It says when `slurp` or a list program is missing for it, when the `bachctl` that the file names is not there, and how to get the chooser when the portal has none.

## Consequences

- Any program of the person that comes from no sandbox can read the titles of the windows over the control socket. It already can through the list of ADR 0352. The socket is not in a sandbox.
- Of two windows that overlap, `slurp` picks the smaller one where they do.
- The portal reads its settings when it starts, so the chooser is there from the next login on.

## In plain words

When you share a window, you now click it, the same way you click a screen. Bach tells the picking tool where each window is.

Some windows cannot be clicked, because they are on another workspace or behind another window. Press Escape, and a list with all windows opens. Press Escape again, and nothing is shared.
