# 0391: A second lock program made from the contract alone

Status: Accepted

## Context

`contracts.md` promises that anybody can write a lock screen for Bach from that page. Until now nothing showed that it is enough. The tests of ADR 0390 speak the contract too, but they are written beside Bach's side of it, with stand-ins for the guard and for PAM. So a misreading of the page could sit on both sides and no test would notice. And nothing had yet run all the pieces together: Bach, its starter, the real guard, the real checker, PAM, a lock program and a keyboard.

RFC 0055 asks for both in step 4 of its plan, and RFC 0056 calls a contract stable only after a second program uses it.

## Decision

1. **`cargo xtask guarded-lock` is a lock program that speaks `guarded 1`.** It is made from `contracts.md` and shares no code with Bach: it does not depend on any of Bach's crates, as `xtask` never does. It draws one colour with a small square for each letter, keeps the four rules for the password field (`xtask/src/guarded/field.rs`), says `well` every 4 seconds from the loop that draws, and answers `prepare` with `ready`, although Bach does not ask that yet.
2. **It leaves out what a real one needs, and says so:** it knows only the letters and numbers of a US keyboard, by their place, and it does not keep the password's memory from the swap space. It is a pattern for the talk with Bach, not for a lock screen.
3. **The VM part `--locked` gets a fourth run, with everything real.** Bach is built with `bach-guard` beside it. The VM puts `share/pam.d/bach-lock` where PAM looks for it and gives the person a password, both over the machine's own files and only inside the VM. A keyboard that the kernel makes for the test then types. The run checks in this order:
   - the lock is shown on both screens, and a second lock program is refused;
   - a wrong password is answered with `wrong 1`, and the session stays locked;
   - the guard is killed: the pair comes back, uses up one restart, and the new guard still says `wrong 1`; a second wrong password makes `wrong 2`;
   - the lock program sends `unlock_and_destroy` without being told: the session stays locked, and it is started anew;
   - it stands still: Bach notices the silence and starts it anew;
   - the right password opens, on the last start that was left, and neither a guard nor the lock program is left behind;
   - the session is locked again, the count begins anew, and the right password opens at once.

   At the end neither the black box nor what Bach printed may hold what was typed, and the black box may not name the program.
4. **Two planted VM bugs belong to it:** the count goes with the guard that is killed, and a program that stands still is never ended.

## Consequences

- Bach and the guard got nothing for the test: no word, no flag and no way around the password.
- Writing the program from the page showed one sentence that promised too much. A guard that crashes is not held against the lock program, but the pair does use up one restart, as the RFC has it. The page now says so.
- `guarded 1` stays marked as changing until `bach-lock` speaks it too.
- The run needs PAM with `pam_unix` and `pam_faillock` on the machine that runs the VM test. Every Ubuntu and Arch has them.
- The part `--locked` takes longer by the 15 seconds of silence and the waits after wrong passwords, about 40 seconds in all. It runs beside a part that takes longer still.
- Not covered in the VM: a yes that arrives while another console is shown or after a sleep. The tests of ADR 0390 have both.
- `cargo xtask lock-stage`, which shows a lock program in a window, is not built. It needs a lock in Bach's nested window first.

## In plain words

We say that somebody else could write their own lock screen for Bach by reading one page. So we did just that: a second, very plain lock screen, made from that page and nothing else. Then a virtual machine ran the whole thing for the first time with nothing faked: a keyboard typed a wrong password, then the test killed the guard, let the lock screen try to open the session by itself, and froze it. The session stayed locked each time, and only the right password opened it.
