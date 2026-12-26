# 0553: An update takes nothing from a running session

Status: Accepted. Builds the second part of step 3 of RFC 0054.

## Context

A running Bach starts its lock, the guard that checks the password, `bach-wm` and `xwayland-satellite` again when one of them ends. It keeps their files open, so an update of Bach leaves them alone (ADR 0389, 0450, 0551). But each start still looks for the libraries of the system by name. When an update replaces `libxcb-cursor.so.0` by `libxcb-cursor.so.1`, the old program cannot start any more, and a locked session could then stay shut.

The package names the form of the libraries whose Arch packages name it too, and `pacman` minds those. `mesa`, `libxcb` and `xcb-util-cursor` name none. And once Bach itself was updated, `pacman` only knows what the new Bach needs, not what the session that still runs does.

## Decision

**The package brings a hook, `bach.hook`.** `pacman` runs it before it changes anything, and only when an update or a removal takes away `/usr/bin/bach`, a library or a PAM module. It gives the list of such files to `bachctl may-go`. When that ends with a failure, `pacman` stops and has changed nothing.

A library that gets a newer version under the same name, which is nearly every update, does not take that name away. So the hook is not even run.

**`bachctl may-go` asks the processes, not the disk.** It reads the paths from its input, one on each line, and looks in `/proc`:

- A session is a process whose program is the `bach` beside `bachctl`, also when that file was replaced since, in the same root folder.
- While a session runs, that `bach` may not go.
- A library may not go when its name stands in a program that the session keeps. Bach's starter holds these open, and the search reads them there, as they are for this session, whatever lies on the disk by now. Looking for the name in the whole file finds both the libraries that the loader brings and those that a program opens by itself, such as `libEGL.so.1`.
- The same holds for a PAM module that the service file of the lock names.
- Only what the kept programs name themselves counts. What their libraries need in turn comes from the disk in its new form, and `pacman` keeps that whole.

**When it cannot find out, the answer is no.** That is so when a process cannot be read, a session has no starter, or a starter keeps no program. The text says why. The same side is taken where a name in a program could also be the start of a longer one: texts in a Rust program lie next to each other with nothing between them, so `libfoo.so.1` before a digit counts as that name.

**The text is the same for the person each time:** what would be lost, to log out, and to repeat the command from a console.

**A `bach --login` does not count.** It holds no session, and greetd starts the next one from the disk. If it did count, a computer with Bach's login could not be updated from a console either. That the files of the login in use cannot be removed comes with the login's package, step 7 of the RFC.

**A Bach that was built and started from another folder does not count.** The package is not where its programs come from.

**The package says one line** after the first installation, that "Bach" can be chosen at the login screen, and one after an update, that a running session keeps the old version until the person logs out.

**`packaging/arch/vm/try.py FOLDER` tries this in a virtual computer** with a real Arch, its own kernel and systemd. `disk.sh` makes the disk in a container, with the package, the same package once more with other bytes in each program, and an `xcb-util-cursor` that has only a new form of its library. It also logs in at GDM and at SDDM with "Bach" chosen, changes to another console and back, and logs out (P.13 and P.19 of the RFC, and the parts of P.08 that need no default `wm.kdl`). Keys are pressed on the virtual keyboard, and pictures of the screen are kept. It needs no KVM, but is several times slower without.

## Consequences

- `bachctl may-go` is no command for people, and its usage does not name it. Packages for other distributions can use it, once it knows where their libraries lie.
- The name of a library that a program holds in pieces would not be found. None of ours does that.
- A hook that is wrong costs a logout, never more. `pacman` can be told to leave it out, with a link from `/etc/pacman.d/hooks/bach.hook` to `/dev/null`.
- Whoever removes Xwayland while Bach runs loses X11 apps until it is back. That is their wish, and the hook does not stop it.

## In plain words

Updates can be installed while you work in Bach. Only in the rare case that an update would take away something that your running session still needs, for example to open the lock, `pacman` stops before it changes anything and tells you to log out first.
