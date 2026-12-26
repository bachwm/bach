# 0088: Bach reads its settings file again while it runs

Status: Accepted, partly superseded by 0140 (a `mode` that changed no longer sets a lit screen up again: the screen changes its mode in place) and by 0656 (rules 1 to 3 and 13: Bach notices a save by reading the file twice a second)

## Context

Bach reads its settings file once, when it starts (ADR 0044). ADR 0012 rule 5 decided in December that a saved file takes hold while Bach runs: Bach watches the folder, waits until the changes have been quiet for half a second, reads the file off the event loop, and keeps the running settings when the file is broken. A change made by editing the file never reverts by itself (ADR 0050).

Since ADR 0087 every line of a monitor's block is obeyed at the start. This record makes the same lines take hold when the file is saved.

Two sentences of ADR 0012 are changed here, and its status line says so:

- Rule 5 says the event loop's periodic timer also checks the path. Here the watcher has a clock of its own, so the event loop does nothing for it.
- Rule 5 says Bach remembers a hash of the file. Here it remembers the bytes themselves. A settings file has at most 262,144 bytes, and bytes cannot collide.

## Decision

1. **One thread watches, off the event loop.** `bach-settings-watch` holds an inotify watch on the folder of the settings file. It hears a file written in place, a file renamed over the old one, as editors do, a file created, and a file deleted. Of what happens in the watched folder it heeds only the name on the way to the settings file: the file itself, or the next folder down. A log beside the file, or an editor's swap file, is nothing to it.

2. **The watch sits on the nearest folder that is there.** On a fresh install `~/.config/bach` does not exist. The watcher then watches `~/.config`, or what is above it, and moves down as the folders appear. When its folder is moved away or deleted it moves up again, and a new folder of the same name is a new folder to watch. It works this out again every time it wakes.

3. **It reads half a second after the last change, and every 5 seconds whatever happens.** A change pushes the reading back by half a second, so a file that an editor writes in pieces is read once, whole. The reading every 5 seconds does not wait for quiet: it repairs a change the kernel did not tell, and a file that changes without pause is still read. If the kernel gives no watch, Bach says so once and the 5 seconds are all there is: that is so when it gives no inotify at all, and when it refuses the watch on the folder, as it does when a person's watches are used up. Bach asks again every time it wakes, for inotify itself too, and says once when the folder is watched again.

4. **It compares with what it saw last, and starts from what the start saw.** The start hands the watcher what it found at the path: no file, a file it could not read, or the file's bytes, also when the reader refused them. The same as last time is no news. So a broken file is reported once, not every 5 seconds, and a file that is saved unchanged does nothing.

5. **When the start gave up on the disk, the first look takes nothing.** ADR 0044 rule 5 stands: Bach does not change its settings behind the user's back with a file it did not start with. The watcher only notes what is there. The next save is taken.

6. **A file the reader accepts is handed to the event loop, one at a time.** The channel has room for one, and the watcher waits until the loop took it. So files are taken in the order they were saved and the last save is what runs. A slow reading can never put older settings over newer ones, because there is only one reader. This is simpler than ADR 0012 rule 4's "the waiting load is replaced": two quick saves are both taken, one after the other.

7. **The event loop takes the settings whole and looks at the hardware again.** The blocks and the grace period replace the old ones in one step (`Driver::settings_changed`), and Bach looks at the hardware as after a plug change. Everything else is what a start does with those settings (ADR 0080, 0084, 0087):
   - a scale, a turn, a mirror or a position that changed moves and redraws the screens, and no screen is set up again;
   - `screen off` switches a lit screen off, and taking the line away lights it again;
   - a `mode` that changed sets the lit screen up again, off and on. Changing it in place, with a test first, is the next PR;
   - the new grace period counts for monitors that leave from then on. A monitor that is held keeps the end it was given;
   - a screen that Bach has put aside after too many failed tries (ADR 0102) starts afresh when its block asks another mode of it, or switches it off and on again: for the output model that is a new monitor with no failures counted. ADR 0102 rule 4 waited for this. Other lines leave the count as it is.

