# 0381: The lock program's life and what opens the session

Status: Accepted, partly superseded by 0660 (the settings name no `plain` program any more, and `fallback` is gone)

## Context

RFC 0055 has Bach lock the session by itself, start a lock program after that, and start it again when it goes. Until now a lock program that crashed was to be started again by hand (the context of ADR 0173). Bach may do it, and the number of restarts is a setting, down to none for someone who wants a crash to be final.

These rules decide whether a locked session stays locked. So they go into `bach-model` before anything in Bach follows them, as the window manager's did (`keeper`, ADR 0198). There every order of events can be tried without a screen. RFC 0055 gives the rules. Some cases showed only while they were written down as code, and rule 7 decides those.

## Decision

1. **`locker` in `bach-model` holds the rules.** It is told what happens: a lock is asked for, a program asks for the lock, a program or the guard ends, a key is pressed, the machine sleeps, somebody says yes. It answers with what to do: start a guard, start a program, end one, open. It knows two contracts, `guarded` and `plain`, and never a program's name.
2. **One number of restarts for all of them.** Every start after the first one uses one: after a crash, a hang, 10 seconds without asking for the lock, a program that does not fit, a guard that died, and the emergency key. Starts after a sleep use none, since Bach ended those programs itself. The number starts anew only with an opening or with `bachctl lock take`. No lock gets more than 100, whatever the settings reader lets through. The pauses are none, 1, 2, 4 and then always 8 seconds.
3. **Bach's own lock follows** after the second failure of the named program, for the last start that is left, and at once for a program that does not fit. When the machine sleeps after that last start, Bach's own also comes after the wake-up: that start uses none, but nothing follows after it either. For a `plain` program Bach's own follows only when the settings allow it. Who comes is decided in one place (`choice`) and anew whenever something changes that it depends on, also during a pause. So when Bach's own lock goes away during a pause, the named program comes in its place, at the same moment and for the same restart. When no start is left, or the starter is gone, Bach gives up in one step: the guard goes too, and the session stays locked.
4. **Only a yes that counts opens the session.** From the guard it must carry the number of this lock and of the last sleep and come from the guard that runs now. From a `plain` program it must come from the program that holds the lock now. While the machine goes to sleep or sleeps, or while another console is shown, no yes counts. A guarded program cannot say yes, and no end of any program is one.
5. **A held key puts the opening off for 2 seconds at most, and the yes is looked at again when the wait ends.** While one yes waits, no other is heard. The wait ends at once, and the session stays locked, when who said yes is no longer there: when the guard goes, for whatever reason, or when the emergency key ends the `plain` program. A sleep, a program taken by hand and giving up end it too.
6. **The rules check themselves.** `Locker::broken` says when more restarts were used than allowed, a guard is missing or left over, Bach's own lock stands in where it may not, a start waits for a program that would not be chosen now, a wait for keys outlived who said yes, or a program of an earlier lock is still there.
7. **What RFC 0055 left open:**
   - A guard that dies during a pause comes back with the start that waits, and uses no restart of its own. No program was running that would have to go with it.
   - The guard goes as soon as the program to come is a `plain` one, not only when that one starts.
   - The number of the sleep goes up twice, at the notice and at the wake-up. So a yes said between the two counts for neither side.
   - Between the notice and the wake-up only one start happens: the first one of a guarded program, for a lock that the sleep itself asked for. Everything else waits for the wake-up: the program that follows one ended at the notice, a restart after a crash, a program that takes the lock over with `bachctl lock take`, of several only the last one, and every `plain` program, which would have to go at the wake-up anyway. The 10 seconds to ask for the lock count from the start, so from then on.
   - A guarded program goes when it has heard a key since its start, also a key that came between the notice and the wake-up.
   - A program taken by hand that has to go at a sleep is followed by the one of the settings. Bach did not start it and cannot start it again.
   - The emergency key leaves a running lock program alone when nobody could follow it. During a pause it brings the start that waits forward and uses no second restart.
   - A `plain` program that asks to open when no yes counts has given up its lock by asking, since the protocol knows no way back. It is followed as one that failed.
   - A `plain` program may end right after it asked to open, while Bach still waits for a key to be up. The session opens all the same.
   - After an opening a lock program has 2 seconds to leave. A new lock ends it at once, also one that some app asks for after the `lock` block was removed.
   - Whether a program fits is known for each reading of the settings apart, by a number that goes up with each. So what is found out about newly saved settings changes nothing for the lock that is on, and what the running program says about itself changes nothing for the new ones.
   - `bachctl lock take` goes by the settings of that moment. When they have no `lock` block, Bach's own lock comes. It also takes a lock that some app holds while there is no `lock` block; nothing else touches that one.
   - With `restarts 0`, a program that is known not to fit before the lock still gives way to Bach's own, where that may stand in. That is the first start and no restart.

## Consequences

- Nothing in Bach changes yet. The next step adds the `lock` block to the settings and has `bach-core` follow these rules. Until then ADR 0173 holds as it is.
- 46 unit tests check the rules one by one. A random test sends the locker up to 200 events at a time and keeps books of its own: an opening needs a yes that its books call good, there is never a second lock program or guard, no program is ended twice, the program that comes is the right one for what happened so far, no lock gets more restarts than its settings say, and at the end a person gets back in with `bachctl lock take` from whatever state the events led to. 39 planted bugs, each caught.
- INV-13 (a locked session never shows the desktop) now has a part in the model: which events may open.
- RFC 0055's tests L.40 and L.56 say more exactly what they expect, from the last review of the RFC. A session that is handed over now compares the clocks once more after the person's profile ran, so a sleep during a slow profile also brings the login back.

## In plain words

When the screen lock crashes today, the session stays locked and black, and you have to repair it from another console. Bach will start the lock again by itself. This page fixes how often and in which order, and above all what may open the session: only a yes to this very lock, given after the last sleep, while you sit in front of it. A crash is never a yes. For now these are only the rules, with many tests. The next step makes Bach follow them.
