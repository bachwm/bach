# 0390: Bach opens the session on the guard's word

Status: Accepted

## Context

The guard counts, waits and has passwords checked (ADR 0388), and the starter can start it (ADR 0389). The rules of the lock program's life know both contracts since ADR 0381. `bach-core` spoke only `plain` so far: a `lock` block with `contract "guarded 1"` was refused.

`contracts.md` describes what a guarded program and Bach say to each other. This step builds Bach's side of it for a lock. Asking a program to prepare while the session is open comes in a step of its own, and so do the sleep, the finger and Bach's own `bach-lock`.

## Decision

1. **`contract "guarded 1"` can be written in the `lock` block.** The line stays required. Its default comes with `bach-lock`, since until then a block without the line would most likely name a program that knows nothing of it.
2. **At a lock Bach starts the guard first and then the program.** Both get a line made for them. The program says `guarded 1`; only then does Bach make its Wayland connection and the line between it and the guard, and hand both over with `lock N`. A program that is faster than the guard waits for it on that line, without knowing.
3. **Only three things of the guard count:** its note, its yes and that a program broke the contract. A yes goes to the rules with the number of the lock and of the sleep it names, and they decide (ADR 0381): the same guard, the same lock, the same sleep, the display, and no key held down.
4. **The guard's words are read as strictly as a stranger's.** One wrong letter ends the guard and the program with it, and opens nothing.
5. **Bach keeps the last note** and gives it to the next guard as it was. It reads what a guard said before its end in every case: when its line closes, when its process ends and when Bach itself ends it. A note counts only in the exact form of ADR 0388, since the next guard would have to give back any other. Only an opening throws the note away, and with it one that still waits unread behind the yes; `bachctl lock take` and giving up do not.
6. **An `unlock_and_destroy` from a guarded program opens nothing.** The session stays locked and the program counts as crashed. After the opening Bach sends `finished`, and from then on that request means nothing.
7. **Bach also ignores an unlock request of a program that does not hold the lock.** Until now such a request could only come from the one that holds it. With `finished` there is a program that was told that its lock is over and may still send one, perhaps just when another program has locked the session again. It must not open that lock.
8. **A program is ended and counts as failed** when it names another contract or none within 2 seconds of its start, sends a word Bach does not know, more than 1,024 bytes, no text or more than 100 messages in a second, closes its line, or is silent for 15 seconds. What waits on the line is read before the silence is judged, so a Bach that stood still for a while ends nobody for it. A line that closes before the starter has said whether the program runs means nothing yet: the starter's answer follows and says why. The same holds for the guard.
9. **What a program that does not fit called its contract** is said in Bach's output and in `bachctl status`, cut to 64 letters and without control characters. The black box records only that it did not fit.
10. **All lines hang on one handle** that the main loop waits for. They are read at the end of each turn, with everything else of the lock.

## Consequences

- A lock program made for Bach works now, once `/etc/pam.d/bach-lock` or `/usr/lib/pam.d/bach-lock` is installed (ADR 0387). Without it every password is answered with `unable`, and the session is opened from another console with `bachctl lock take PROGRAM`.
- Not built yet: `prepare`, `ready` and `trouble`; `bachctl lock take --contract "guarded 1"`; the finger. A password that is being checked when the machine falls asleep still counts after the wake-up, because Bach does not count sleeps for the lock yet. That comes with the lock before a sleep, before `bach-lock` does.
- A guard that keeps dying uses up the restarts, and then the padlock says what to do (ADR 0386).
- Tests, with stand-ins on both lines and a real Wayland connection (`wayland/guards.rs`): the whole way from the lock to the opening; a yes for another lock or sleep, during another console, with a key held down; 42 messages that are almost a yes, a note or no word at all; a program that unlocks by itself; the count passed from guard to guard, over crashes and `bachctl lock take`, and gone after an opening; programs of another contract, silent ones and ones that break the form in eight ways; the emergency key, which ends the program and never the guard; a guard that cannot start, with one restart and with none, also when its line closes before the starter says so; an unlock that comes too late.
- The two ends of the guard's line are tested apart, each against the words of ADR 0388. The step after this one runs both together in the VM test, with a lock program written from `contracts.md` alone.

## In plain words

Until now Bach opened the session when the lock program said so. For lock programs made for Bach that is over: they draw, take what you type and pass it on, and that is all. The guard has it checked and tells Bach. Bach opens only when that word comes from the guard it started, for this very lock, and while the screens are its own. A crash or a mistake in the lock program can cost you a second or two, and never the lock.
