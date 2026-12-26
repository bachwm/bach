# 0144: bachctl changes a monitor while Bach runs

Status: Accepted, partly superseded by 0654 (the checks: the same for all who change a monitor, a mirror of a name that two monitors have is refused, and against the end of rule 6 a change that bachctl answered is told in the log too)

## Context

ADR 0143 decided the rules of a change made by a command: it lies over the settings file, it is a trial of 15 seconds, and it is kept, put back or runs out. That record built the rules as pure code. This one decides the command itself, its words and answers, and how `bach-core` obeys it.

The commands go through the control socket like `bachctl status` (ADR 0047, 0105): one request line, one answer.

## Decision

1. **The words of the settings file.** A change is asked for as `bachctl output WHO SETTING`, where SETTING is written as in an `output` block (ADR 0056, 0082, 0085):
   - `mode 2560x1440` or `mode 2560x1440@144`
   - `scale 1.5`
   - `turned right`, `turned left`, `turned upside-down`, and `turned upright`, which the file says by leaving `turned` out
   - `position x=2560 y=0`
   - `screen off` and `screen on`
   - `mirror NAME`, and `mirror none`, which the file says by leaving `mirror` out

   `bach-config` reads each value with the same code it reads the file with, so a value the file refuses the command refuses too. `bachctl keep` keeps the changes on trial, and `bachctl revert` puts them back.

2. **WHO is a place number or a monitor's name.** It is the number Bach draws on the screen, or the name Bach prints and `bachctl status` shows. A name or a number that belongs to no monitor Bach knows now is refused. So is a monitor whose name another monitor has too (ADR 0059 rule 7): a change lies over the file by name, so it would change both, and the person asked for one. A twin that is plugged in after the change gets it too, as it gets the file's block.

3. **A change Bach cannot make is refused, and starts no trial.** The answer begins with `refused:`, says why, and `bachctl` then ends with a failure:
   - a mode the monitor does not have, in its size, and in its rate when one is given: the answer lists the modes the monitor has, at most 32 of them;
   - a mode for a monitor whose modes Bach does not know, because it is not plugged in;
   - a monitor that mirrors itself, or a monitor Bach does not know;
   - a 65th monitor with commanded settings (ADR 0143 rule 4);
   - words that do not make a change, with the form that is expected; `output` alone and `output 2` alone are such words too.

   Unlike the file, which gets the closest mode and a warning (ADR 0086), a command gets exactly what it asks for or nothing. The person typing it is there to read the list.

4. **Bach answers at once and applies the change as it applies a save.** The answer says what changed and how many seconds it has to be kept. The change then takes the path of a settings file that was read again (ADR 0088): Bach looks at the hardware, and a new mode of a lit screen is set in place where it can be (ADR 0140).

5. **The clock stands while nobody sees the screens.** That is while the seat has taken the display away (another VT), from the sleep notice to the wake-up, and while the screens are asked off (ADR 0110). Bach checks it at each of those changes and at every tick. A trial whose time is up at such a change runs out first: it is put back, said and written down, and only then does the clock stand, so the screens light again without the change.

6. **What ends a trial without bachctl is said and written down.** Running out, a save of the file, and a monitor that is gone each print one line and write one into the black box. A monitor is gone when its place closes, after the grace period (ADR 0028), so a short blip ends nothing. Its change goes out at the tick that closes the place, without waiting for Bach to look at the hardware again. A change that bachctl answered is written into the black box only.

7. **The black box keeps no name.** It records `place 2 mode 1920x1080`, and a mirror as `mirror place 1` (ADR 0045, 0058).

8. **`bachctl status` shows the changes.** One line per commanded setting, with the place and the name, or "not here" for a monitor that is gone with its kept setting. When a trial runs, a line says how many seconds are left, whether the clock stands, and how to keep or put back the changes.

9. **A trial that is put back brings back the desktop it changed.** When a trial starts, Bach holds where the screens sat. When the trial is reverted, runs out or ends with a save, those spots are owed back: the next time the desktop holds the same monitors, the screens go back to them, also when a screen the trial switched off lights again later. A desktop with a monitor that was not among them, or positions from the file, end what is owed; the file's positions then win. A trial that starts while spots are still owed holds those, not the desktop of the trial that just ended. A place that closes (ADR 0028) leaves what is held and what is owed to the monitors that stay, and the gap it leaves closes, so a monitor that is gone for good never keeps the others from getting their spots back. A kept trial lets go of what was held. This differs from a position taken out of the file, where the screens stay (ADR 0086 rule 14): a trial is meant to leave nothing behind.

10. **A change back to what was kept starts no countdown.** The answer says that nothing is on trial (ADR 0143 rule 3).

11. **A request line may be 512 bytes long.** It was 256 (ADR 0105). A mirror between two monitors whose names are 128 bytes long takes 271.

## Consequences

- A person can try a mode, a scale, a turn or a mirror from a terminal, and a change that leaves them without a picture undoes itself.
- The kept changes last until Bach stops or the file is saved with that setting. Remembering them across restarts comes with its own record.
- A request line that starts with `output` and is not understood is answered with a refusal and what was expected, not with "does not know this request". `bachctl output retry` keeps its meaning.
- The VM test changes a mode with bachctl, lets it run out, changes it again and keeps it, and asks for a mode the screen lacks.

## In plain words

You can now change a monitor from a terminal while Bach runs:

```
bachctl output 2 mode 1920x1080
bachctl output DEL-U2720Q-7XYZ scale 1.5
bachctl keep
```

- You use the same words as in the settings file. The monitor is its number on the screen, or its name.
- Bach answers at once. If you don't type `bachctl keep` within 15 seconds, the change is undone.
- If the monitor doesn't have the mode you ask for, nothing changes, and Bach lists the modes it does have.
- `bachctl status` shows what you changed and how many seconds are left.
