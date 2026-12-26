# 0265: systemd knows that Bach is a session

Status: Accepted, amended by ADR 0268 (rule 2: a restart also looks whether the service still stands)

## Context

File dialogs, dark mode and screen sharing come from the desktop portal, `xdg-desktop-portal`. ADR 0264 makes it start for Bach. Two things are still missing.

- **It may refuse to start.** Since version 1.21 its unit says that `graphical-session.target` must be active. Fedora 44 ships it so; Arch takes the line out again. That target is systemd's word for "a graphical session runs". Nothing starts it for Bach, and it refuses to be started by hand, so what ADR 0275 says about an `autostart` line for it does not work.
- **It does not know which program does what in Bach.** A portal hands each job to a backend. For a desktop that no file names it takes the GTK one, which has file dialogs and dark mode but no screen sharing.

## Options considered

- **Leave the target out**, as ADR 0275 did, because it also starts whatever is enabled for it. Then Bach has no portal on Fedora. Rejected.
- **A unit file `bach-session.target`** that a package or a script installs, started by `bach-wm`, as sway and Hyprland users do it. Nobody stops it when Bach crashes; the laptop showed that on Dec 23, 2026, where systemd went on counting the session of a dead Hyprland as running. Rejected.
- **Run Bach itself as a systemd service**, as niri does. Bach is started from a console by hand today, and a login manager may come later. Too much for this.
- **A service made at run time that ends when Bach does.** Chosen. It needs no installed file.
- **`XDG_CURRENT_DESKTOP=Bach:wlroots`** would make the portal choose the screen sharing backend by an older rule that it warns about, and would say something untrue to every app. Rejected for a file with Bach's name.

## Decision

1. **At the end of taking the services** (ADR 0264 rules 2 and 3), `bach-wm` starts a user service `bach-session.service` with `systemd-run --user`. It is bound to `graphical-session.target`, so the target becomes active with it and stops when nothing else needs it. The service runs `bach-wm --lasts-with SOCKET`, which connects to Bach's Wayland socket, waiting while Bach is too busy to take it, says nothing there and ends when the connection breaks. It fails when another server took the place of that socket meanwhile. So the session ends with Bach, however Bach ends, and it lasts through restarts of `bach-wm`.
2. **An interrupted takeover is finished by the next `bach-wm`.** In the same request that names Bach to systemd, `bach-wm` sets the variable `BACH_TAKES_OVER=1` there, and it takes the variable away when the old portals were stopped and the service was started. systemd is told first of all, so there is no moment in which it names Bach and the variable is missing. When that request fails, the service is not started, because systemd would start the programs of the session with the display of the one before. A `bach-wm` that starts again and finds Bach named by systemd does nothing when the variable is gone. When it is there, the one before was ended on the way or a step failed, and this one takes the services again after the 5 seconds of ADR 0264 rule 2.
3. A `systemd-run` that is missing or fails is said, unless the service is active already, from an earlier takeover by the same Bach. Without `systemctl` there is no systemd, and only D-Bus is told. Each of these steps has the 5 seconds of ADR 0275 rule 5.
4. **`share/xdg-desktop-portal/bach-portals.conf`** names the backends: GTK's for everything, `wlr` for `ScreenCast` and `Screenshot`. A package puts it into `/usr/share/xdg-desktop-portal`; `scripts/hands-on.sh --tty` copies it to `~/.local/share/xdg-desktop-portal`, in place of what has that name there, a link included and never what it points to. A person's own choice goes into `~/.config/xdg-desktop-portal/bach-portals.conf`, which wins.

## Consequences

- What is enabled for `graphical-session.target` now starts with Bach. On Arch that is nothing by itself. Debian and Ubuntu enable the services of waybar and mako when these are installed, so an `autostart "waybar"` line gives a second bar there; either the line or the service has to go (`systemctl --user mask waybar`).
- Services that belong to the session, such as the portals, are stopped by systemd when Bach ends.
- While another session of the person runs, nothing of this happens (ADR 0275 rule 6).
- Two Bachs of one person share the one service: when the first ends, the target stops although the second goes on. Only a second Bach that took the services from a third session can get there.
- Bach has one more connection for as long as it runs. When 256 apps are connected at the moment of a takeover (ADR 0120), Bach turns it away, and the target stops at once.
- Tests: the commands and their order, a `systemd-run` that is missing or fails with and without the service active, no systemd, a restart after a takeover that was finished and after one that was not, and the program that lasts with Bach: it ends when its connection breaks, waits for a busy Bach and ends when that one goes. By hand with a real `systemd --user` (255), Bach's real server and a stand-in for the other session: the target became active 5 seconds after the other session ended and stopped when Bach did.

## In plain words

systemd, which starts background services on most Linux systems, is now told that a desktop is running while Bach runs. Some of those services refuse to start otherwise. A small file also says which program does which job for apps in Bach, for example which one shares the screen.
