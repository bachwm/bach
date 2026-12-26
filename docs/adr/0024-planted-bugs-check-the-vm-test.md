# 0024: Planted bugs check the VM test

Status: Accepted, partly superseded by 0103 (CI runs the list in four parts side by side, on pull requests only when the VM test or a planted file changes, and every night on main) and by 0652 (it runs at night and by hand only, a rule that has an entry gets no second one, and a run without an answer no longer ends the check)

## Context

ADR 0017 keeps the model's tests honest: a list of bugs is planted in the model, one at a time, and a test has to notice each. The model is pure, so that takes seconds.

The VM test (ADR 0010, 0021, 0022) is the only test that runs the real program against a real kernel, and nothing kept it honest in the same way. While the sleep work was built, Bach was broken on purpose by hand, with a throwaway script, to see that the VM test fails: no switch-off before a sleep, no new lock after a wake-up, and so on. Each PR text reported those runs. After the PR they were gone. A later change could make the VM test go quiet about one of them and nobody would notice.

Those runs also do not fit the machine they were done on. Without KVM one run of the VM test takes over two minutes, and each bug needs one.

## Decision

- **The VM test gets a list of planted bugs of its own.** `vm/planted-bugs.toml` holds bugs in `bach-core`: a name, the file, the exact text to find, the text to put in its place, and what the VM test has to say about it (`says`). The text must occur exactly once in the file, and the file must be a plain relative path inside `crates/bach-core`.
- **A bug counts as caught only when the VM test fails the way the list says.** The tool looks for `says` in the line with which `cargo xtask vm-test` reports its failure. A VM test that passes means the bug was missed. One that fails in any other way, a build error included, is reported as that and fails the run. An empty `says` is refused, because then any failure would count.
- **`cargo xtask plant-vm-bugs` does the planting**, the way `plant-bugs` does (ADR 0017): on a copy of the sources in a folder under the build folder, with the same checks before anything is written, one run at a time. It first checks that the VM test passes in the copy with no bug planted. Then, for each bug, it plants the bug, runs `cargo xtask vm-test` in the copy, and puts the original text back.
- **Each run of the VM test is contained and limited.** It runs in a process group of its own, as a VM does in ADR 0021, with 25 minutes for the build and both VMs. When it ends or is stopped, everything it started is stopped with it.
- **The copy is built without debug information.** It is a second build of everything Bach is made of, and it counts toward each runner's build-folder limit. Without debug information it is far smaller.
- **A quick test guards the list**, as for the model: every bug's text must still occur exactly once in its file. It runs in the quick gate.
- **CI plants the whole list on the CI machine when Bach, the VM test or the list changes.** A separate job, "Planted VM bugs", runs on pull requests that touch `crates/bach-core`, `crates/bach-model`, `xtask`, `vm` or the job itself. It needs KVM to be worth running; without it the tool still works, slowly.
- **A fix for a fault the VM test found, or should have found, adds a planted bug** that undoes the fix, when the VM test can show it.

## Consequences

- The list starts with seven bugs: the five that were run by hand for the sleep work, the right of an administrator that ADR 0023 gives up, and clocks that do not show a sleep of a few seconds.
- One bug does not fit and is left out: "a sleep nobody announced starts nothing". In the VM the kernel switches consoles around a sleep, and the return from that switch lights the screen afresh anyway, so the VM test cannot tell. The driver's unit tests cover it.
- Each bug costs one build of `bach-core` and one run of the VM test, about a minute with KVM. A bug caught in the first VM ends the run there.
- The tool reads the VM test's own failure line. If that line's wording changes, the list's `says` entries have to follow, and the job fails until they do.
- The by-hand runs and their scripts are no longer needed.

## In plain words

We already break the display logic on purpose to see that its tests notice. Now we do the same one level up. A command breaks Bach itself in seven known ways, one at a time, on a copy of the code. For each, it runs the VM test and checks two things: the test fails, and it fails with the right complaint. "No switch-off before sleep" has to produce "a screen was still lit when Bach let the sleep go ahead", not just any error.

This runs on the CI machine, because each try needs a VM and the CI machine runs one in under a minute.
