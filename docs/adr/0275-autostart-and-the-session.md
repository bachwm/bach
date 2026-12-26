# 0275: Programs that start with the session

Status: Accepted; since 0264 the other session of rule 6 keeps its environment only until it ends, and a login also stops the portals of the session before; since 0265 `graphical-session.target` is active while Bach runs

## Context

A bar, a notification program or a chat app should be there after login without being started by hand, and only then: `bach-wm` can end and start again at any time (ADR 0198), and a second Slack each time would be worse than none. Programs that D-Bus or systemd start on request, such as the portal behind file dialogs and screen sharing, do not come from `bach-wm`. They only find Bach when the session tells those two its environment.

## Options considered

- **When is a start of `bach-wm` a login?** A file with the time of the last login, or a variable, can be left over from a crash and be wrong. Bach's note (ADR 0237) lives exactly as long as Bach does, and every program of the session needs Bach, so its absence is the right sign. Chosen.
- **Who tells D-Bus and systemd?** Bach could, but which programs a session has is the window manager's part (roadmap, W3), and Bach starts nothing it does not have to (ADR 0191). `bach-wm` does.
- **How?** By speaking D-Bus with a library (`zbus`), or by running `dbus-update-activation-environment --systemd`, the tool that comes with D-Bus for this. The tool: no dependency, and it is what other compositors' users run.
- **systemd's `graphical-session.target` and XDG autostart files** (`~/.config/autostart`). They start much that a person does not expect from a tiling setup. Left out; a person who wants them can start the target from an `autostart` line.

## Decision

1. **`autostart "PROGRAM" "ARG"…`** starts a program once for a login; **`autostart-always`** starts one with every `bach-wm`. No shell reads the words, as with `terminal`. At most 64 such lines together. First the `autostart` lines in their order, then the others, none waiting for the one before.
2. **A login is a `bach-wm` that Bach hands no note.** The programs start after its first finished round, once Bach has answered that it has the note of this `bach-wm` (a `wl_display.sync` behind `keep_note`): a `bach-wm` that fails before Bach has the note has started nothing, and the next one is still the login. A first note that would be longer than the 64 KiB of ADR 0237 is left as its first line alone, which says that there was a `bach-wm`; ADR 0238 wrote none. One that is ended after Bach took the note, while the answer is on its way or the tools of rule 5 run, leaves the `autostart` programs of that login unstarted, since a second copy of each would be worse. When Bach ends, its programs have lost their screen, so a new Bach is a new login.
3. **`autostart-always` is for what ends with `bach-wm`**, such as a script around `bach-wm msg watch`. Programs that `bach-wm` started go on when it ends, so a bar on such a line would be there twice after a restart.
4. **Saving the file never starts anything.** New lines count at the next login or start. What starts is what the file said when `bach-wm` read it first, also when it is saved before the programs have started.
5. **At a login, before the programs start,** D-Bus and systemd are told `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP`, `XDG_SESSION_TYPE` and `DISPLAY`. One that is not set is told as empty, so that nothing of an earlier session is left there, such as the X server of another desktop. D-Bus is told with `dbus-update-activation-environment` and systemd with `systemctl --user import-environment`, each whatever became of the other, because the D-Bus tool's own `--systemd` ends well also when systemd was not told. Each run of a tool has 5 seconds and is then ended. A failure is said, and the programs start anyway. Without `systemctl` there is no systemd to tell.
6. **Another Wayland session that is running keeps its environment.** The person's systemd is shared by all their sessions. When it names another `WAYLAND_DISPLAY` that still answers, or is too busy to, `bach-wm` changes nothing and says so. The same when it cannot find out: systemd does not answer, or writes the name in a way `bach-wm` does not read. An X11 session is not looked for: an X server that answers may as well be the login screen's, and Bach would then not be told to anyone after an ordinary login. Otherwise trying Bach on a second console would make apps of the first session open in Bach.
7. **`at-startup=yes`** in a `match` or `exclude` line of a rule (ADR 0271) stands for the first minute after a login, `at-startup=no` for the time after it. So Slack can go to workspace 5 at login and open where the person is later. For a `bach-wm` that starts again in that minute the time after it has begun. A window keeps what it opened as, also through a restart: the note has the word `at-startup` for it.

## Consequences

- `session.rs` in `bach-wm` tells the tools and starts the programs from a thread of its own; keys start programs meanwhile. `Shell::begins` decides what starts. The model gets `Wm::starting_up`.
- A program that takes longer than a minute to open its window misses the rules for the login.
- The person's systemd keeps the variables after Bach ends, as with other compositors. The next session overwrites them.
- `bach-wm msg settings` lists the lines, and `msg rules` says of a window that it opened in that first minute.
- Tests: the reader, the rule, the note, the tools with stand-ins that fail, hang, say something unclear or name another session, also one with a full queue, the order, and tests with Bach's real server: `bach-wm` is ended and started again twice, and it is ended while its first note is held back on the way. No test runs the real tools.

## In plain words

Write `autostart "waybar"` into `wm.kdl`, and the bar starts when you log in. It does not start a second time when `bach-wm` is restarted. A rule with `at-startup=yes` puts the windows that open in the first minute where you want them, and leaves the ones you open later alone. `bach-wm` also tells the rest of the system that Bach is the desktop now, which file dialogs and screen sharing need.
