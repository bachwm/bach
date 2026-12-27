# 0032: A descriptor sent over D-Bus must not reach a program started at that moment

Status: Accepted; its first rule (`bach-core` starts no program) replaced by ADR 0191; since zbus 6.9.0 descriptors arrive with the mark, and the test that showed the fault now shows that it is gone

## Context

logind hands Bach its sleep lock as a file descriptor: an open handle on a pipe. The lock is held for as long as any copy of that handle is open, in any process (ADR 0019).

A process that starts a program passes its open handles on to it, except those marked close-on-exec. So every handle is normally created with that mark.

zbus 6.6.0, the D-Bus library Bach uses, receives descriptors without the mark (`recvmsg` with no flags in its `src/runtime/io/unix.rs`). The copy that the caller takes out of an answer has the mark. The one that arrived does not, and it stays open inside the answer until the answer is dropped. Read from `/proc/self/fdinfo` in a test: while the answer was alive the process held one write end with flags `01` and one with `02000001`; after the answer was dropped, only the second.

A program started in that moment inherits the unmarked copy and holds the lock for as long as it runs.

This is how it showed. The tests of the stand-in logind (ADR 0022) failed now and then: 2 of 40 runs on `main` with 32 test threads, about 1 run in 20 once the hardware rules' tests (ADR 0031) ran beside them, and once on the CI machine. Each time the stand-in still saw a lock as held 300 ms after the test's client had let it go. A probe that lists who holds the pipe at that moment named them: shells and a `sleep 30` that other tests of the same test program had started.

For Bach itself nothing is wrong today, because `bach-core` starts no program. A compositor will start programs later. One started in that moment would hold Bach's sleep lock, and logind would then wait its whole delay (5 seconds by default) before every sleep for as long as that program lives. Any other descriptor that reaches Bach over D-Bus would be inherited the same way.

## Decision

- **`bach-core` starts no program until it receives descriptors that already carry the mark.** A lint rule in `crates/bach-core/clippy.toml` refuses `std::process::Command::new` in `bach-core`, so the quick gate fails on the first attempt. The step that first needs to start a program makes the receiving safe first, either with a socket of Bach's own that zbus reads through and that receives with `MSG_CMSG_CLOEXEC`, or with a zbus that does so, and gets its own ADR.
- **Tests whose client takes a lock inside the test program run in a test program of their own**, `xtask/tests/logind.rs`. There, starting a program and holding an answer exclude each other through one read-write lock: starting a bus takes it alone, and a client that asks for a lock holds it shared until no unmarked copy of that lock is open in the process any more. The helper checks that by reading `/proc/self/fd`, and does not assume when zbus drops the answer.
- **One test shows the fault on purpose.** It keeps an answer in hand, starts `sleep`, lets go of everything, and the stand-in still sees the lock as held. It ends the program, and the stand-in sees the lock let go. If a later zbus receives descriptors with the mark, this test fails and says that the rules above can be looked at again.
- **`bach-core`'s own bus tests stay as they are, and keep a small risk of the same random failure.** Each starts one bus beside Bach's client, which is the one place the lint is told to expect. There the receiving happens inside Bach's own code, so a test cannot put a lock around it. A bus started in the wrong moment can hold a test's lock until that bus's own test ends. Those tests wait 10 seconds for a lock to be let go, and the whole suite usually runs for about 5, so normally this delays a test and does not fail it. That is a measurement and not a bound: on a loaded machine a bus can live longer than 10 seconds, and then the waiting test fails. No such failure was seen, and none was looked for beyond the runs below. Running these 22 tests one at a time would close it, at 21 seconds instead of 8 in every quick gate; receiving descriptors with the mark closes it for good, and is the fix this ADR asks for before Bach starts programs.

## Consequences

- The stand-in's side was never the problem: it creates the pipe with the mark, and it only sends descriptors. So the VM test, where `bach-core` is the client and starts nothing, is not affected.
- `xtask`'s library tests no longer receive any descriptor over D-Bus. Four tests of the stand-in stay there (starting and stopping its bus, and the arithmetic of the delay). Fourteen moved, unchanged in what they assert, and one is new.
- Numbers, in the cloud container with 4 cores. The moved tests without the read-write lock: 3 of 150 runs failed, in the same two tests as before. With it: 0 of 271 runs. `xtask`'s library tests after the move: 0 of 193 runs, where about 1 in 20 failed before.
- Starting programs from `bach-core` now has a precondition that costs work: a socket of Bach's own for zbus needs an asynchronous reader and probably two more direct dependencies. That belongs to the milestone that first starts a program.
- Whether zbus as released by its authors has the same gap was not checked, only the pinned 6.6.0 in this repository's lock file. Nothing was reported to them.

## In plain words

Bach asks the system to wait before a sleep by holding a small open handle. If the handle is open anywhere, the system waits.

When that handle arrives in the mail, there is a short moment where it lies on the table unprotected. A program that Bach starts in exactly that moment walks off with a copy and never gives it back. The system would then wait 5 seconds before every sleep, for nothing.

Bach starts no programs yet, so this cannot happen today, and a check now stops anyone from adding that by accident. The day Bach has to start programs, the handle must first be made to arrive already protected.

We found this because a few tests failed about once in 20 runs. In the tests, other tests were the programs being started at the wrong moment. Those tests now run on their own, with a rule that nothing is started while a handle is on the table, and one new test shows the fault on purpose.
