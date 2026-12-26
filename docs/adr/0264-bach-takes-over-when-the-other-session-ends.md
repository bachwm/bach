# 0264: Bach takes over when the other session ends

Status: Accepted; since 0265 a `bach-wm` that starts again takes the services once more when the one before had not finished that (rule 4)

## Context

At a login `bach-wm` tells D-Bus and systemd that Bach is the desktop now, unless another Wayland session of the same person runs (ADR 0275 rule 6). A person who tries Bach on a second console while Hyprland runs on the first is in that case, and so is one who comes from a desktop that is still ending.

On Dec 23, 2026 Hyprland crashed on a laptop while Bach ran beside it. The programs that systemd had started for Hyprland lost their screen, among them the portal: the service that apps ask for file dialogs, for screen sharing, and whether the desktop is dark. systemd tried to start its GTK part again five times, each time for the screen of the dead Hyprland, and gave up. Nobody told it about Bach. Chromium found no portal and opened in its light look. A trial with Chromium on Bach shows the same: dark when a portal says so, light without one.

## Options considered

- **Take the services at once, whatever else runs.** Apps of the first session would then open in Bach. ADR 0275 refused that, and still does.
- **Take them when the first session ends.** Chosen.
- **How does `bach-wm` notice the end?** Asking systemd now and then does not help: it keeps the name of a dead session. Looking at the other session's socket every few seconds works but wakes the machine for nothing. A connection to that socket breaks by itself when the other compositor ends, and waiting for that costs nothing. Chosen.
- **What about portals that run already?** They keep the environment they were started with, so telling systemd changes nothing for them, and systemd does not start one again that failed too often. Stopping them is enough: D-Bus starts a portal when an app asks for it, then with Bach's environment.

## Decision

1. **`bach-wm` waits for the end of the other session.** When it leaves the services to a session that runs (ADR 0275 rule 6), it keeps the connection it tried that session with and waits, in the thread that starts the programs, until the connection breaks. It says nothing on it. The programs of the settings start meanwhile.
2. **5 seconds after that it looks again** and does what a login does: it asks systemd which session is named, and tells D-Bus and systemd about Bach when nobody answers there. When a session answers, the same one that only let go of the connection or a new one, `bach-wm` waits for the end of that one. One that is too busy to take a connection is tried again every 5 seconds. When it is not clear whether another session runs, it says so and leaves everything as it is until it starts again.
3. **After telling them, it stops the portals:** `systemctl --user stop` and then `reset-failed` for `*xdg-desktop-portal*.service`, each with the 5 seconds of ADR 0275 rule 5. That happens at each login too, because a portal of the session before can still run or have failed. The second runs whatever became of the first, because one portal that ends slowly must not keep another one that failed from starting again. Neither fails when there is no such service. A failure is said.
4. **A `bach-wm` that starts again** (ADR 0198) goes on where the one before was: it waits for another session that runs, and takes over from one that ended meanwhile. When systemd names Bach already, or is not there, it does nothing, so the portals of Bach keep running through a restart.

## Consequences

- `session.rs`: `named` finds out whose services they are, `tell` tells and stops the portals, `follows` waits, `goes_on` is rule 4.
- A file dialog or a screen sharing of the dead session's portal ends with it. It had lost its screen anyway.
- An app that asked for the desktop's colours before the takeover may stay light until it is started again.
- Another session that starts after Bach names itself to systemd, as desktops do, and keeps the services when it ends. `bachctl wm restart` then gives them to Bach (rule 4). Noticing that without being told would mean asking systemd again and again.
- An X11 session is still not looked for (ADR 0275 rule 6).
- Tests with stand-ins for the two tools and a real socket for the other session: it lets go and goes on, it ends, it ended before `bach-wm` started again, systemd names Bach, there is no systemd, the portals do not stop. Each rule was taken out once to see a test fail. No test runs the real tools.

## In plain words

When Hyprland and Bach run on one computer and Hyprland crashes or you leave it, the helper services that both share are now handed to Bach within seconds. Before this, they stayed with the dead Hyprland, and Chrome opened with light colours because the service that says "dark" was gone.
