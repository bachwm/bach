# 0420: bachctl doctor looks at the whole setup

Status: Accepted, partly superseded by 0452 (points 3, 6 and 7, for the lock: the doctor has Bach ask whether the next lock would work), by 0423 (point 3: one question may start the portal; there are nine groups), by 0704 (point 3: `bachctl doctor report` writes a file) and by 0659 (the doctor does not read the settings of `hyprlock`)

## Context

Several things that went wrong in the first days of real use were not faults of Bach but of the setup around it: a package for screen sharing that was missing, portals that still belonged to another desktop so that Chrome was light, settings of `hyprlock` that make it crash in Bach, an app that had switched off its use of the graphics card long ago. Each took a while to find. A command should check everything and report possible trouble, in the eight groups below.

`bachctl status` says how Bach itself stands, `bachctl config check`, `bach-wm check` and `bach-wm-autoname check` read one file each, and `bachctl lock check` is planned (RFC 0055). None looks at what lies around Bach, and none works as one question.

## Decision

1. **`bachctl doctor [--socket PATH]`** prints eight groups: settings files, Bach itself, screen sharing, session, theme, lock and idle, graphics, X11 apps. Each finding is one line that begins with `ok`, `not checked`, `warning` or `problem`. Under it stand details and, where one is known, the fix, as a command when a command does it. The last line counts them.
2. **`problem` means that something does not work or will not work when it is needed. `warning` means that it works less well, or that only some things are touched.** What cannot be told is `not checked` with the reason, and never `ok`. The command ends with a failure when there is a problem, and with success otherwise.
3. **It changes nothing and starts no service.** It reads files, `/proc` and Bach's status, and asks `systemctl --user`, `gsettings` and `busctl` only questions; `busctl` is told not to start what does not run. The fix is always left to the person.
4. **It works without a running Bach**, over SSH too. What only a running Bach can tell is then `not checked`.
5. **With a running Bach it looks through Bach's eyes.** The process that holds the control socket is asked for by the kernel, and the doctor uses the variables of that process: its `PATH`, its settings folder, its themes. So it finds the programs that Bach would find, not those of the shell it was typed in.
6. **It does not check twice.** The settings files are read with `bach-config`, `wm.kdl` also with `bach-wm check`, which knows more rules. Everything that `bachctl status` calls degraded is passed on in the group it belongs to. `bachctl lock check` will be asked for the lock's details once it is there.
7. **Nothing holds it for long.** A tool gets 3 seconds and 1 MiB, Bach gets 2 seconds, a file is read up to 16 MiB. Control characters in names are not printed.
8. **It names packages for Arch, Debian, Ubuntu and Fedora** and what is built on them, and otherwise only the package's usual name.
9. **What it prints is for people** and can change with every build (`docs/interfaces.md` calls it private).

What it does not do: look into an app's own settings, such as a size chosen inside the app. There is no general way to know them. The two exceptions are `hyprlock`, whose usual settings make it crash in Bach before it locks, and the start options of Chrome and Electron apps, which say when they draw without the graphics card.

## Consequences

- `crates/bachctl/src/doctor.rs` and one file for each group beside it. Only `doctor/machine.rs` touches the machine, under a folder that tests replace, so every check is tested on a made-up machine with stand-ins for the tools. No new dependency.
- The doctor reads the text of `bachctl status`, which is private to Bach: both ship together. The VM test runs the doctor against a real Bach.
- What it knows about other programs can age: which protocol names the portal's program holds, which settings `hyprlock` needs, where the portal looks for its file. These facts were read in the sources of xdg-desktop-portal 1.20, xdg-desktop-portal-wlr 0.8.0 and hyprlock in December 2026.
- The design of one theme for all apps may replace the theme group's rules.

## In plain words

`bachctl doctor` looks over everything Bach needs around it and says what is wrong, in one page. Each line says ok, warning or problem, and most troubles come with the command that repairs them. It only looks, so it is safe to run at any time, also when Bach does not run.
