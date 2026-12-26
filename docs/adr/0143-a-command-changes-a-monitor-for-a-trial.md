# 0143: A command changes a monitor for a trial of 15 seconds

Status: Accepted

## Context

Until now the settings file is the only way to give a monitor its mode, scale, turn, position, mirror or `screen off` (ADR 0056, 0082, 0085). Step 7 of M3 lets `bachctl` change one monitor while Bach runs. Such a change is put back by itself after 15 seconds unless it is confirmed, and edits of the file are never put back (ADR 0050). A wrong mode can leave the person with no picture to type the next command on; the trial brings the old one back by itself.

A command for a setting that the file also gives is not refused. It works until the file is saved again or Bach restarts.

This record decides the rules, as pure code in `bach-model` (`commanded`). The command, the answers and the way Bach obeys them come in the next PR; remembering kept changes across restarts comes after that.

## Decision

1. **A command's setting lies over the file's.** For each monitor name and each kind of setting (mode, scale, turn, position, screen on or off, mirror) Bach keeps at most one commanded value. Where there is one, it counts instead of what the file says for that kind; the file's other settings for the monitor still count. "Mirror nothing" and "screen on" are values too, so a command can undo what the file asks.

2. **A change starts a trial.** The trial lasts 15 seconds (`TRIAL_MS`). Before its end the person keeps the changes or puts them back; when it runs out they are put back. The end counts at the moment it comes, also when Bach has not noticed it yet: a keep, a stop of the clock or a new change that arrives at or after the end finds the trial already put back, so a keep then keeps nothing and a new change starts a trial of its own.

3. **Changes join one trial.** A change made during a trial joins it and starts its clock again from 15 seconds. Putting back returns every monitor to what it had before the first change of the trial. Keeping keeps them all. A change that brings every monitor back to what it had before the trial ends the trial, since nothing is left to keep.

4. **A refused change starts no trial.** The model refuses a change for a new monitor name when 64 names (`COMMANDED`) already have a commanded setting, so the memory stays bounded. Other refusals, such as a mode the monitor does not have, are decided before the model is asked, and start no trial either.

5. **The clock stops while nobody can see the screens.** During a sleep, while the display belongs to another VT, or while the screens are asked off (ADR 0110), the clock stands. It goes on with the time it had left. A change made while it stands waits with a whole trial.

6. **A monitor that is unplugged leaves the trial unkept.** Its commanded settings go back to what they were before the trial. The trial goes on for the other monitors, and ends when no change of it is left.

7. **A save of the file ends the trial and wins.** The changes of an open trial are put back. A kept commanded setting of a kind that the saved file gives for that monitor is dropped, so the file counts again. A kept setting of a kind the file does not give stays.

8. **Kept settings last until Bach stops.** Remembering them across restarts is decided by its own record.

## Consequences

- Bach can be told to try a mode, a scale or a mirror without touching the file, and a mistake undoes itself.
- The person must confirm a change within 15 seconds of the last one. A trial whose screens are dark for a sleep does not run out meanwhile.
- After a restart, only the file counts, until the record on remembering is built.
- The model knows the time only from what it is given. The next PR must give it the time and tell it when the clock stops and goes on.

## In plain words

`bachctl` will be able to change one monitor while Bach runs, for example `bachctl output 2 mode 1920x1080`. The change is a try. If you do not say `bachctl keep` within 15 seconds, it is undone by itself. So a mode that shows nothing fixes itself.

- Several changes in a row are one try. Undoing goes back to before the first.
- While the laptop sleeps, the 15 seconds wait.
- If you unplug the monitor, its changes are undone.
- If you save the settings file, the try ends and the file wins for what it says.
