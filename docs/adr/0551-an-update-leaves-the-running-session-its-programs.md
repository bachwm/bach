# 0551: An update leaves the running session its programs

Status: Accepted. Replaces the parts of ADR 0198, 0256 and 0257 that say how Bach finds `bach-wm` and its own `xwayland-satellite`. Partly superseded by 0653: the request `status` does not keep its form, and a Bach whose status cannot be read is called one of another version, without naming it.

## Context

RFC 0054 has a package manager replace Bach's files while a session runs. Bach, `bach-wm` and Bach's build of `xwayland-satellite` count on being one build (ADR 0238, 0257). So far Bach looked for both in `PATH` at every start. A `bach-wm` that crashed after an update came back as the new build. It may speak another form of `bach-wm-v1`, and after five short runs Bach gives up. Tools such as `bachctl` have the opposite problem: they are new at once and talk to a Bach from before.

## Decision

**Bach's starter opens both programs when it starts,** beside `bach`, as it does with `bach-lock` (ADR 0450), and starts these open files later. A file that is replaced or removed on the disk stays what it was for whoever has it open.

- It counts for `window-manager "bach-wm"` without a folder, and for `bach-xwayland-satellite`. Any other program, and any path with a folder, is run as it stands. `bachctl wm take` runs what it is given.
- What does not lie beside `bach`, or is a script and no program, comes from `PATH` as before. A script cannot be started from an open file that closes at the start.
- An open file is enough, without a sealed copy as the guard has: neither program can open a locked session.
- Bach still offers X11 apps only when `PATH` has the programs for them.

**`bach-wm` names itself by a path that lasts.** It has systemd start it once more (ADR 0265), at once or hours later when another session has ended (ADR 0264). It looks right before that. When the file at its own path is not the one that runs, it hands systemd `/proc/PID/exe` with its own process number, which leads to the running file for as long as it runs. systemd starts the program before it answers, and `bach-wm` waits for that answer.

**A program started from an open file is called by a number** in lists such as `ps`, because the kernel takes the name from the path. `bach-wm` gives itself its name back. `xwayland-satellite` does not: its first argument still has the name, and `measure.py` reads that.

**Who meets another build says so.** When Bach refuses or does not know a request, `bachctl` asks for the status and compares the versions. When they differ it adds both, and that after an update one has to leave Bach and start it again. When `bach-wm` refuses what `bach-wm msg` asks, the latter compares the program file of the process at the other end of the socket with its own. The refusal itself stays as it was. The request `status` keeps its form for that, and `lock` keeps its form in any case.

**`bachctl doctor`** advises to start Bach again, and no longer `bachctl wm restart`, when an old `bach-wm` runs that Bach holds open: a restart would bring the old one back.

## Consequences

- Whoever builds Bach and wants the new `bach-wm` in the running session uses `bachctl wm take`, names it with its folder in the settings, or starts Bach again. `bachctl wm restart` alone brings the build that lay there when Bach started.
- `bach-wm-autoname`, `bach-power` and `bach-settings` are not held open. They talk to Bach and `bach-wm` only through interfaces that `docs/interfaces.md` lists, and say so when they are refused.
- An old program still asks for its libraries by name at each start. An update that takes a library away is the concern of the package's hook (RFC 0054, step 3).
- The VM test replaces the file of `bach-wm` while Bach runs, kills `bach-wm` and restarts it, and wants the old build back each time, in control and with the windows at their sizes. A planted bug takes the new file instead.

## In plain words

An update can now replace Bach's files while you work. If the window manager crashes afterwards, the same version as before comes back, not a new one that may not fit. The new version counts from the next login. If a command does not work because the running Bach is older than the command, the command says so and tells you to log in again.
