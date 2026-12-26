# 0021: The VM test puts the VM to sleep

Status: Accepted

## Context

ADR 0019 and ADR 0020 gave Bach its rules for sleep, and both end with the same admission: nothing has put a machine to sleep. The tests so far set a time asleep by hand or send notices over a private bus. Whether Bach survives a real sleep of a real kernel, with its screens, its seat and its clocks, was unknown.

The test VM of ADR 0010 can sleep. Trying it showed four things that shape this decision.

- **Only suspend to RAM wakes up again.** The lighter sleep ("freeze") never wakes in QEMU. Suspend to RAM does: the kernel sets the VM's clock alarm, QEMU stops the VM, and the alarm wakes it.
- **The guest's files do not survive the wake-up.** In a virtme-ng VM the whole root folder is the host's, reached over a link (9p) that is dead after the wake-up. Any program that touches such a file then hangs for good and cannot even be killed. That includes starting a program, and one look at the root folder itself.
- **The guest's normal output dies with it.** A line printed after the wake-up blocks forever.
- **A power-off after the wake-up does not end QEMU.** A reset does, because virtme-ng tells QEMU to exit on a reset.

## Decision

- **The VM test ends with a run through a real sleep.** bach-core starts and lights its screen. The guest sets the clock alarm to 5 seconds and suspends the VM to RAM. After the wake-up it checks that the VM really slept: the clock that counts sleep went on at least 2 seconds further than the one that stops. Then the screen has to be lit again, and when bach-core has ended by its time limit, its output has to hold three things: the remark that the machine slept without a notice from logind, a screen lit twice since the start, and the usual clean ending with no stalled screen and no display error.
- **Nobody announces this sleep.** The guest has no logind. So this run tests the clocks of ADR 0020 from end to end, with the kernel's real clocks.
- **Before the sleep, the guest moves into a root folder in memory.** After the earlier steps, which run as before, the guest builds a small root folder on a tmpfs: itself, bach-core, seatd, `kill` for the stop signals, every file `ldd` lists for the four, libinput's data files, and a two-line list of accounts for seatd. It adds `/proc`, `/sys`, `/dev` and `/run` from outside, makes that folder its root, and starts itself again from there. From then on nothing it runs touches the host's files.
- **The kernel is told not to start its module loader any more.** When a program asks for something the kernel has no code for, such as a kind of socket, the kernel starts a helper program to load a module. That program lives on the host's files and runs outside the root folder in memory. After the wake-up it would hang, and the program that asked would wait for it for good. So before it moves into memory, the guest empties `/proc/sys/kernel/modprobe`; the kernel then answers such a request with an error at once. The test VM has no modules to load anyway.
- **bach-core in the guest is given a bus address in memory.** Otherwise its listener for logind would look for the system bus under the host's folders every few seconds, and hang there after the wake-up.
- **The verdict comes out through a second serial port.** `vm-test` gives QEMU a second serial port that writes into a file in the cache folder. The guest always writes its verdict there, and after the sleep also everything else it has to say. The host prints the file and takes passed or failed from it alone. A VM that ends without a verdict has failed.
- **After the sleep the guest ends the VM with a reset.** It cannot return to virtme-ng's own start program, which lives on the host's files.
- **A VM that does not end is stopped after 8 minutes.** A guest that hangs after the wake-up can neither be killed from inside nor say anything. So `vm-test` waits at most 8 minutes for one VM; a good run takes under 2 minutes even without KVM. Then it stops the VM, still prints what the guest wrote up to then, and the test has failed. The time to build the kernel is not part of the 8 minutes.
- **The VM runs in a process group of its own, and the kernel stops the whole group at once.** `vm-test` starts a small shell as the leader of a new process group, and that shell starts virtme-ng, which starts QEMU. To stop the VM, one kill signal goes to the group. The kernel delivers it to every member in one step, so no program can slip away by starting another, and no list of process numbers is ever built that could have gone stale. Process numbers are read from `/proc` only to see that the group is empty afterwards. If it is not, the test says so.
- **The VM dies with `vm-test`.** A group of its own no longer gets Ctrl+C from the terminal. So the shell holds one end of a pipe whose other end only `vm-test` holds, and a watcher in the group waits on it. When `vm-test` ends for any reason, by Ctrl+C, by a cancelled CI job or by a kill, the pipe closes and the watcher kills the group. The VM's input is `/dev/null`.
- **The group is emptied at every end of a VM run, not only after the 8 minutes.** virtme-ng can end, or be killed, and leave QEMU running. So `vm-test` does not collect the shell when it ends. It sees in `/proc` that the shell has ended, and while the shell is not yet collected, its number, which is also the group's, cannot be given to anyone else. Then `vm-test` closes the pipe, the watcher kills the group, and `vm-test` waits until the group is empty. Only then does it collect the shell and take virtme-ng's exit code from it. If the group is still there after 5 seconds, `vm-test` sends the kill signal to the group itself, and if that does not empty it either, the test fails and says so.
- **The file of the second serial port is locked while its run lives, and removed when the run ends.** Each run makes its own file, `report-<its number>-<a count>.log`, and holds a lock on it. The file is removed when the run ends, whether it passed, failed or broke off with an error. A run that was killed leaves its file behind without a lock. So before a run makes its file, it removes every report file in the cache folder that nobody holds locked, and leaves the locked ones alone. Both happen under one short lock of their own (`reports.lock`), so two runs never judge each other's new file. The cache folder's path is checked before anything is written: QEMU would misread a comma or a quote in it.
- **No new kernel option and no new dependency.** The pinned kernel already has suspend and the clock alarm. The guest needs `ldd` and `mount`, which every Linux has.

## Consequences

- With the real clocks disconnected from the driver on purpose, the VM test fails. That one line had no test before.
- **The kernel switches consoles around a sleep.** It moves to a console of its own before it suspends and comes back after. Through seatd, Bach sees that as a switch away and back (ADR 0018), and looks for its input devices again. That look is what touched the root folder and hung in the first attempts. Real machines with seatd will show the same switch.
- **A test VM can sleep only once.** After the wake-up, the VM's firmware does not switch the chipset's power controls back on (the two registers of QEMU's q35 board that say where they are and that they are enabled read zero). The kernel then believes every later sleep is over at once. Also, the udevd that hangs on the host's files cannot be frozen, and the kernel refuses to sleep while a program cannot be frozen. So a second sleep needs a second VM.
- **A sleep that logind announces is still untested in the VM.** That needs a stand-in for logind in the guest, with a bus, and comes in a later PR.
- **Sleep under KVM is unproven until CI has run.** This was built in a VM without KVM. If the CI machine's KVM does not wake the VM, the VM test job will show it.
- The VM test takes about 25 seconds longer.
- A new program for the sleep run has to be added to the list of what is copied into memory. If it is forgotten, the run fails before the sleep, at the start of that program.
- udevd stays on the host's files and hangs after the wake-up. Nothing waits for it, and the reset ends it.

## In plain words

Until now Bach's sleep rules were tested with pretend sleeps. Now the test VM really goes to sleep for 5 seconds and wakes up by its own alarm clock, with Bach running and a screen lit.

One thing made this hard. The VM borrows all its files from the host, and that link breaks when the VM wakes up. A program that touches a file after that freezes forever. So before the sleep, the test copies the few programs it needs into memory and continues from there. It also reports its result through a separate wire, because the normal output breaks too.

What the test proves: nobody told Bach about the sleep, Bach noticed it by the kernel's clocks, started afresh, lit the screen again, and ended without an error.
