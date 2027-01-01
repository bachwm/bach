# 0656: Our programs share the code for windows and settings files

Status: Accepted, partly superseded by 0740 (rule 1: one crate for windows and keys). Supersedes in part 0012 (rule 5: how Bach notices a save), 0088 (rules 1 to 3 and 13), 0149 (rule 1: how the thread is asked) and 0270 (rule 1).

## Context

RFC 0058, step 8. The lock and the login, the settings window and the screenshot tool each kept their own pictures in memory shared with Bach, waited for Bach in a loop of their own and worked out a size in dots from the scale by themselves. Seven programs and libraries read a settings file, each with its own code for where it lies, how much of it is read and what happens when it is a pipe. Four of them noticed a saved file in four ways: Bach by the kernel's word (inotify) and every 5 seconds, `bach-wm` by the file's times, `bach-power` and `bach-wm-autoname` by its bytes.

## Decision

1. **`bach-window` holds what a window needs beside its content:** at most two pictures shared with Bach, the wait for Bach and for other files at once, and a side in dots at a scale. Keys and passwords are not in it. They stay in `bach-keys`, `bach-secret` and `bach-lock`.
2. **`bach-file` holds what a settings file needs:** the folder it lies in, a reading that is bounded and waits for no pipe, its mistakes as text, and the notice of a save.
3. **A save is noticed by reading the file twice a second.** Bach and `bach-wm` take it once two looks in a row find the same bytes. That passes over the short moment in which an editor writes a file in pieces. It cannot know that a writer is done: one that stops for a second between two pieces is taken at the first. A program that wants its file taken as a whole writes a new file and renames it into place. `bach-power` and `bach-wm-autoname` read the file when they need it. Nobody asks the kernel to tell of changes any more. A file behind a link, or in a folder that comes later, needs no code of its own.
4. **What the start read is the first look.** So no save between the start and the first look is missed, and none is taken twice.
5. **`bachctl config reload` asks the thread through a channel with room for one request.** The file is read at once, as before, and asking twice before the thread wakes is asking once. The channel takes the place of the event counter of ADR 0149, which could fail to be made.
6. **What Bach remembers for itself is still read by `bach-core`'s own code,** which follows no link and takes only a whole record. That is stricter than a settings file may be, which people keep behind links.

## Consequences

- A fault in reading a settings file is repaired once for all.
- A settings file is taken between half a second and a second after its last change. One that changes without pause is not taken until it stands still; before, Bach read such a file every 5 seconds.
- Bach reads `config.kdl`, at most 256 KiB, twice a second in a thread of its own. The kernel has it in memory, so the disk is not asked.
- `bachctl config reload` still reads at once. It can no longer be refused because Bach has too many files open.

## In plain words

Several of our programs open a window, and nearly all read a settings file. Each had its own code for that. Now they share two small libraries.

For you one thing is a little different: Bach notices a saved `config.kdl` up to a second after you save it, not after exactly half a second. The rest stays as it was, with about 1,500 lines less.
