# 0052: Bach keeps where the screens sat across restarts

Status: Accepted

## Context

ADR 0050 decided where each screen sits on the desktop and that Bach remembers the arrangement of every set of monitors. ADR 0051 connected that to the real screens: the driver tells the arrangement who takes part and when a set has settled, and tells the display whenever the memory changed. So far the display ignores that, and every run starts with an empty memory. This record keeps the memory on disk, so that a monitor is where it was after Bach or the machine is started again.

ADR 0012 rule 7 put what Bach remembers into `$XDG_STATE_HOME/bach`, in a format Bach owns, and rule 6 said how such a file is written: never on the event loop, whole or not at all, at most one write running and one waiting. ADR 0044 built the first such file, the copy of the settings that worked.

## Decision

1. **The memory is one file, `$XDG_STATE_HOME/bach/layouts`.** It is a record of the same make as the settings copy (ADR 0044 rule 4): the heading `bach layouts, format 1`, a line with the length of the body and a check sum, then the body. As there, the check sum covers the length and the body. The body is text. Each remembered set is a line `set N` followed by N lines, one per screen: position, size, the socket (kind, number, the chain of hubs, the card) and the monitor's name (maker, product, week, year, serial). The card and a text serial are written as hexadecimal, so that no character in them can break a line.

2. **A record that is not exactly right is not used.** Another heading, a wrong length or check sum, a line that does not parse, more than 64 sets, more than 16 screens in a set, or more than 1 MiB: Bach says once that it starts without its memory, and goes on. As with the settings copy, Bach uses a record only if it is, byte for byte, what Bach itself would write for the sets it read from it: a number written another way (leading zeros, a sign), capital letters in the hexadecimal or anything after the last line means there is no memory. What is read then passes the same checks as any arrangement (ADR 0050 rule 2) before it is used.

3. **It is read at the start, with the settings.** The same thread reads it within the same 5 seconds (ADR 0044 rule 5). In safe mode Bach neither reads nor writes it.

   **Bach writes the file only in a run that read it.** A file that is absent or damaged is read: there is nothing in it to lose, so Bach starts with an empty memory and writes a new file at the first change. A file that could not be read at all, because the disk did not answer within those 5 seconds or gave an error, or because something that is no file sits at the path, may hold everything Bach remembered. A link at the path counts as such a thing, whether it leads to a file or nowhere: Bach does not follow a link to its own file. It replaces the file by renaming, which would replace the link itself and cut the user off from what the link pointed at, perhaps a disk that is not there at the moment. In such a run Bach says so, starts with an empty memory and leaves the file as it is; what it learns in that run is lost when it ends.

4. **It is written by a thread of its own, `bach-layouts`.** When the memory changes, the event loop puts the new record where that thread finds it and goes on; it never waits for the disk. At most one record waits, and a newer one replaces it. The loop and the thread share a lock that each holds only to swap that one record. The whole memory is written each time, the way the settings copy is (ADR 0044 rule 4): under a lock on `layouts.lock`, to `layouts.new`, a file Bach creates for this one write after removing whatever is left under that name, then flushed, renamed into place, and the folder is flushed, for its owner only. So two Bachs of one user never prepare their records in the same file at once, and a link left under that name is never written through. A write that fails is reported; the next change writes everything again. When Bach stops it waits up to 2 seconds for the last write, also when someone else holds the lock, and says so if the write did not finish. It says that straight to its error output, like the settings copy does, not as one of the display's errors: those are counted, and only the first twenty are printed. The thread is started after the stop signals are blocked (ADR 0044 rule 5), so a stop signal cannot hit it.

5. **What cannot be written down is not remembered across restarts.** A set with a card name longer than 128 bytes, a chain of more than 16 hubs or a text serial longer than 64 bytes stays in memory for this run and is left out of the file. Real hardware has none of these.

## Consequences

- After a restart each screen is where it was, whichever monitor the machine finds first.
- What Bach writes is what the driver told it to remember (ADR 0051 rule 4): a set that stood still for the grace period, with no monitor away and no name still awaited. A set that was only shown is not in the file.
- Two Bachs of one user that run at once each write their whole memory, and the one that writes last wins: what the other learned in that time is not in the file. The lock keeps the file whole, it does not merge. Merging waits until two sessions of one user are something Bach supports.
- The VM test's fourth start, the one that checks that the settings copy is written (ADR 0044), now also checks the memory. In the third run a second screen is plugged in after the first, so it sits to the right. The test waits there until the file holds a set of two, which Bach writes once the pair has stood still for the 6 seconds that run's settings ask for; if that takes more than 20 seconds the test fails and says so. Bach is then started again with both plugged in from the beginning. Without its memory it would put them in the order of their connectors, which is the other way round. The test also removes the file before the third run, so that what the first run remembered cannot decide the outcome.
- `vm/planted-bugs.toml` gains "where the screens sit is written down empty" and "where the screens sat is not read at the start".
- Tests in `bach-core`: the memory is read with the settings; a damaged file gives an empty memory that is written, a path that cannot be read gives one that is not, and so do a link at the path (which stays), safe mode, a start whose reading came too late and a home without a state folder; the record is read back the same; every single damaged byte and every cut makes it unusable; a record with a true check sum that Bach would have written another way; a check sum that leaves the length out; each bound of rule 2 and rule 5; the largest record Bach can write fits what it reads; the file is whole and for its owner only; nothing is written while someone else holds the lock, and the newest record is written once it is free; the end does not wait long for a held lock, and the write is made once the lock is free; a link left under the staging name is removed and what it points at survives; of several records waiting only the newest is written; keeping never waits for a write; a failed write does not stop the next.
- Not covered: the 2 second wait at the end against a disk that really hangs. The test uses a writer that never returns.

## In plain words

Bach now writes down where the screens of each group of monitors sit, and reads it when it starts.

Say your laptop is on the left and a monitor on the right. You shut the machine down, and tomorrow the monitor happens to be found first. Bach reads what it wrote down and puts the laptop on the left again.

Bach writes that file in the background, so a slow disk never makes the screens stutter. If the file is damaged, Bach says so and starts with an empty memory. With `--safe-mode` it leaves the file alone.

You still cannot see the positions on the screens themselves, because nothing spans two screens yet. Bach prints them in its last line, and the VM test checks them there: it starts Bach again with two screens and looks whether they sit where they sat.