8. **A save that cannot be taken changes nothing that runs.** That is a file with a mistake, a file that is too large, something that is not a file, or no file any more. Bach says why once, with the line and column of each mistake as at the start, and "Bach goes on with the settings it has". The event loop prints nothing for a save: a person can save any number of broken files. `bachctl status` then reads `degraded: the settings file has 1 mistakes; using the last settings that worked`, or `... is gone; ...`.
    - **What Bach prints holds nothing up.** From its start on, every line Bach prints goes into one queue with room for 256 lines, and nobody who puts a line there waits for room. A thread of its own, `bach-says`, prints the queue in order. That holds for the watcher's lines about a save, which it queues before it hands the result to the event loop; for the lines about the kept copy (rule 10); for the lines the event loop prints from the driver about the screens, which are counted and capped as before; and for the lines of the end, the last one too. So a line can show a moment after the screens changed. When nobody reads what Bach prints, as with a terminal that stopped reading, the queue fills, further lines are dropped and counted, and the count is printed once lines are read again. Saves go on being taken, the screens go on being drawn, and Bach still ends: at its end it waits up to one second for the queue to be printed, and no longer.
    - **No line that Bach prints can end it.** A pipe that is closed makes Rust's `eprintln!` and `println!` panic, and Bach's release build ends on a panic. `bach-core` prints only through its module `says`, which lets a failed write go, and a lint refuses the two macros outside tests.
    - Only what is said where no queue runs is written directly: the usage, an argument that cannot be read, a start that fails before the stop signals are set up, what the window mode says at its end, and the one line that says that the queue's own thread could not be started.

9. **Nothing reverts by itself.** A file that Bach took stays in force until the next save.

10. **The kept copy follows, from memory.** The loop remembers the bytes of the file it took last, at the start or since. When it takes another, it hands both, the new one and the one before it, to `bach-settings-copy`, a thread with one waiting slot like the one that keeps where the screens sat (ADR 0052). That pair is written as it is, under the lock of ADR 0044. So a pair that still waits can be replaced by a newer one and nothing is lost: save B and C while the write of A hangs, and the copy ends as C with B before it (ADR 0012 rule 6). Only the first file of a run that started without one takes "the one before" from the disk, as the start does. A file taken again with the same bytes moves nothing.
    - **The start's own write never comes last.** The start writes its copy on its own thread (ADR 0044 rule 5) and may still wait for the lock when a save is taken. Taking a save raises a flag the two share. The start's write looks at it once it holds the lock and writes nothing when it is raised, because the later pair already names the start's file as the one before. ADR 0044's status line says so.
    - **A write that hangs is said while Bach runs.** Each write is done by a thread of its own, `bach-settings-keep`, and `bach-settings-copy` waits for it: after 5 seconds it says that the copy is not written and what that means, and says again when it is written, in the words the start uses. A write that fails is said too. The start's write that a later save overtook wrote nothing, so it does not say that it is written; the later pair's own write speaks for itself. None of it changes what runs.
    - When Bach stops it waits for the copy as long as for where the screens sat.

11. **The black box gets no name and no path.** An accepted file is recorded as the start records its settings, without the monitors' names (ADR 0058), ending in `from File, read again`. A save that was not taken is recorded as `read again and not taken: Mistakes(1); the settings stay as they are`. The lines with the path and the mistakes are printed only.

12. **No watcher in safe mode, and none without a path.** Safe mode ignores the file for the whole run (ADR 0044 rule 2).

13. **No new dependency.** inotify is in `rustix`'s `fs` part, which Bach has. Waiting on it with a time limit needs `rustix`'s `event` part, which is switched on in the workspace.

14. **Not in this record:** `bachctl config reload`, `rollback` and `show`; changes made through `bachctl` and their 15 seconds; a mode changed in place; aliases.

