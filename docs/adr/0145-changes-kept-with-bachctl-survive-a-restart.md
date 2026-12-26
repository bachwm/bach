# 0145: Changes kept with bachctl survive a restart

Status: Accepted

## Context

ADR 0144 lets a person change a monitor with `bachctl output` and keep the change with `bachctl keep`. A kept change lasted until Bach stopped. ADR 0011 rule 2 says what Bach remembers: per monitor its mode, scale and rotation, and per set of monitors which screens are on and where they sit, saved only from what the user did. ADR 0012 rule 7 says Bach never writes the settings file; what it remembers lives in `$XDG_STATE_HOME/bach`. Every kept change comes back after a restart, a kept `screen off` and a kept mirror too.

## Decision

1. **Kept changes are written to `$XDG_STATE_HOME/bach/kept-changes`.** Per monitor name: its kept mode, scale, turn, position, screen and mirror, and its flip (ADR 0146). A change on trial is never written, so a change that runs out or is put back leaves nothing behind. The file is written again whenever what is kept changes: at a keep, and when a save of the settings file takes a kept setting over.

2. **The file is written like the layouts' memory (ADR 0052).** A heading, the length and a checksum, one line per setting, written by a thread of its own under a lock and put in place whole. Each line is the monitor's name in hex and the setting in the words of `bachctl output`, read back with the same code as a command. A file that is damaged or of another format is said and started without, and replaced at the next keep; one that cannot be read is said and left alone in that run. At most one setting of each kind for each of the 64 monitors is written (ADR 0143 rule 4). The last write gets 2 seconds when Bach stops.

3. **A kept position is kept per monitor, like a position in the file.** It is a person's own setting for that monitor, as a `position` line in its block is (ADR 0085), not something Bach learnt about a set of monitors, which the layouts' memory holds (ADR 0011 rule 2, ADR 0052). So it is written with the other kept settings and comes back as a position for that monitor in every set it is part of, obeyed when the positions fit together, joined with the file's positions for other monitors (ADR 0086). Taking the desktop into the memory of its set instead was weighed and refused: the command may not have reached the desktop yet when `keep` is answered, the set may change before it settles, and a position the file gives to another monitor of the set would win over that memory and undo the kept one.

4. **At the start, kept changes lie over the file's settings again, and the file still wins.** Bach reads them with the settings file, lays them over it as kept, and drops each setting the file also gives (ADR 0143 rule 7, "works until the next save or restart" now reads "until the file gives that setting"). What it dropped is written at once. No trial starts.

5. **Safe mode ignores them.** `--safe-mode` neither reads nor writes `kept-changes`, as it ignores the layouts' memory (ADR 0044).

## Consequences

- A monitor kept dark stays dark after a restart until `bachctl output NAME screen on` or a save of the file with its `screen` line. The last lit screen is still never switched off (ADR 0086).
- `bachctl status` lists kept changes after a restart.
- A kept position stays until `bachctl output NAME position ...` changes it or the file gives that monitor a position; while it stands, the memory of the sets it is part of is not used for them, as with a position in the file.
- The VM test restarts Bach after its kept change: the screen must come back in the kept mode, with no trial, and in safe mode in its own.

## In plain words

What you keep with `bachctl keep` now comes back after Bach restarts.

```
bachctl output DEL-U2720Q-7XYZ mode 2560x1440
bachctl keep
```

- After a restart that monitor is at 2560x1440 again.
- Bach writes this to its own file, never to your settings file. If your settings file says something about the same thing, the settings file wins.
- A position you keep works like a `position` line for that monitor in your settings file.
- `--safe-mode` ignores all of it.
