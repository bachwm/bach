# 0023: Bach leaves the display to the seat

Status: Accepted

## Context

The seat (seatd or logind) decides which program owns the display. It gives the display to Bach when the session is on Bach's console, and takes it away when the session is switched to another one. It takes it away first and tells Bach a moment later (ADR 0018). In that moment Bach still believes the display is its own. A command it sends then fails with "permission denied", and ADR 0018 puts such a failure down to the switch.

That only held for a Bach without special rights. The kernel lets any program with the rights of an administrator (`CAP_SYS_ADMIN`) take the display ("DRM master") by itself, whenever no other program holds it. Smithay uses that: when it sees that it may, it asks for the display each time the device is activated, which the adapter does before every reset. So a Bach that runs as root took the display back by itself, inside the very moment in which the seat had taken it away.

The VM test of ADR 0021 found this. Its Bach runs as root. Around a sleep, the kernel of the VM switches to a console of its own and back. The seat takes the display away before the sleep, but Bach is frozen before it reads the notice. After the wake-up Bach's timer tick comes first: Bach sees the sleep on the clocks and resets the display. That reset took the display back, and Bach lit the screen on a console that was not its own. Then the notices arrived, and Bach lit the screen once more. The test counts how often a screen was lit, wants two, and now and then got three.

A first fix asked for the display only at the first reset after Bach had paused the device. The review showed that this only narrows the gap: after two quick switches the seat can have taken the display away again while Bach still waits for its first reset. Any request Bach makes by itself races with the seat.

## Decision

- **Bach gives up the right to take the display, before it touches the display.** Right after the seat has opened the display device for it, `bach-core --tty` removes `CAP_SYS_ADMIN` from the rights of its main thread: from the ones in force, from the ones it may switch on again, and from the ones it would pass on. That thread cannot switch the right on again while it runs.
- **From then on only the seat can give Bach the display.** Smithay finds at its first try that it may not take the display, and never tries again. A Bach started as root then behaves like a normal user's Bach: in the moment between the seat's taking and its notice, its commands fail, and ADR 0018 deals with that.
- **The seat is opened first.** A seat that libseat runs inside Bach's own process is split off when the seat is opened, and keeps its rights.
- **If the right cannot be given up, Bach does not start.** It says why and ends, as for any other failure to start.
- **A Bach without that right changes nothing.** That is every Bach started by a normal user.
- **`bach-core` may use `rustix` directly.** The call that changes a thread's rights is in a part of `rustix` that Smithay does not switch on. `rustix` is already in the lock file, so no new crate is downloaded. `architecture/dependencies.toml` now allows it for `bach-core`.
- **The VM test checks it on every run of Bach.** After each run's steps, the guest reads Bach's rights from the kernel (`/proc/<pid>/status`) and fails if the right is still there. The guest's Bach runs as root, so without this decision that check fails every time.
- **The count of lightings in the VM test stays at exactly two.** The third lighting was a fault of Bach and not of the test.

## Consequences

- In the VM, Bach's reset right after the wake-up now fails with "permission denied", the seat's notice arrives a few hundredths of a second later, and Bach lights the screen once, after the seat has given the display back.
- If the seat's notice took more than a second to arrive, that failed reset would be counted as a display error. In the VM it arrives within about a tenth of a second.
- Tests: what is given up is a small function of its own with unit tests (only that right, from all three sets, nothing when it is not held), and one test gives the right up on a thread of its own and then fails to get it back. The VM check above covers the real program.
- Only the main thread gives the right up. All display commands that need ownership are sent from it. The thread that looks at connectors only reads, and the thread that listens to logind never touches the display.
- This is not a wall around the whole process. A thread started before that moment keeps the right, and a root program that starts another program can get the right back for that one. Bach starts no program, and no other thread asks for the display. A future helper or thread that sends display commands needs a rule of its own.
- A Bach started as root keeps every other right of root. This decision is about the display only.
- Bach can no longer do other things that need this right. It does none today. If one turns up, it has to be done before the right is given up, or by a helper.

## In plain words

Say you press Ctrl+Alt+F2 to go to a text console. The system takes the screen away from Bach and then tells Bach about it. For a split second Bach does not know yet.

If Bach starts its display work afresh in that split second, it asks for the screen. For a normal user the system answers "no", and Bach waits. But root is allowed to take the screen at any time, so for a Bach running as root the answer was "yes", and Bach drew over the other console.

The test VM runs Bach as root, and that is how this showed up: after a sleep the test sometimes saw the screen lit three times and not twice.

Now Bach hands in that permission at the start and cannot take it back while it runs. After that it gets the screen only when the system gives it, no matter who started it.
