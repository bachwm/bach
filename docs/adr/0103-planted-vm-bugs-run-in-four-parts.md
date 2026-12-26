# 0103: Planted VM bugs run in four parts, when they can show something

Status: Accepted, partly superseded by 0652 (the four parts run at night and by hand, always with the whole list)

## Context

ADR 0024's job "Planted VM bugs" plants every bug of `vm/planted-bugs.toml` in `bach-core`, one at a time, and runs the whole VM test for each. The list has grown to 41 bugs, so the job runs the VM test 42 times (one more for the check without a bug) on one runner, which takes 45 to 50 minutes. A push to the pull request cancels the run and starts it again, and the M3 and M4 threads push often. The CI machine has four runners (`docs/ci/runners.md`) and KVM; three of them usually sit idle while this job runs.

## Decision

- **`cargo xtask plant-vm-bugs --part K/N` takes one part of the list.** Part K of N holds the bugs whose place in the list, counted from 0, leaves K - 1 when divided by N. So every bug is in exactly one part, the parts differ in size by at most one, and a bug added at the end of the list goes to the next part in turn. N is at most 16. Each part first checks, as ADR 0024 says, that the VM test passes in its copy with no bug planted, then plants its own bugs. A part with no bug passes. Without `--part` the command plants the whole list, or the bugs named, as before.
- **A pull request plants them only when the VM test or a planted file changes.** A first job, "Planted VM bugs needed", hands the files the pull request changes, as `git diff --name-only --no-renames -z` lists them (both names of a moved file, raw names separated by NUL), to `cargo xtask plant-vm-bugs --needed`, which answers `needed=true` when one of them is a file a listed bug is planted in, or belongs to the VM test or how it is built: `vm/`, the xtask files of the VM test and of the planting (`lib.rs`, `main.rs`, `vm.rs`, `guest.rs`, `logind.rs`, `probe.rs`, `plant.rs`, `plant_vm.rs`, `xtask/Cargo.toml`), this workflow, `.github/local-prepare.sh`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/` and `vendor/`. Otherwise the four parts are skipped. Changes to the model alone no longer start the job.
- **Every night at 01:30 UTC the whole list is planted on `main`**, in the same four parts, so that a change the rule above lets through without a run is caught by the next morning. It can also be started by hand.
- **CI runs four parts side by side.** The job becomes a matrix of four, "Planted VM bugs 1/4" to "4/4", on the `bach-local` runners, none stopping the others when one fails. Each part keeps its copy in its own runner's build folder; the kernel cache is shared under its lock, as for the VM test.

## Consequences

- A pull request that changes Bach's code outside the files the list plants into, the model, the docs or other tools no longer waits for this job. Today the list plants into `adapter.rs`, `adapter/driver.rs`, `backend/logind.rs`, `backend/trial.rs`, `backend/tty.rs`, `control.rs`, `main.rs` and `settings.rs` of `bach-core`, so most work on the display engine still runs it.
- A change that makes the VM test blind to a bug without touching any of those files is found by the nightly run on `main`, after the merge, not before.
- With four free runners the job takes about a quarter of the time, roughly 12 to 15 minutes, each part paying one extra run of the VM test without a bug.
- While the four parts run, they hold all of the CI machine's runners: another pull request's jobs wait for them. That is the same work as before, done sooner.
- A pull request now shows the deciding check and four parts in place of one check. When the parts run, all four must be green, as the one was; when they are skipped, the deciding check says why.

## In plain words

The check that breaks Bach on purpose 41 ways and makes sure the VM test notices each one used to do all 41 in a row on one of the CI machine's four workers, which took about 45 minutes. Now the 41 breaks are dealt out to all four workers, about 10 each, and they run at the same time, so the check takes about a quarter as long. And a pull request runs the check only when it changes the VM test or the code where the breaks are made; everything else is checked once a night on the main branch.
