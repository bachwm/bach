# 0182: The VM test runs in five VMs side by side

Status: Accepted

## Context

The checks of an ordinary pull request should take less than three minutes. `cargo xtask vm-test` took about 3 minutes 10 seconds on the CI machine: 2 minutes 35 seconds in the first VM and 32 seconds in the second. Most of the first VM is waiting that cannot be made shorter without testing less: grace periods of 6 and 9 seconds, the 15-second trial of `bachctl output`, a sleep of 5 seconds, and starting Bach again and again. The runs wait one after another.

Most runs set up what they need themselves: they plug the screens they need, forget the remembered layouts and write their own settings file. Only a few hand something to the next: the settings Bach keeps at the first start are what a broken settings file must bring back, and a change kept with `bachctl` is what a restart must bring back.

The `bach-vm-ci` container on the CI machine has 12 GiB of memory for its four runners, and each VM takes 2 GiB.

## Decision

- **The runs of the VM test are split into five parts, each in a VM of its own.** The guest is told its part with one word:
  - `--plugging`: Bach where no seat answers, the long first run (plugging, the app, `bachctl`, screens off and on, VT switches, the card going away and coming back, the stalled seat), and Bach with no card.
  - `--settings`: a short start that must keep a copy of its settings, then the broken settings file that must bring that copy back, the 9-second grace period with the lock held on the copy, and the start that must find the two screens where they sat.
  - `--commanded`: `bachctl output`, keep and revert, and the start again with the kept change and in safe mode.
  - `--sleep`: the monitor settings runs (scale, turn and flip, names, mirror, mode, position and screen off, saving the file while Bach runs, drawing with the GPU), then the sleep that nobody announces, from memory.
  - `--announced`: the sleep that the stand-in logind announces, as before.
- **The settings part starts with a short run of its own** that must keep a copy of the first settings file. It stands in for the long first run, which now runs in another VM.
- **Each VM starts with the screens every VM starts with**, the second and third plugged in. The settings, commanded and sleep parts unplug the third first, as the runs before them used to leave it.
- **All five VMs start at the same time**, and the test waits for all of them. Each VM's report is printed after all have ended, one VM after another in the order above. Every VM that failed is named on one failure line: `the VM test failed: ` followed by each failed VM's word and its problems, as in `--settings: ...; --sleep: ...`.
- **No more than five VMs run at once on one machine.** A VM takes one of five slot files in the VM cache folder, `vm-slot-N.lock`, with a lock, before it starts, and waits for a free slot up to 30 minutes. With 2 GiB each this keeps the VMs within 10 GiB of the container's 12 GiB, however many jobs run. The long run's VM takes a slot too.
- **When a bug is planted, the parts run one after another** and the test stops at the first part that finds a problem, as ADR 0113 asks. Planting therefore takes one slot at a time.

## Consequences

- The VM test is expected to take about one minute on the CI machine when it has the slots to itself: the longest part, about 45 seconds, plus starting the VMs. This is measured on the CI machine's first run.
- When two pull requests run the VM test at the same moment, their ten VMs share five slots and each test takes longer. A larger memory limit for `bach-vm-ci` with more slots would remove that wait.
- A planted bug's run of the VM test boots five VMs instead of two, so it takes a few seconds longer when the bug is caught late.
- The settings part's first run is a short one, so a fault that only shows after the long first run's steps would no longer reach the settings runs. None of them depends on those steps.

## In plain words

The VM test spent most of its three minutes waiting: for grace periods, a 15-second trial, a sleep. Each wait came after the one before. Now the test is split into five VMs that run at the same time, so the waits overlap, and the test should take about a minute. To keep the CI machine from running out of memory when several pull requests test at once, at most five VMs run on it at a time; the others wait for a free place.
