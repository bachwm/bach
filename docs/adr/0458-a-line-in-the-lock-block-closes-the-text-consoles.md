# 0458: A line in the `lock` block closes the text consoles while the session is locked

Status: Accepted; adds to 0380 and 0386

## Context

`Ctrl+Alt+F1` to `F12` switch to another console also while Bach is locked (ADR 0380). That is the way to rescue a session whose lock does not work. It is also a second door beside the lock:

- A text console on which the person is still logged in is open to whoever presses `Ctrl+Alt+F3`.
- One that asks for a password takes the same password as the lock, and there only the waits of PAM slow down whoever guesses.

The consoles stay reachable, and a setting blocks them for those who want that (question 3 of RFC 0055).

## Decision

1. **`console-keys no` in the `lock` block switches `Ctrl+Alt+F1` to `F12` off while the session is locked.** From the moment a lock is asked for until the session is open again they switch nothing, also while no lock program is there, and also after Bach gave up. While the session is open they work as ever. `console-keys yes` is what Bach does without the line.
2. **The keys go to the lock program then, like every other key.** Bach does not swallow them, so a lock program hears what was pressed, as with the keys that quit Bach (ADR 0380).
3. **The block with which the session was locked counts,** as for everything else in it. Taking the line out of the file changes nothing at a session that is locked, and neither does adding it. The emergency key starts the lock program anew by the block that locked, so it changes nothing here either. Only `bachctl lock take` goes by the settings of its moment (ADR 0381), and from then on that block counts for the consoles too. For a session that was locked without any `lock` block, the one that the settings have now counts.
4. **Only a login over the network can then rescue a session whose lock does not work.** So the second line under the padlock (ADR 0386) says "Log in over the network and run:" in place of the console. `bachctl lock check` says it too, before anybody needs it, and says "may be" where keys of the kernel lead to a console or where that is not known.
5. **What Bach cannot switch off is told by the check.** The keys of the kernel (`SysRq`) are not Bach's. `Alt`+`SysRq`+`R` gives the console its keys back, and from then on `Ctrl+Alt+F3` is the kernel's own and leads there. `Alt`+`SysRq`+`E` ends Bach. Where the system allows one of them, `bachctl lock check` says that the setting can be passed by, with which keys, and how to switch them off (`kernel.sysrq`, or the kernel's option `sysrq_always_enabled`). A console that lets somebody in without a password stays a problem there. Elsewhere it is a warning, since switching the computer off and on still leads to it. systemd's debug shell, which has every right, is a problem either way. A Bach from before this setting that still runs leaves the keys as they were, whatever the file says, so the check then goes by that until the next login (ADR 0452). When the Bach that runs gives no answer, or its block cannot be read, the check says that it does not know whether a key leads to a console, and claims neither the one nor the other.
6. **Wherever a key leads to a console, Bach's or the kernel's, the check says when nothing slows down a guess there.** It looks whether one of the rules of `login` counts wrong passwords: `pam_faillock` with `authfail`, since with its other words that module only looks at the count, or `pam_tally2`. When none does, and a console that asks for a password is surely there, that is a warning, and this setting is one way to repair it. When it cannot be known whether one is there, the check says that.

## What was left out

- **Switching off the keys while the session is open.** They are the usual way to a second session, and an open session has nothing to keep them for.
- **Asking the kernel to lock the consoles** (`VT_LOCKSWITCH`). It needs a right that Bach does not have, it would also stop logind's own switches, and it would stay when Bach crashes. Then nobody could reach a console any more.
- **Naming single consoles.** One open console is enough for whoever wants past the lock.

## Consequences

- Nothing changes for anyone who does not write the line.
- Whoever writes it needs a way in over the network beforehand, such as `ssh`. Without one, a lock that does not work ends with the power button, and what was not saved is lost. A stranger can bring that about by using up the restarts of a lock program with the emergency key; Bach's own lock has no such end (ADR 0450).
- A switch that does not come from a key stays possible: `chvt` by an administrator, or logind when another session ends.
- The login screen (`bach --login`) has no `lock` block, and its console keys always work.
- Tests: the line, its mistakes and what the block says without it (`bach-config`); which keys of Bach work when (`escape.rs`), and which block says so, before and after the emergency key and a `bachctl lock take` (`wayland/lockers.rs`); the lines under the padlock with both words (`padlock.rs`); what the doctor says for several values of `kernel.sysrq` with the setting and without it (`doctor/tests/around_the_lock.rs`); the template shows the line with its usual word (ADR 0580).
- In the VM the part `--locked` presses the keys for the next console on a real keyboard device: with the setting while the session is open, after Bach gave up on its lock program, and at a lock program, which must hear them, when the settings file has lost the line meanwhile. Then it locks the session anew with the block that says nothing of it. Only the first and the last may switch the console. A planted bug goes with it, in which the setting is read and does nothing.

## In plain words

While your screen is locked, `Ctrl+Alt+F3` still leads to a text console. That is the way out when a lock screen is ever broken. If you would rather have no second door, write `console-keys no` into the `lock` block of `config.kdl`. Those keys then do nothing until you unlock.

The price: a broken lock can then only be rescued over the network, for example with `ssh` from another computer. `bachctl lock check` tells you so, and it also tells you when the kernel has keys of its own that go around this setting.
