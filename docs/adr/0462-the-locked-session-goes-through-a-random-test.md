# 0462: The locked session goes through a random test, every night with new seeds

Status: Accepted

## Context

Every rule of the lock has tests of its own, and each of them goes through one thing at a time: the lock program crashes, or the computer sleeps, or a monitor goes. The faults that were found late came from two things at once. A Shift that was held while the lock appeared stayed "pressed" for it. A yes that was said while another console was shown was still waiting to be read when Bach got the display back.

RFC 0055 asks for a test that lets such things happen in a random order (L.46). The rules of the lock program's life have one already (`bach-test`, ADR 0381), but it knows no app, no key and no picture.

## Decision

1. **The test drives Bach's real Wayland server with the real life of the lock around it** (`crates/bach-core/src/wayland/restless.rs`). Real are the server, the rules of `bach-model`, and all that starts, tells and ends the programs. Played by the test are the programs: lock programs of each contract, the guard, an app with windows, a launcher, a window manager, and strangers that want the lock. They all speak over real sockets.
2. **About thirty kinds of things happen, in an order that a seed decides.** Keys of three keyboards, with Bach's own chords, the volume key and a keyboard that goes; the pointer; monitors that come, go, change their size and take each other's place; all screens dark; the display away and back; a sleep and the wake-up; a lock program or a guard that crashes, stands still, is late or draws nothing; yeses that do not count; wrong passwords; `bachctl lock take`, with a program and without; saved settings and other keyboard layouts; a starter that refuses; strangers that ask for the lock, draw and open. The session is also opened in between and locked again in each of the ways there are, sometimes by a program that no settings name.
3. **After each step the test asks what must be true at every moment.** The session is locked. Each screen shows the picture of the lock program that holds the lock, or nothing of anyone. The keys and the pointer go to that program, and it hears each key that goes down or up, each click and each turn of the wheel. No app, launcher, window manager or stranger, and no program that had the lock before, hears a key or the pointer; a window manager hears the volume key it bound, and nothing else. At most one lock program and one guard run. A lock program run by hand counts until its process has ended, or for the three seconds that Bach waits for one that hangs even after it was killed. Each restart is charged once, none is lost and none is given back while the session stays locked, also not by a sleep. No wrong password is forgotten. A program that did nothing wrong keeps the lock. The rules of `bach-model` find no flaw in themselves.
4. **Each run ends with a right yes, which must open the session,** and then the app hears its keys again and nothing of what was pressed at the lock.
5. **The quick gate runs twelve fixed seeds of 500 steps each,** which takes about five seconds. **Every night the workflow `Restless lock` runs for half an hour with a seed of its own,** and it can be started by hand for five minutes or two hours.
6. **A failure names the seed of its run, the step, and the last 80 things that happened.** `BACH_RESTLESS_AGAIN=SEED` with the same test plays that run again. The seed that a night finds is added to the fixed ones together with the repair.
7. **Whoever changes this test plants mistakes to see whether it notices them.** A random test that always passes says nothing by itself. For this one mistakes were planted in the lock by hand, one after the other. The first version noticed 9 of 30. This version notices 47 of 49. The other two change nothing that anyone could see: another check of Bach stands before each of them.
8. **When Bach gets the display back, it first hears what was said meanwhile, and only then counts the display as its own.** So a yes from the time when it was somebody else's opens nothing, whatever the order in which Bach reads it. This is how the rule of ADR 0390 was meant.

## What was left out

- **The screens, the keyboards and the graphics card themselves.** What the test looks at is what the server hands to each screen. That the screens then show it, and that a real keyboard's keys arrive, stays with the VM test (`--locked`, `--unused`). An hour of random things in the VM, with devices that have odd names, is still to come.
- **A list of the planted mistakes that CI plants each night,** as `cargo xtask plant-bugs` does for the model. The mistakes worth keeping have a test of their own already.
- **`proptest`,** which finds the shortest failing run by itself. `bach-core` does not have it, and 500 steps with the last 80 written down were short enough to understand every stop so far.

## Consequences

- One of the CI machine's ordinary runners is busy for half an hour each night.
- A new way to reach the locked session, such as another kind of input, belongs into this test as one more thing that happens and one more listener that must hear nothing.
- A red `Restless lock` is a fault of the lock until somebody has understood it.

## In plain words

Bach's lock now goes through a stress test. A program throws things at the locked session in a random order: keys, clicks, monitors plugged in and pulled out, sleeps, crashes of the lock screen, wrong passwords, other programs that try to grab the lock. After each of them it checks that the session is still locked, that no app heard a key, and that the screens show nothing but the lock. At the end the right password must open it.

A short version runs with every change. A long one runs every night on the CI machine with a new random order each time, so it keeps looking for a hole we have not thought of.

To see whether this test is any good, I broke the lock on purpose in 49 ways. It noticed 47, and the other two change nothing anyone could see.
