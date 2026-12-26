# 0113: A planted VM bug stops the VM test at its first problem

Status: Accepted

## Context

ADR 0112 lets a pull request plant only the VM bugs of the files it changes. Most of the bugs sit in `adapter/driver.rs` (26) and `backend/tty.rs` (21), which most display work changes, so those pull requests still plant about 50 bugs. Each costs about 80 seconds on the CI machine, and the VM test goes on through all its runs after one has found the planted fault, only to report it at the end. So each bug should stop the test at the run that catches it.

## Decision

- **When it plants a bug, `cargo xtask plant-vm-bugs` runs the VM test so that it stops at the first run that finds a problem.** It sets `BACH_VM_FIRST_PROBLEM` for `cargo xtask vm-test`, which then hands the guest `--first-problem`. After each of its runs the guest's check returns at once with the problems found so far (`guest::enough`). A failure of the first VM already skips the second, as before.
- **No bug names its run.** Stopping at the first problem reaches the same point without a list that would have to follow every reordering of the runs.
- **The verdict is unchanged** (ADR 0024): a bug is caught when the failure line holds its `says`. Since the line now holds only the problems up to the first run that found any, a bug that broke an earlier run in another way is now reported as failing another way. That is stricter, and the list's `says` must name what the bug breaks first.
- **`cargo xtask vm-test` without the variable**, as CI's own "VM test" job and a person run it, goes through every run and reports every problem, as before.

## Consequences

- A bug caught in an early run no longer pays for the later ones; how much this saves depends on where each bug is caught, and is measured on the CI machine's first run of the parts after the merge.
- The check before any bug is planted also runs with the variable; it must pass anyway, so nothing changes for it.
- Building Bach again with each bug and booting the VM still cost the same.

## In plain words

When the check breaks Bach on purpose, the VM test used to carry on through all its steps even after it had already caught the break, and only then report it. Now it stops at the step that caught it. The normal VM test on every pull request still does every step.
