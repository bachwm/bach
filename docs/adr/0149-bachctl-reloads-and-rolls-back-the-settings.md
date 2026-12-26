# 0149: bachctl reads the settings file again and rolls the settings back

Status: Accepted, partly superseded by 0658 (`bachctl config rollback`, decision 2, is gone, and one copy of the settings is kept) and by 0656 (rule 1: Bach asks its thread through a channel, so there is no event counter that could be missing)

## Context

ADR 0012 rules 5, 6 and 9 promised `bachctl config reload`, which reads the settings file again at once, and `bachctl config rollback`, which makes the settings accepted before the running ones run again. Bach reads the file again at each save (ADR 0088) and keeps two copies, the settings that run and the ones accepted before them, in one file of its own (ADR 0044). A thread watches the file: it reads it again only when its contents differ from what it last read.

## Decision

1. **`bachctl config reload` makes the thread that watches the file read it at once.** It reads the file even when its contents did not change, and Bach takes what it reads as it takes a save: it applies good settings and keeps them as the copy that runs, and it goes on with the settings it has when the file is broken, gone or unreadable, and says why (ADR 0088). Bach answers at once that the file is read again; `bachctl status` then tells whether Bach took it, and `bachctl config check` lists the mistakes. When there never was a file, Bach says so and changes nothing.
   - The watching thread sleeps until the folder changes, its timer runs out, or Bach asks it. Bach asks through an event counter that the thread waits on beside the folder's watch, so a reload is read at once also when the folder cannot be watched. Asking twice before the thread wakes is asking once.
   - When the counter cannot be made, the file is still read at each save, and `reload` is refused with that reason. When the watching thread cannot be started, nothing reads the file again, and `reload` is refused with that reason; a rollback still works.
   - The thread stamps what it reads with the moment it begins to read the file, after it took Bach's ask, so that a read asked after a rollback is never taken for one from before it.

2. **`bachctl config rollback` swaps the two copies.** The settings accepted before the running ones run, and the running ones become the ones before, so a second rollback undoes the first. A rollback changes all the settings a save changes: the monitors' names and blocks, the grace period and the keyboard. Bach keeps both copies in memory, filled at the start from its file of the copies, and writes the swapped pair into that file off the event loop, as for a save.
   - There is nothing to roll back to when Bach runs no accepted settings (the built-in ones) or knows of none before them. Bach refuses then, and changes nothing.
   - A rollback leaves the settings file alone and does not change what the watching thread last read: the settings rolled back to run until a save that changes the file, `bachctl config reload`, which reads the file even when it is unchanged, or a restart. A save that leaves the file as it was changes nothing. Bach's answer and its line say only that a second rollback undoes the first, which holds whether or not the file can be read again in this run. A save read before the rollback, whose news reaches Bach after it, is not taken, and Bach says so; the rollback's moment is taken when the copies are swapped.
   - While Bach runs the built-in settings because the file is gone, it keeps both copies it knew of. When a file comes back that is the copy that ran last, the copy before it stays the one before; another file pushes the copy that ran last down.
   - Bach reads the copy it rolls back to on its event loop, in place of the worker thread of ADR 0012 rule 4: the copy is in memory, at most 64 kB, and the reader is bounded, so nothing waits for a disk. When this Bach no longer reads that copy, the rollback is refused with the count of its mistakes and the running settings stay.
   - Bach says that it rolled back, the black box records the settings without names, as `from RolledBack, brought back with bachctl`, and `bachctl status` and `bachctl config show` say that the settings come from the rollback.

3. **Both are refused in safe mode**, which ignores the settings file and its copies (ADR 0044), and when Bach has no settings file to watch.

4. **Not in this record:** `bachctl config fmt`, after M3.

## Consequences

- `bach-core`: `settings::watch::Asking` (an `eventfd`), `read_as_asked`, `Taken::Accepted.read`; `settings::Recovery` in `Loaded`, `settings::Cutoff`; `Copies::before` and `Copies::swap`; `Source::RolledBack`; `control::Request::ConfigReload` and `ConfigRollback`. `bachctl`: `config reload` and `config rollback`.
- The VM test's reread run asks `bachctl config rollback` after the save that changes the lit screen's mode: the screen must get its own mode back in place and the copy file must hold the settings before first; then `bachctl config reload`, with the file unchanged, must give the mode back and the copy of the file. Bach must say both, and the black box must hold the rollback. Two bugs are planted: the rollback leaves the copies unswapped, and a reload reads only a changed file.

## In plain words

Two more commands for the settings file.

```
bachctl config rollback
```

goes back to the settings Bach used before your last change. Say you save a file that sets the wrong scale: rollback brings back the settings from before that save. Run it again and you are back to the newer ones. Your settings file itself is not touched, so the next time you save it, Bach reads it again.

```
bachctl config reload
```

makes Bach read your settings file right now, even if it did not change. After a rollback, this is how you go back to what the file says.
