# 0587: CI runs on GitHub's machines, and the full checks by hand

Status: Accepted. Supersedes 0103, 0183, rule 1 of 0652, and the parts about CI in 0010, 0024, 0046, 0180 and 0651.

## Context

Bach's repository is public. On a public repository anyone can open a pull request, and with a runner of our own its code would run on our computer. GitHub's own machines are thrown away after each job and cost nothing for a public repository.

They are also smaller: 4 processors and 16 GB for a public repository, 2 and 8 GB for a private one. A trial while the repository was private, on the smaller ones and without anything kept from an earlier run:

| Check | Time |
|---|---|
| WLCS, with its build | 6 minutes |
| Clippy | 3 minutes |
| The VM test | 26 minutes with the kernel to build, 7 without, and it failed both times: Bach in the VM was too slow for the test's time limits |
| The tests of `bach-core`, 2 at a time | 26 minutes |

On 4 processors, the tests of `bach-core` take 6 minutes when 24 run at a time. The trial also filled the disk, so CI builds with less debug information.

The planted bugs take about half an hour on 32 threads. They would take hours there.

## Decision

1. **Each pull request with code runs the quick gate and WLCS on GitHub's machines.** The job `CI result` says whether both passed. A pull request of documents alone runs neither (ADR 0184). The tests run 24 at a time, because most of them wait and do not count.
2. **The random test of the locked session runs there every night,** since it looks for a hole nobody thought of, and time is all it needs.
3. **Everything else is one command on a strong computer:** `scripts/full-checks.sh`. It runs Clippy, the tests, WLCS and the VM test, then half an hour of the random test and both lists of planted bugs. It goes on after a failure, says for each check whether it passed, and keeps what each one wrote. `quick` leaves out the last three.
4. **It is run before each release,** and with `quick` before a change of the display, the input, the lock, the login or the VM test is merged.
5. **Nothing of Bach's CI runs on a computer of ours,** and no runner is attached to the repository.

## Considered

- **The VM test on each pull request.** On 2 processors its time limits would have to grow until they notice less, and most changes do not touch what it shows. Whether 4 are enough has not been tried.
- **Keeping the build between runs.** It would save some minutes and needs a further action from others with a cache to look after. It can come when the wait hurts.

## Consequences

- A fault that only the VM test shows can reach `main` when nobody ran the full checks. The next run finds it, at the latest before a release.
- Nobody is told when the full checks were not run. The template for pull requests asks what was not checked.

## In plain words

GitHub checks each change by itself: the style, all tests and the suite that every Wayland server is measured with. The long checks, such as Bach in virtual computers and the ones that break Bach on purpose, are one command that a person starts on a strong computer.