## Consequences

- `bach-core`: the new module `settings::watch` with `Seen`, `News`, `read_again`, `Pace` and the thread. `Loaded` carries what the start saw. `backend::tty::run` takes what the watcher hands over (`Taken`) as one more source of the event loop. `remembered::Keeper` can be started under another name and keeps any kind of record, so the copy of the settings has the same one-slot writer as the screens' memory; `settings::Copies` holds the last file taken and the flag it shares with the start, and `settings::keep_pair` writes a pair. `Trouble::Gone` is new. The new module `says` holds the queue and its thread (`Says`), one of them for the whole program (`says::start`, `line`, `result`, `finish`); `settings::Copies` says by itself when its last write is not done at the end; `settings::Kept` tells a copy that was written from one that was there already and one that a later save overtook. `bach-model`: `Places::keep_for`.
- A person can now break a running Bach's picture by saving a file that asks for a mode the monitor shows badly. The cure is to save again; a broken file is harmless. The command with the 15 seconds is the safe way and comes with `bachctl`.
- With rule 6 a tool that saves ten times in a second makes Bach take up to ten files. Each costs one look at the hardware. Rule 3's half second makes that rare.
- With rule 7 a changed `mode` blanks that screen for a moment, and a mode the display refuses steps down the ladder as at a start (ADR 0054) instead of staying as it was. The next PR ends both.
- Tests in `bach-core`: what is news and what is not, for a file that changed, appeared, broke, went, became a folder, grew too large, and for a start that did not read; the half second and the 5 seconds; the watch on the nearest folder, moving down and up; a real save reaching a listener through the thread, with its lines said by that thread first, and the thread ending when nobody listens; a broken save and two good ones taken while the one who prints stands still, with the dropped lines counted afterwards; lines printed in order, a writer that fails stopping nothing, and a queue that is full holding nobody up; files and folders beside the way to the settings file being no event, and a save read in time while a file beside it is written without pause; a watch the kernel refuses said once, taken when it can be, and said again when it is lost again; a kernel that had no inotify to give at the start asked again, with the save before that found by the look every 5 seconds and the save after it by the watch; the copy moving up; saves taken while a write waits each keeping the one before them; the start's copy never overwriting a later one, in either order; the first file of a run that started without one; the same file taken again; a copy that waits or fails being said while Bach runs; a late copy of the start that a later save overtook saying nothing more, and one that was there already saying that it is written; the end waiting neither for a copy that hangs nor for a reader that stopped; and in the driver, each kind of line taking hold while screens are lit, the same settings changing nothing, the grace period, and a screen put aside that is lit at once when its block asks another mode.
- The VM test gets an eighth run. Bach starts with two screens and a file that says nothing about them. The test saves a file that switches the first screen off and turns the second, by renaming it into place: only the second may be lit, and the kept copy must hold that file. Then it saves a file with a mistake: nothing may change, and Bach's last line must be `2 at 0,0 768x1024 turned right`. Bach must have said both, and the black box must hold both and no name.
- Eight planted VM bugs (`vm/planted-bugs.toml`): the file is not watched; the settings do not reach the screens; a broken save replaces the settings; the copy does not follow; Bach does not say that it read again; Bach keeps quiet about a broken save; the black box is not told; the black box is told a name. One planted model bug: a new grace period never reaches the places.

## In plain words

Save the settings file and Bach obeys it, without a restart.

- Bach notices the save within about half a second.
- If the file is fine, the screens change to what it says. Bach prints `settings read again from ...`.
- If the file has a mistake, nothing changes. Bach prints where the mistake is and goes on with the settings it had.
- If you delete the file, nothing changes either.
- The copy of "the last settings that worked" is updated with every file Bach takes, so a later broken file at a restart falls back to it.
- One rough edge for now: changing a `mode` line makes that screen go dark for a moment while it is set up again.
