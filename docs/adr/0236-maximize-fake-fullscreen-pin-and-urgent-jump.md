# 0236: Maximize, fake fullscreen, pin and the jump to an urgent window in bach-wm

Status: Accepted; 0246 adds to rule 3 which screen a pinned window belongs to; the screen of rule 1 is what the bars leave free of it (0254)

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) put floating, fullscreen, maximize, fake fullscreen and pin into v1 (topic 5) and an urgent jump into the extras of v1 (topic 16). W1a built floating and fullscreen (ADR 0231). Bach's protocol already has what the rest needs: `inform_maximized`, the app's `maximize_requested`, the fullscreen wish that leaves the size and spot to the window manager (ADR 0193, 0195), and `activation_requested` that says whether a token was trusted (ADR 0207). i3 has no default keys for these, so bach-wm picks free ones.

## Decision

1. **Maximize.** A maximized window covers its workspace's area inside the outer gap, with its border, above the other tiles of the workspace, which keep their spots underneath; floats stay above it. The app is told it is maximized, and unmaximized when it ends. One window per workspace is maximized: maximizing another, another tiled window becoming the focus there, by a key, a click, a move onto that workspace, tiling a floating window or the focus falling back to it when a window goes, opening a tiled window there, moving the window to another workspace or dragging it ends it. An app on a workspace that is not shown may ask to be maximized: it is, and the focus stays where it is. Focus moves from a maximized window by the spot of its tile. An app's maximize and unmaximize requests do the same as the key, also before the window is placed.
2. **Fake fullscreen.** The app is told it is fullscreen, so it hides its own bars, but the window keeps its tile or float, its size and its border. While it is on, the app's own fullscreen request changes nothing and its request to leave fullscreen ends fake fullscreen. Real fullscreen (Mod+f) ends it.
3. **Pin.** Only a floating window is pinned; pinning a tiled window floats it first, and tiling it again unpins it. A pinned window goes along to each workspace shown on its screen, at its spot, above the other floats and in the order the pinned windows had, without taking the focus from the windows there. A pinned window that is fullscreen leaves fullscreen when it goes along, so it never covers the window with the focus. It belongs to the workspace it is on at each moment, so every window stays on exactly one workspace.
4. **Urgent.** A window whose app asks to come up without a trusted token (ADR 0207) is urgent until it is focused, and bars see its workspace as urgent; the window with the focus never becomes urgent, so it never holds the jump. Jumping to urgent goes to the urgent window that asked last, showing its workspace and ending a fullscreen that covers it, as a trusted activation does; with none urgent it does nothing.
5. **Keys.** Mod+m maximize, Mod+Shift+f fake fullscreen, Mod+Shift+s pin (i3 calls it sticky), Mod+u jump to urgent. `wm.kdl` gets the actions `maximize`, `fake-fullscreen`, `pin` and `focus-urgent`, with no value (ADR 0233).

## Consequences

- `Manage` carries `maximized` beside `fullscreen`; `Wm::broken` checks one maximized window per workspace and that every pinned window floats; the random test sends maximize requests too, and checks after each round that no maximized window covers the tile with the focus.
- A window rule that starts a window fake fullscreen or pinned comes with window rules in W3.
- None of these states survives a restart of bach-wm yet; that is W1c-2.

## In plain words

Four new tricks for windows. Mod+m makes a window fill the screen inside the gaps while the others wait underneath; touch another window and it goes back. Mod+Shift+f tells a browser or video player it is fullscreen so it hides its bars, but leaves it in its spot. Mod+Shift+s pins a floating window, so it stays on screen when you switch workspaces, like a video in a corner. Mod+u jumps to the window that wants your attention.
