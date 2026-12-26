# 0204: A thousand restarts of the window manager in the VM

Status: Accepted

## Context

ADR 0201 to 0203 brought the test window manager and the VM runs T7.01 to T7.07. The last of the roadmap's VM tests is T7.08: the window manager is restarted 1,000 times, and no application may be lost and nothing may leak. ADR 0014 says that restarts never disturb applications. Each restart makes Bach end a program through its starter, open a new connection pair, start a new program, take a new client as its window manager and drop the old one (ADR 0191, 0198), so a handle, a thread, a process or memory kept by any of those steps adds up over a thousand restarts.

A thousand restarts take minutes, longer than any of the six VMs takes now. Run inside `--managed`, they would make that VM the one every VM test waits for.

## Decision

1. **T7.08 is a seventh VM part, `--restarts`**, with a Bach of its own and two app windows. The cap of five VMs at once stays (ADR 0182); the seventh starts as soon as one of the first five ends.
2. **The test window manager runs with `--quiet`** and its `--report` file. After one restart to warm up, the test records Bach's and its starter's open handles, threads and resident memory, then restarts the window manager with `bachctl wm restart`: 1,000 times when the VM test runs on `main` after a merge or is started by hand from Actions (the host sets `BACH_VM_THOUSAND_RESTARTS`, which reaches the guest as `--thousand-restarts`), and 100 times on a pull request and while a bug is planted. After each restart it waits until `bachctl wm` names a new process in control and the new window manager has written what it was told to its report, looking every 10 milliseconds. Both apps must be answered after every hundredth restart and after the last. The first run in CI took 207 seconds for 1,000 restarts, 206 milliseconds each, which made the VM job of a pull request about two minutes longer; 100 take about 21 seconds.
3. **After the last restart nothing may have leaked:**
   - Bach and its starter hold the same number of handles and run the same number of threads as before the restarts;
   - the resident memory of each has grown by at most 1,024 kB, the margin of the long run (ADR 0046);
   - the starter runs one program, the window manager now in control;
   - no process that Bach or its starter started is left unreaped after 2 seconds;
   - the window managers said what they were told exactly two times more than the restarts, every one after the first was told both windows and the screen, and none was told anything during an open round (ADR 0203);
   - a process that cannot be read, other than one that has just ended, fails the run, so that an incomplete look never passes.
4. **The test says how long the restarts took**, in all and each, so that a slow down is seen in the log.
5. **A planted VM bug** must make the run fail: Bach keeps its own copy of the window manager's end of the connection after starting it.

## Consequences

- `xtask/src/guest.rs`: `Part::Restarts`. `xtask/src/guest/managed.rs`: the run, and readers of `/proc/PID/status`, `/proc/PID/fd` and `/proc/PID/stat`, with tests.
- The VM job of a pull request grows by about 20 seconds; the one after a merge to `main` by about 3.5 minutes. A leak of something per restart shows in 100 restarts too; a slow one may show only in 1,000, after the merge.
- A planted bug runs 100 restarts, so `plant-vm-bugs` stays short.
- `.github/workflows/ci.yml` sets `BACH_VM_THOUSAND_RESTARTS` on every run that is not for a pull request.
- The memory of the window manager itself is not looked at: each one lives for a fraction of a second.

## In plain words

The VM test now restarts the window manager a thousand times in a row while two apps are open: after each merge to `main`, and a hundred times on each pull request, so that the pull request checks stay quick. Both apps must still answer, and Bach must hold no more files, threads or processes than before the thousand restarts, and only a little more memory. This runs in a seventh VM of its own, so the other runs do not wait for it.
