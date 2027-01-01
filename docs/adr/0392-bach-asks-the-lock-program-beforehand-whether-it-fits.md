# 0392: Bach asks the lock program beforehand whether it fits

Status: Accepted, partly superseded by 0660 (the settings name no `plain` program any more, and `fallback` is gone)

## Context

A lock program that cannot do its work is found out at the worst moment: when the person has just locked the session and gone away, or comes back and wants in. It may be missing, speak another version of the contract after an update of only one of the two, or hang while it reads its settings. RFC 0055 therefore has Bach ask a guarded program to prepare while the session is open, and `contracts.md` gives the words for it: `prepare`, `trouble TEXT` and `ready`. The program uses the same moment for its slow work, such as reading and blurring a picture, so that none of that happens at a lock.

ADR 0390 built everything between Bach and a guarded program but this. The rules in `bach-model` already take the answer (`looked_at`, ADR 0381).

## Decision

1. **Bach asks at its start, when the `lock` block of saved settings changed, and after each opening of the session.** It also asks again when settings are saved and the program did not fit the last time, though the block is the same, because the person may just have installed what was missing. Only programs that speak `guarded 1` are asked.
2. **It asks only while the session is open and no program of the last lock is left,** or 3 seconds after that one was told to end, the same as between two programs of one lock (ADR 0383). A program that somebody ran by hand counts too, and so does one that was still preparing when the settings changed. When the starter is busy, Bach asks it again after a quarter of a second.
3. **A lock never waits for it.** When a lock begins, Bach ends the program that prepares and starts it anew with `lock`. The two may overlap by a moment, which `contracts.md` tells the author: write a file under another name first.
4. **The program is started as at a lock:** through the starter, with a line of its own and without the names of the Wayland session (ADR 0390). It gets no Wayland connection and no line to a guard, so it can draw nothing and ask for no password.
5. **It fits when it names `guarded 1` within 2 seconds and says `ready` within 10,** both counted from its start. What the program said counts, also when Bach reads it after that time: Bach cannot tell a program that was slow from a moment in which Bach itself was, and the limits are there for a program that says nothing. Everything else is a program that does not fit: it cannot be started, names another contract, stays silent, closes its line, or breaks the form by the rules of ADR 0390. Whatever it said, Bach closes the line and has it ended.
6. **A trouble is not a misfit.** Bach keeps the first 8, each cut to 200 letters and without control characters, and leaves the rest out. A program that says too much there would still lock well, so this is no reason to call it unfit.
7. **`bachctl status` says the answer in the line about the lock,** `degraded` when the program does not fit, with the reason, and one line more for each trouble. The answer is shown while the session is open; at a lock the line says how the lock stands. The black box records that the program was asked and what came of it, but nothing that the program said.
8. **A program that does not fit is still started at a lock, unless Bach's own can stand in,** which comes with `bach-lock`. What did not work a while ago may work now, a lock with a program that fails ends at the padlock that says what to do (ADR 0386), and a lock that does not come at all would be worse.
9. **A file that comes with `ready` is let go.** The picture for the login screen is used once there is one.

## Consequences

- A `plain` program is not asked, since nothing in that contract could answer. Whether its file is there at all is a question for `bachctl lock check`, the step after the next. It has to be asked of the starter, because a search through `PATH` can stand still on a folder in the network, and Bach's main loop waits for nothing.
- After each opening the lock program runs once more for as long as it prepares, at most 10 seconds.
- A program that was replaced on the disk after it was asked is found out only at the lock.
- Tests, with stand-ins for the starter and the program (`wayland/preparing.rs`): each way of not fitting with its words in the status; the 2 and the 10 seconds; a lock in the middle, with the right program ended; the asking after an opening, also when the program of the lock will not end; settings saved with the same block, another one and none; troubles that are too many, too long or not text; a program that ends right after `ready`; no starter; Bach's end. The VM test runs the whole way with the lock program of ADR 0391: it is asked at Bach's start and after each opening, its trouble and another contract are in `bachctl status`, and nothing it said is in the black box.

## In plain words

You want to hear that your lock screen is broken while you sit in front of an open session, not when you come back from lunch. So Bach starts the lock program once in advance, asks it "would you work?", and lets it get its picture ready. When it would not work, `bachctl status` says so and why. When you lock in just that moment, the lock comes first.
