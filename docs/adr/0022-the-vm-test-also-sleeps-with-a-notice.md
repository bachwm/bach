# 0022: The VM test also sleeps with a notice from a stand-in logind

Status: Accepted, partly superseded by 0100 (the second VM starts with two screens and loses one on the way into the sleep)

## Context

ADR 0019 gave Bach its rules for a sleep that logind announces: switch every screen off, then let go of the lock that makes logind wait; after the wake-up notice, start afresh and take a new lock. The tests of ADR 0019 send the notices over a private bus, but nothing sleeps there, and the display is a recorder. The VM test of ADR 0021 really sleeps, but nobody announces that sleep.

So one thing was still unproven from end to end: that the screens of a real kernel are off at the moment Bach lets the sleep go ahead, and that Bach comes back from a sleep it was told about.

The test VM has no logind, and should not get one: logind needs systemd as the first program, and the guest of ADR 0010 runs one program and ends.

Building this showed one more limit, written into ADR 0021: a test VM can sleep only once.

## Decision

- **A second VM runs the announced sleep.** `cargo xtask vm-test` starts two VMs, one after the other. The first is the one of ADR 0021. The second lights one screen, sleeps once with a notice, and ends. Each VM gives its own verdict, and the test passes only if both pass. Each VM also gets its own 8 minutes, its own process group and its own report file, as ADR 0021 says for one VM.
- **A stand-in for logind lives in `xtask`.** It takes logind's name on a bus, answers the one request Bach makes (`Inhibit`) with a lock, sees when Bach lets go of that lock, and sends the sleep and wake-up notices when the test says so. It answers only at logind's own path and interface and refuses the request anywhere else, as logind would. For each request it notes how many notices it had sent by then, and for each lock the moment it was let go. It holds no rule of Bach's: it only speaks logind's side. The checks of what Bach did with it sit beside it and are tested there.
- **`xtask` may use `zbus`.** The stand-in has to hand a file descriptor over the bus, which no command-line tool can do. `zbus` is already in the lock file for `bach-core` (ADR 0019), so no new crate is downloaded. `architecture/dependencies.toml` now allows it for `xtask`.
- **The bus is a private `dbus-daemon` in the guest's memory.** The guest writes a four-line configuration for it and copies the program into the root folder in memory, as ADR 0021 does for the others. bach-core is given that bus as its system bus. The bus and the stand-in start before the sleep.
- **The run checks five things in order.**
  1. Bach lights its screen and asks the stand-in to wait for it before a sleep (what: sleep, how: delay). It has to keep that lock until the notice, and must not ask for a second one. A lock let go early would pass every later check by luck, because logind would no longer wait for the screens.
  2. The stand-in announces a sleep. Bach has to let go of the lock within 5 seconds, which is how long the real logind waits by default. The 5 seconds count from the moment the notice is sent, and a lock let go before that moment fails the check, however shortly before.
  3. At that moment the guest reads the kernel's display state. No CRTC may be running and no connector may be routed. This is the check the earlier tests could not make.
  4. The VM sleeps for real, as in ADR 0021, and has to have slept at least 2 seconds.
  5. Between the two notices Bach must not ask for a new lock: ADR 0019 forbids it, because a new lock holds up the sleep that is under way. Then the stand-in announces the wake-up. The screen has to be lit again, Bach has to ask for a new lock after that notice, and it must keep that lock.
- **Bach's own output is checked too.** It has to say that it listens to logind, show a screen lit twice, and end cleanly. It must not say that the machine slept without a notice, that the wake-up notice was missing, that it lost logind, or that the wait was refused.
- **The stand-in and the checks have unit tests of their own**, on a private bus on the host. For the stand-in: the lock and its release, one lock per request, both notices, a request it cannot read, a request to the wrong path or interface, a bus that does not start, a bus that starts but never says its address (given up after 10 seconds), and a bus that is stopped when the test lets go of it, also when the test fails halfway. For the checks: a client that keeps the rules passes, and a client that breaks one rule fails that check: a lock let go before the notice (at once, or between the first check and the notice), a second lock, the wrong kind of lock, a lock kept too long, a new lock taken before the wake-up notice, no new lock after it, and a new lock let go at once.

## Consequences

- With the switch-off before the sleep removed from Bach on purpose, the VM test fails at check 3. With the new lock after the wake-up removed, it fails at check 5. With the fresh start after the wake-up removed, the screen stays dark and it fails at check 5. With the first lock let go right after Bach took it, it fails at check 1. With a new lock taken at the sleep notice, it fails at check 5.
- **Two stand-ins for logind exist.** The tests of `bach-core` have their own, with moods the VM does not need: it can refuse, stall, leave and vanish. They are test code on both sides and share nothing with Bach's listener, so neither can hide a fault of it.
- The VM test needs `dbus-daemon` in the guest. The guest sees the host's programs, and the tests of `bach-core` already need it.
- The VM test takes about 35 seconds longer without KVM, most of it the second start of the kernel. At worst, with both VMs hanging, it takes 16 minutes before it fails, which is inside the 30 minutes a CI job may take.
- **Building this found a fault in Bach.** Around a sleep, the kernel of the VM switches consoles. Bach could get the return from that switch before its next timer tick, light the screen, then find the sleep on the clocks and light it once more. ADR 0020 now reads the clocks at the return.
- **And three faults in the test guest.** After the wake-up the kernel's module loader hung, and with it any program that made the kernel look for a module. `kill` was not copied into memory, so a failed run could not stop bach-core. Both are fixed in ADR 0021's PR. A failed run also blamed the wrong ending, which is fixed here.
- The sleep that nobody announces has woken under KVM on the CI machine. The announced sleep under KVM is unproven until CI has run on this change. Hibernate is not tested in the VM at all.

## In plain words

Bach promises to switch the screens off before the machine sleeps. logind asks every program "may I sleep now?", and Bach answers only after the screens are off. Until now that was tested with a recorder, not with a kernel.

Now the test starts a second VM. Inside it a small program plays logind. It says "the machine is about to sleep". The test waits until Bach says "go ahead", and at that very moment asks the kernel: is any screen still on? Then the VM really sleeps and wakes. The pretend logind says "we are awake", and the test checks that the screen is lit again and that Bach is ready for the next sleep.

Why a second VM? The test VM can sleep only once. After it wakes, its firmware forgets to switch the power controls back on, so a second sleep ends at once.
