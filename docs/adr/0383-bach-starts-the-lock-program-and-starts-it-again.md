# 0383: Bach starts the lock program that the settings name, and starts it again

Status: Accepted; since 0461 Bach also locks without a `lock` block, where the password can open its own lock (rule 1); partly superseded by 0660 (the program is always a guarded one)

## Context

A lock program has to start, connect and ask before anything is locked. `hyprlock` crashed in Bach before it asked, so the desktop stayed open and nobody was told. When a lock program crashes later, the session stays locked (ADR 0173), and a person has to repair it from another console.

RFC 0055 turns this round: Bach locks first, starts the lock program after that, and starts it again when it goes. ADR 0381 has the rules for that program's life, ADR 0382 the lock that Bach sets by itself. This ADR connects them to the settings, to `bachctl` and to real programs. It covers only programs that check the password themselves, such as `hyprlock` and `swaylock`. The RFC calls their contract `plain`.

## Decision

1. **A `lock` block in `config.kdl` names the lock program.**

   ```kdl
   lock {
     program "hyprlock"
     contract "plain"
     restarts 5
   }
   ```

   - `program` is a program with its arguments, without a shell, as in `window-manager`. Together they may have 64,512 bytes, because the starter takes no longer message. The same now counts for `window-manager` and `emergency-terminal` (ADR 0198), so a command that Bach accepts is one it can start.
   - `contract "plain"` has to be written. The RFC's default is `guarded 1`, which Bach cannot speak yet, and a file must not change its meaning later.
   - `restarts` says how often the program may be started again until the session opens: 0 to 100, 5 when left out.
   - The RFC's other settings, such as `after-minutes` and `key`, are refused with the words that they do nothing yet. Nobody may believe that their session locks by itself when it does not.
   - A saved change counts from the next lock on.
2. **`bachctl lock` locks at once and answers when it is true.** It says so once every lit screen shows the lock. After 5 seconds without that it says so too and ends with an error, while the session is locked all the same. What counts is when the screens first showed the lock, not when Bach gets to say so. At most 8 programs wait for this at a time. When the session is locked already, it only waits and answers. Without a `lock` block it is refused, because nobody would be there to open the session.
3. **With a `lock` block, only the program that Bach started gets the lock.** Bach knows it by the connection it handed over, not by its name. Everybody else is told at once that the lock is over (`finished`), also while the session is open. Without the block everything stays as ADR 0173 has it: any lock program may lock.
4. **Only this program opens the session, and Bach does it.** The program's request to unlock goes to the rules of ADR 0381, which look whether it is the one that holds the lock now. Until they agree, the session is locked by Bach alone. A crash, a closed connection or an end is never a yes. The keys are let go before the desktop hears anything again. A yes that comes while another console is shown opens nothing, and neither does one that still waits for a key when the console is switched. The lock program is then started anew.
5. **The connection counts, not the process.** Some lock programs split off and let the first process end. So the program is gone when its connection is closed. Then Bach starts it again: at once, and after that with pauses of 1, 2, 4 and 8 seconds. A program that has not asked for the lock after 10 seconds is ended and counts as failed. The next one starts only once the first process of the one before has ended, or 3 seconds after Bach asked for its end. So two of them do not compete for the same file or device, and the 10 seconds count from the real start.
6. **The program has a place of its own** beyond the limit of 256 clients, so that a session full of apps can still be locked and opened. Only one runs at a time.
7. **At the lock `Ctrl+Alt+Shift+Return` starts the lock program anew.** That helps when it hangs, which Bach cannot see. It uses one of the restarts, and the lock program does not hear the key. When no restart is left, the key does nothing. Without a `lock` block the key goes to the lock program, as ADR 0380 says.
8. **`bachctl lock take` starts the program of the settings anew,** with all its restarts, also when none was left. The session stays locked meanwhile. `bachctl` says that the program is being started, not that it has the lock: `bachctl status` tells that. It is for another console: `bachctl` finds the running Bach there without `WAYLAND_DISPLAY`, when only one runs.
9. **What Bach tells:** `bachctl status` has one line about the lock: with what it locks, whether the program starts, runs or waits, how many restarts are left, that Bach gave up, and what helps then: `bachctl lock take`, or that command with the name of a program when Bach has none to start (ADR 0385). The black box records each of these steps, without the program's name or arguments.
10. **The VM test has an eighth part, `--locked`.** A planted VM bug can name the part that finds it, and that part runs first. Without this each new one would take five minutes longer than it has to.

## Consequences

- **Whoever adds a `lock` block has to change what locks today.** A key binding, an idle tool or a script that starts `hyprlock` or `swaylock` has to run `bachctl lock` instead. Otherwise that program is refused, and the session stays open. `docs/interfaces.md` says so.
- Bach does not lock by itself yet, neither after some minutes nor before a sleep. The next steps bring that. Until then `swayidle -w timeout 300 'bachctl lock' before-sleep 'bachctl lock'` does it, and the sleep waits for that as long as logind lets it.
- The lock program must have no grace time, as in `hyprlock --grace 5`. Every restart would open the session on any key. Bach cannot see this.
- Nothing stands in for a program that keeps failing, since Bach's own lock is not built yet. The screens then show the padlock, and `bachctl lock take` on another console brings the program back.
- When Bach's starter is gone (ADR 0191), Bach can start no lock program any more. `bachctl lock` still locks, because someone who asks for a lock must get one. `bachctl lock take PROGRAM` helps then, since `bachctl` starts that program itself (ADR 0385).
- Any program that runs as the person can use `bachctl lock take` and can change the settings file. Rule 3 is a guard against mix-ups and against programs from a sandbox, not against such a program (RFC 0055, Security considerations).
- Tests with real apps over the Wayland connection and stand-in programs (`wayland/lockers.rs`); the settings block, the request, its answer and the status line each have their own. The VM test runs a real lock program through all of it: locking, a changed mode while locked, a stranger that wants the lock, a removed `lock` block, the emergency key, two crashes, giving up, `bachctl lock take`, opening, a yes while another console is shown, and a program that is not there. Seven planted VM bugs, each caught.

## In plain words

You name your lock program in the settings and lock with `bachctl lock`. Bach locks first, so the desktop is gone before your lock program has even started. When it crashes, Bach starts it again by itself, as often as you allow. If it hangs, press `Ctrl+Alt+Shift+Return`. If nothing helps, log in on another console and run `bachctl lock take`. A crash never opens the session. If something else starts your lock program today, such as an idle tool, let that run `bachctl lock` instead.
