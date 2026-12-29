# 0710: Apps stay when monitors go

Status: Accepted. Changes 0120 (rule 1) and 0134 (rules 4 and 6).

## Context

When a screen goes dark, when its monitor is unplugged and when the session leaves for another console, Bach takes the `wl_output` of that screen away. It offers a new one when the screen is back (ADR 0134). This cost apps their life in two ways.

**The allowance.** An app opens the new outputs, and should hand back the old ones. Many apps do not, as their sources and a trial show:

- GTK 3 opens `wl_output` in version 2. A request to hand it back exists only since version 3. GTK 3.24.52 also never destroys the `zxdg_output_v1` it asked for. Waybar, nm-applet and the file dialogs of `xdg-desktop-portal-gtk` are built on it.
- kitty 0.51 opens version 4 and forgets its output without telling the server.
- GLFW 3.4, with which many games are made, does the same, and `xwayland-satellite` hands back no output.

Both objects counted against the 64 doors that an app may open to Bach's services (ADR 0120). So the count of such an app grew each time the monitors came back. A Waybar on three monitors held 25 doors after its start, got 6 more each time, and was let go at the seventh. When `xwayland-satellite` was let go, every X11 app ended with it.

**The order.** Bach announced first that the output was removed, and told the surfaces on it that they had left it after that. An app that drops its output at the removal then gets a `wl_surface.leave` that names no output. GLFW 3.4 and kitty 0.32 read from it all the same, and crash the first time the monitors go.

## Options considered

- **A larger allowance.** The count still grows without an end, so it only takes longer. Rejected.
- **No count of outputs.** An app that opens an output in a loop could make Bach hold memory without a limit. Rejected.
- **Take off exactly what belonged to the output that went.** Smithay does not say to which output a `zxdg_output_v1` belongs, so Bach would have to keep that itself. The limit that follows is the same as with the choice below. Rejected.
- **Keep the outputs while the screens only sleep.** That would also save the apps the work of building their bars anew. But a monitor that is unplugged still goes, so the count would need the change below as well. Left for a decision of its own.
- **A count of its own that begins anew when Bach takes an output away.** Chosen.

## Decision

1. **Outputs have an allowance of their own.** An app may open 64: each `wl_output` and each `zxdg_output_v1` counts as one. They no longer count as doors. The `zxdg_output_manager_v1` stays a door.
2. **When Bach takes an output away, this count begins again at zero, for every app.** What an app opened until then is not counted any more, whichever monitor it belonged to. When the app hands such an output back later, the count goes down by one, but not below zero.
3. **An app that goes over is let go as before** (ADR 0120, rule 4), with the reason `it opened the monitors more than 64 times`.
4. **A surface leaves an output before the output goes.** Bach sends `wl_surface.leave` to every surface on it, and announces the removal after that.

## Consequences

- An app that never hands an output back stays connected however often the monitors go and come back.
- What an app can make Bach keep is still limited, because only Bach begins the count anew: 64 outputs, and 64 more for each time a monitor went. An output with its `zxdg_output_v1` takes about 1.4 kB, measured with 12,000 of each. An app that keeps all of them costs 4 MB after three monitors went and came back 1,000 times. Bach lets go of all of them when the app ends.
- An app that opens the outputs in a loop is let go as before.
- Tests: an app that opens three monitors as GTK 3 does and hands nothing back is still answered after they went and came back 100 times. An app may open exactly its allowance, as much again after a monitor went and not after one came, and one more ends it. One that hands its outputs back is not limited in how often it opens them. The counting by itself. The app that goes over is told why and is let go alone. A window hears that it left an output, then that the output goes, and after that which other one it is on now.

## In plain words

Whenever the screens sleep, a monitor is unplugged or you switch to another user, Bach tells apps that the monitors are gone, and later that they are back. Some apps did not survive that.

Apps open the monitors again when they are back. Many never say that they are done with the old ones.

Bach counted what an app had open and threw it out when that was more than 64, so that a broken app cannot fill the memory. The forgotten monitors were counted too. After some days of sleeping and waking, the bar, the terminals and all X11 apps could disappear.

Now the opened monitors have a count of their own, and Bach sets it back to zero whenever it takes a monitor away itself. Honest but forgetful apps stay. An app that opens monitors in an endless loop is still thrown out.

Some games and older terminals crashed even the first time. Bach told them "the monitor is gone" and only then "your window has left that monitor", and they looked for a monitor that they had already thrown away. Bach now says the two in the other order.
