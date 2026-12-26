# 0459: A lock program that speaks `guarded 1` is not run by hand

Status: Accepted; makes rule 7 of 0385 final

## Context

`bachctl lock take PROGRAM` runs a lock program in the person's terminal and gives it the lock (ADR 0385). It takes only programs with the contract `plain`, which check the password themselves. RFC 0055 promised the same for `guarded 1`, where the program only draws and Bach's guard checks the password.

It was built, and two rounds of review found the same kind of fault again and again. The guard has to start before the lock may change hands, and in that time everything else can happen: the program before ends, opens the session or is started again, the guard fails, another request comes, the machine sleeps. Each needed a rule and tests of its own, in the one part of Bach where a mistake costs most.

What it was for is rare: an author who wants to see what their program writes at a real lock.

## Decision

1. **`bachctl lock take PROGRAM` stays with `plain`.** `bachctl` refuses `--contract "guarded 1"` as before.
2. **An author tries a program that speaks `guarded 1` in two other ways,** which are both there: in a window with `cargo xtask lock-stage PROGRAM` (ADR 0399), and at the real lock by naming it in the `lock` block.
3. **To get back into a locked session nobody needs it.** `bachctl lock take` without a program starts the one of the settings with the contract it has there, or Bach's own, which uses the guard. So it also brings back a lock program that speaks `guarded 1`. With a `plain` program behind it the command works even when Bach can start nothing.

## Consequences

- The life of the lock program keeps its few rules (ADR 0381): a take ends what was there, in one step.
- When somebody needs it after all, the least that would do is a take that ends the program before at once, as with `plain`, and not one that waits for the guard first.

## In plain words

You can write your own lock screen and leave the password to Bach. To try it, open it in a window with a test command, or name it in the settings. A third way, running it by hand while the screen is locked, would have added many special cases to the part of Bach that must stay simple, so we left it out.
