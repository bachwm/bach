# 0112: A pull request plants only the VM bugs of the files it changes

Status: Superseded by 0652

## Context

ADR 0103 runs the planted VM bugs in four parts, and on a pull request whenever the VM test, its build or any file a bug is planted in changes. Then every bug of `vm/planted-bugs.toml` is planted. The list has grown to 77 bugs; one costs about 80 seconds on the CI machine (Bach is built again with the bug, the VM boots, the test runs until it fails), so each part takes about 30 minutes, and longer when the parts wait for the CI machine's VM runners. That is too long, so a pull request plants only the bugs of the files it changes.

## Decision

- **A pull request plants the bugs it can affect.** These are the bugs whose file the pull request changes, and the bugs it adds to the list or changes there. CI runs a pull request merged with `main`, so the second kind is found by comparing that merged list with `main`'s list as the event names it (its base commit): an entry of the merged list that is not, by every field, in `main`'s list. A bug `main` has as it is runs only when the rest says so, and a bug `main` renamed while the pull request changed it is found under its new name. `cargo xtask plant-vm-bugs --needed CHANGED BASE` reads the changed files (as `git diff --name-only --no-renames -z BASE...HEAD` lists them) and `main`'s list, says on its standard error which bugs it chose, and answers `needed=true` when it chose any.
- **Every bug, when the planting itself or every build of Bach changes:** `vm/kernel.config`, `xtask/Cargo.toml`, `xtask/src/lib.rs`, `xtask/src/main.rs`, `xtask/src/plant.rs`, `xtask/src/plant_vm.rs`, the workflow, `.github/local-prepare.sh`, `.github/planted-vm-bugs-changed.sh`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/` and `vendor/`.
- **A change to the VM test's own code alone** (`guest.rs`, `vm.rs`, `logind.rs`, `probe.rs`) plants only the bugs chosen by the first rule. Whether it left the test blind to an older bug is found by the nightly run.
- **The parts deal out only the chosen bugs.** `cargo xtask plant-vm-bugs --part K/N CHANGED BASE` makes the same choice and takes every N-th of the chosen bugs; a part with none passes at once, without the check that the VM test passes with no bug. Without CHANGED and BASE, as at night and when started by hand, a part takes from the whole list, as before.
- **`.github/planted-vm-bugs-changed.sh BASE HEAD DIR`** writes the two files for the workflow: the changed files, and the list at the base commit. The list file is empty only when `git ls-tree` finds no list there; a list that is there and cannot be read fails the step. The workflow starts for every file that plants every bug; a test reads its `paths` and checks that.
- **Every night the whole list is still planted on `main`** (ADR 0103).

## Consequences

- A pull request that touches no file of a planted bug and nothing of the planting, such as M5's work on Wayland clients, no longer runs the parts at all.
- The gain is uneven, because the bugs are: 26 sit in `adapter/driver.rs` and 21 in `backend/tty.rs`. A pull request that changes either of those still plants many of them; one that changes both plants 47 or more, about 20 minutes instead of 30.
- A change to the VM test that makes it blind to an old bug in a file the pull request did not touch reaches `main` and is found by the next night's run, not before the merge.
- A bug whose code moves to another file must move with it in the list (the quick gate's check that every `find` occurs once in its file already makes sure of that).

## In plain words

The check that breaks Bach on purpose and makes sure the VM test notices took about half an hour on every pull request that came near the display code, because it tried all 77 breaks every time. Now a pull request tries only the breaks that sit in files it changed, plus the breaks it adds or edits. All 77 still run every night on the main branch.

Example: a pull request that only changes the GPU drawing file tries the one break in that file, a minute or two, instead of all 77. A pull request that changes the screen driver still tries its 26 breaks.
