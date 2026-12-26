# 0248: Workspaces find their monitor again after a reboot

Status: Accepted; 0276 writes only what changed here into the file of rule 5, and leaves a file that cannot be used as it is, where rule 6 let it be replaced

## Context

A workspace's home (ADR 0246) lives in bach-wm's memory and in the note Bach keeps for it (ADR 0238). Both are gone when Bach ends. The design of `bach-wm` (Dec 17 to 20, 2026) asked that homes survive a reboot as well: whoever had workspace 5 on the Dell yesterday finds it there today, without writing a tie (ADR 0247) into a file.

After a reboot no window is left, so there is nothing to put back. What can come back is where each workspace is made.

## Options considered

- **Bach keeps it**, as it keeps the note, and writes it to its own state folder. Bach would then store something on disk that it does not understand, for one window manager. Rejected.
- **bach-wm keeps its own small file.** Chosen.

## Decision

1. **The file** is `$XDG_STATE_HOME/bach-wm/homes`, or `~/.local/state/bach-wm/homes`. Its first line is `bach-wm homes 1`, then `home WORKSPACE MONITOR` for each workspace number that ever had a home, with the last one it had. A workspace that vanished keeps its line, because at the end of a session every window closes before bach-wm does. At most 256 lines, one for each number.
2. **It counts once for each number, in a session that has no note.** The first time a workspace is made, it is made on the monitor the file names if that is lit, and that monitor is its home, also when it is not there yet: the workspace then goes to it when it is plugged in. From then on the rules of ADR 0246 hold, and the file is only written. When bach-wm is started again while Bach runs, the note knows better and the file is not used.
3. **A screen with no workspace of its own shows the lowest number the file names for it**, as it does for a tie (ADR 0247 rule 5), but the numbers tied to it come first.
4. **A tie in `wm.kdl` wins** over the file.
5. **Writing.** After a render round, when something changed. A thread of its own writes a new file beside the old one, for its owner alone, and lets it take the name when it is whole, so a slow disk never makes bach-wm late for a round and a lost battery never leaves half a file. The new file has a name of its own each time, so two bach-wm that share the folder never touch each other's; one that a killed bach-wm left behind goes at the next write, an hour later at the earliest, and no file with another kind of name is ever removed. While the disk is slow only the latest change waits. When bach-wm ends by itself it waits for the last write. When it is killed, the last change may be lost.
6. **A file that cannot be used counts as none**: one that is not there, has another first line or is bigger than 64 KiB. A line that names no workspace from 1 to 256 or no usable monitor name is skipped. When the file cannot be written, bach-wm says why on its standard error, once until it works again, goes on, and tries again each minute, at most 10 times, and once more at the next change and when it ends.

## Consequences

- `bach-wm-model`: `homes.rs` for the text, `Wm::homes_read` and `Wm::homes_kept`. `bach-wm`: `homes.rs` for the file and its thread. Half the cases of the random test start with such a file.
- `crates/bach-wm/tests/bach.rs` runs bach-wm on one monitor, ends it and Bach, starts both again without that monitor, and plugs it in: the app's window must go there.
- The file holds monitor names and workspace numbers, and nothing about windows or apps.
- Windows do not come back after a reboot. That needs a protocol for apps to restore their sessions and is left for later.

## In plain words

bach-wm now writes down which workspace was last on which monitor. After a reboot, Super+5 opens on the Dell if 5 was there yesterday, even when you have written nothing into `wm.kdl`. If the Dell is not plugged in yet, 5 opens on the laptop and moves over when you dock.
