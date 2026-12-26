# 0044: Bach starts with the settings file, or with the last settings that worked

Status: Accepted, partly superseded by 0088 (the copy also follows a file that is read again while Bach runs, and the start's own write is left out once a later file was taken); one copy is kept, not two (0658)

## Context

ADR 0012 decided what happens to the settings file at startup: a missing file means the built-in settings, a file with a mistake falls back to the last known good copy, that copy lives in `$XDG_STATE_HOME/bach` in a format Bach owns, and `bach-core --safe-mode` ignores both. ADR 0043 gave Bach the reader, `bach-config`. Nothing used it yet: `bach-core --tty` always ran with the built-in grace period of 3 seconds.

ADR 0012 left four things open that the first code has to settle:

- What the last known good copy looks like on disk.
- What "the file is invalid" covers. A file that cannot be opened is not the same as a file that is not there.
- What Bach does when the disk does not answer. A home folder on a network drive can hang for minutes, and ADR 0012 only says that nothing waits on the event loop. At startup there is no event loop yet, so that rule alone would let Bach hang before the first screen is lit.
- Where the folders are when the `XDG_` variables are not set.

Live reload, `bachctl` and the settings for outputs come later in M3. This record covers startup only.

## Decision

1. **The paths.** The settings file is `$XDG_CONFIG_HOME/bach/config.kdl`, or `$HOME/.config/bach/config.kdl` when that variable is unset. The copy is `$XDG_STATE_HOME/bach/settings-that-worked`, or `$HOME/.local/state/bach/settings-that-worked`. A variable whose value is not an absolute path counts as unset, as the XDG base directory specification says. With neither variable nor `HOME`, there is no file to read and no copy to keep, and Bach runs with the built-in settings. When there is a file to read but no folder for the copy (`XDG_CONFIG_HOME` set, `XDG_STATE_HOME` and `HOME` not), Bach uses the file and says that it cannot keep a copy of it.

2. **What Bach starts with.** In this order:
   - With `--safe-mode`: the built-in settings. Neither the file nor the copy is opened, and nothing is written.
   - No file at that path: the built-in settings. This is the ordinary case of a fresh install and is not a fault.
   - A file the reader accepts: those settings.
   - Anything else at that path, that is a file with a mistake, a file that is too large, a file that cannot be opened or read, or something that is not a regular file: the last settings that worked, if the copy holds settings the reader accepts today. Otherwise the built-in settings.

   Bach says on its error output which of these it used and why, with every mistake's line and column, at most eight of them and a count of the rest. The reader itself lists at most 32 mistakes (ADR 0043); when its list is full, the count says "at least".

3. **Only what the reader accepted is kept, as the file's own bytes.** The copy holds the exact bytes of the settings file that Bach last started with, and of the one before it. It never holds typed settings. So the copy is checked by the same reader with the same limits as the file (ADR 0012 rule 6), and a copy written by an older Bach that today's reader refuses is simply not used. A start that fell back, a start in safe mode and a start with no file leave the copy as it is. A start with the same bytes as last time writes nothing.

4. **The copy is one record in one file.** A heading line `bach settings that worked, format 1`, a line with the two lengths and a check sum, then the bytes of the two files one after the other. The check sum (FNV-1a, 64 bits) covers the two lengths and the bytes, so a record whose bytes are split at another place is damaged too. Bach uses a record only if it is, byte for byte, what Bach itself would write for those two files: another heading, a wrong length, a wrong check sum, a number written another way (leading zeros, a sign) or anything after the bytes means there is no copy. So does a file with more bytes than two settings files of the largest size and their heading. The check sum catches a damaged record. It is no protection against someone who can write to the folder, and none is needed: that person can write `config.kdl` too. Bach creates the folder for its owner only (mode 0700) and the file likewise (0600).

   **How the copy is written.** Bach takes a lock on `settings-that-worked.lock` (an advisory lock on a regular file that it opens without following a link), reads the old record, and only then prepares the new one, so two Bachs that start at once write one after the other and each moves the pair up from what the other left. The new record is prepared in `settings-that-worked.new`, a file Bach creates for this one write: whatever is left under that name is removed first, never opened, and the file must not exist when Bach creates it. So a link or a file left there is never written through and never lends its mode. Bach flushes the new file, renames it into place and flushes the folder, so the disk holds the old record or the new one.

5. **Startup waits at most 5 seconds for the disk.** Reading the file and the copy, and writing the copy, happen on a thread of their own, `bach-settings`. The start waits for what was read, for 5 seconds at most. If nothing came by then, Bach starts with the built-in settings and says so. What arrives later is not used and not kept: Bach never changes its settings behind the user's back, and a file Bach did not start with has not worked. The copy is written after Bach has taken the settings, on a second thread, `bach-settings-keep`, and the start does not wait for that write. A write that fails is reported and changes nothing that runs. A write that is not done after 5 seconds is reported as well (ADR 0012 rule 6), because until it is done a later mistake in the file brings back older settings than the user thinks; when it is done after all, Bach says that too. Nothing waits for it but the first thread.

   Bach blocks its stop signals (INT, TERM, HUP) before it starts these threads, and hands the same signal source to the event loop later. A thread takes over the signals its starter has blocked, so a stop signal can only ever reach the event loop, which ends Bach cleanly. Started the other way round, a signal that arrives while a thread still waits for the disk would kill Bach on the spot, with the screens left as they are.

6. **A file is opened so that it cannot hang by its kind.** Bach opens the path without blocking and refuses anything that is not a regular file, so a pipe or a device put at that path is refused instead of being waited for. It reads one byte more than the largest size and no further.

7. **The first setting reaches the display.** The grace period read from the file is the one the places are kept for (ADR 0028). `Driver::new` takes it as an argument, so no code path can light screens without having been told which settings to use.

8. **The test on real screens does not use anyone's settings.** `cargo xtask hw-test` starts Bach with `--safe-mode`, so the command line in ADR 0035 ends with `--tty --for 20 --safe-mode`. The test is run from a person's own login. Without the flag it would light the screens the way that person's settings say, and it would move the pair in that person's kept copy, which the test's cleanup knows nothing about (ADR 0016 rule 4).

## Consequences

- ADR 0012's roadmap sentence "the first PR that adds a setting implements startup fallback, the last known good copy and safe mode" is carried out by this record's PR and ADR 0043's, in M3 and not in M2.
- "Worked" means today "the reader accepted it and Bach started with it". Once settings can ask for something a screen may refuse (modes, in M3 step 3), a start with a file whose wishes the hardware refused must be decided again: ADR 0012 rule 4 says such settings become what Bach wants and go through step-down, so the file still worked. This record does not change that.
- Live reload (ADR 0012 rule 5) will move the pair up at every accepted load and must use the same record and the same `keep`. Until it exists, a changed file takes effect at the next start.
- `bachctl config rollback` (ADR 0012 rule 9) finds the settings before the current ones in the same record.
- The VM test gives Bach three settings files, one after the other, at almost no cost in time. The first file asks for a grace period of half a second, and afterwards the copy must hold it. The second file has a mistake: Bach must name the mistake's place and say that it went back to the last settings that worked, and a plug pulled for one second must cost the monitor its place (places 1, 2), which only the kept half second explains, the built-in 3 seconds would keep the place. The third file asks for 6 seconds of grace: the run pulls the plug for a moment, for 4 seconds and for 6.5 seconds, and expects the places 1, 1, 1, 2. With the built-in 3 seconds the 4 second pull would give a new place. During the start with the third file the test itself holds the lock on the copy: Bach must say that the copy is not written, must leave the copy alone, and must still stop cleanly when the stop signal comes. A short start after it, without the lock, must then leave the third file and the first in the copy. (The starts that ADR 0060 added, one with no seat and one with no card, bring no file of their own.) `vm/planted-bugs.toml` gains "the grace period in the settings file is ignored", "the first copy of the settings that worked is never kept", "a settings file with a mistake does not bring back the last settings that worked", "the last settings that worked are said to be used, but the built-in ones are", "a stop signal can hit the thread that keeps the settings" and "a copy of the settings that is not written in time is not reported".
- Tests in `bach-core`: the paths for every mix of set, unset and relative variables; each of the four cases of rule 2; a mistake's line and column in what Bach says; the eight-mistake cap and the "at least" past the reader's own cap; a pipe at the path is refused without waiting; the record survives encode and decode, every flipped bit and every cut is refused, and so are another split of the same bytes, a number written another way and a file padded past the largest size; the pair moves up, and the same bytes write nothing; a link left where the copy is prepared is removed and what it points at survives; a file left there does not lend its mode; a lock that is a link is refused; a second writer waits for the lock; four writers at once never show a reader a torn record; safe mode and a fallback write nothing; the folder and the file are for the owner only; a loader that never answers costs the start no more than the patience, and its late answer is not kept; a writer that never answers is reported after the patience and again when it is done; a writer that fails is reported.
- Not covered: a disk that hangs is only simulated, by a loader and a writer that wait and, in the VM, by a lock that is held. No test hangs a real file system. A file system that knows no locks makes every write of the copy fail, which is reported at each start.

## In plain words

Until now Bach ignored its settings file. Now `bach-core --tty` reads `~/.config/bach/config.kdl` when it starts. So far the file can set one thing: how long a monitor's place is kept after its plug is pulled.

If the file is fine, Bach uses it and puts a copy of it aside. If the file has a mistake, Bach says where the mistake is, and starts with the copy of the last file that was fine. If there is no such copy, or no file at all, it starts with its built-in settings. So a typo in the file never stops Bach from starting.

Two more things. `bach-core --tty --safe-mode` ignores the file and the copy, for the day a file is valid but makes the desktop unusable. And if the disk does not answer within 5 seconds, Bach stops waiting and starts with its built-in settings, because a dark screen is worse than default settings.
