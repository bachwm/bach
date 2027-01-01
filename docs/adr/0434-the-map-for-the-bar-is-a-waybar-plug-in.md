# 0434: The map for the bar is a plug-in for waybar

Status: Accepted; rule 4 changed by 0435, rule 9 superseded by 0750

## Context

A strip can be longer than the screen (ADR 0431), so a part of it is out of sight. In the mockup a small map in the bar shows the whole strip: one tile for each window, a frame around what the screen shows, and the window with the keyboard in the colours of its border. That map is as useful for dwindle and master.

The bar is waybar, and a bar of Bach's own is not wanted. Waybar's modules for scripts show text. A text can't show tiles of different widths, two windows above each other or a frame that slides.

## Options considered

- **A script that prints characters**, one block for each window. It works in every bar, but it is not the map of the mockup. Rejected.
- **A script that writes a picture file and has waybar load it again** (`image` module). Each step of a movement would be a file and a signal, and a click could not tell where it was. Rejected.
- **A window of its own over the bar**, through `wlr-layer-shell`. It works with every bar, but the bar would not know about it: its room, its place and its colours would have to be set twice, and it would float over whatever stands there. Rejected.
- **Drawn by Bach itself.** The compositor would then know about bars and layouts. Rejected.
- **A plug-in for waybar through its C interface** (`cffi`, since waybar 0.10). It draws what it likes at its place in the bar, takes the bar's colours and hears clicks. Chosen.

## Decision

1. **The new crate `bach-map` builds `libbach_map.so`,** which waybar loads for a module named `cffi/bach-map` with the path of the file as `module_path`. One more setting, `max-width`, limits the map's width, 420 units unless given.
2. **It uses only what `bach-wm msg` offers every program.** `bach-wm msg watch windows workspaces monitors` tells where the windows are (ADR 0274), and `bach-wm msg --json settings` the colours of the focused border, asked once for each start of that watch. A click with the left button runs `bach-wm msg focus-window` (ADR 0433), one at a time. Under another window manager there is no answer, and the place in the bar stays empty.
3. **Each bar shows the workspace of its own monitor.** Waybar does not tell a plug-in the name of the monitor. The plug-in asks GTK where the bar's monitor stands and takes the one of `bach-wm` whose corner is nearest. For up to two seconds after the monitors changed it looks again, because GTK and `bach-wm` do not hear of it at the same moment.
4. **The look.** The screen is 108 units wide on the map, and a longer strip makes the map longer, until it reaches the limit and gets smaller instead. Plain windows are the bar's text colour, mostly clear, floating ones more solid and with a small gap around them, and one that asks for attention is orange. Which one lies over which is what `bach-wm` says: `bach-wm msg --json windows` and `bach-wm msg watch` now tell each window that is in view its place in the stack, `stack`, counted from the lowest. Tiles and the frame glide to their new places, and a click goes to the tile that is seen under the pointer, also on the way. When the workspace changes, the old map leaves up or down and the new one follows, as on the screen (ADR 0432). Nothing is drawn while nothing changes.
5. **GTK is looked up in waybar's own process** and not linked. Building Bach needs no GTK, and the plug-in can't bring a second one into the bar. When one of the functions is missing, for example in a waybar built on another GTK, the plug-in declines and waybar goes on without it.
6. **`unsafe` stands only in `ffi.rs`,** which speaks the C interface of waybar, GTK and cairo. The shapes are drawn by `tiny-skia` into memory of the plug-in's own, and cairo gets a finished picture. What `bach-wm` tells is read by `serde_json`, which the workspace already uses.
7. **It never holds up the bar.** Reading happens in a thread of the plug-in. When `bach-wm` ends, the map goes, and the plug-in asks again every two seconds. When waybar takes the plug-in out, the thread is woken and ends, whatever `bach-wm msg` does at that moment. The command of a click has five seconds. What either had started is ended with them, also when `bach-wm` in the `PATH` is a script that starts the real one.
8. **`focus-window` leaves a window on a held monitor alone** while another monitor is lit, an addition to rule 2 of ADR 0433. For the grace period after a monitor is unplugged its windows are still listed, and the keyboard would go where nobody sees it. The map shows no held monitor, but other programs may ask. Alt+Tab passes such windows over in the same way (ADR 0313).
9. **The number of a terminal whose place its app has taken (ADR 0314) leads to that app,** as the trusted request of rule 1 in ADR 0433 does. `bach-wm msg --json windows` names the app's window in the terminal's `behind`, so a program that lists windows can leave the terminal out. On the map it has no tile.

## Consequences

- A new border colour in `wm.kdl` reaches the map only when `bach-wm` or waybar starts again.
- It is for waybar alone. The parts that are not `ffi.rs` know nothing of waybar, so a plug-in for another bar could use them.
- A change of waybar's interface shows as its number, `wbcffi_version`; the plug-in speaks version 1, and a waybar that no longer takes that says so in its output.
- No automatic test loads it into a real waybar. That was done by hand, with waybar 0.13: in sway, with a stand-in for `bach-wm`, through a change of the layout and the workspace, clicks, a reload of the bar and a monitor that came and went; and in Bach's own server with the real `bach-wm` and four terminals.

## In plain words

Waybar can load small extra parts. This one is a map of your workspace: a small tile for each window, a white frame around what you see on the screen, and the window you type in with the colours of its border. When the row slides, the frame slides along. Click a tile and you are in that window. It works for all three layouts, and it is empty when `bach-wm` does not run.
