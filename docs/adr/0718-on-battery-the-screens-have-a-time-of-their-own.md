# 0718: On battery the screens have a time of their own, and the picture gets darker before they go off

Status: Accepted. Supersedes in part 0169 (rule 1: a second setting) and 0715 (rule 2: one more setting).

## Context

The screens go off after `screens-off-after-minutes` (ADR 0169), on battery as on the charger. A lit screen is one of the larger things that a laptop spends its battery on while nobody uses it, so there the time should be shorter than at a desk.

They also go off without a sign before. Whoever reads a page for some minutes finds out when the screen is black, and by then Bach has locked (ADR 0393).

## Decision

1. **A top-level setting `screens-off-on-battery-after-minutes` in `config.kdl`** takes a whole number from 0 to 1440, and 0 is never. Left out, `screens-off-after-minutes` counts on battery too. It is not in `power.kdl`, because Bach switches the screens off, also when `bach-power` does not run. `login.kdl` does not take it.
2. **Bach asks logind whether the charger is in,** as it does for the lid (ADR 0713). It asks only when the two times differ and nobody uses the computer: 40 seconds before the first of the two, and then once a minute until the screens are off or somebody uses the computer. The question has a thread and a time limit of its own, so the main loop does not wait for it. Without an answer the time for the charger counts, and Bach says so once.
3. **Half a minute before the screens go off, the picture gets darker,** within a second and to half of its brightness. Any use brings it back at once, and what holds the screens on (ADR 0170) keeps it bright. The same happens half a minute before Bach locks because nobody uses the computer. With the times that count without any settings, that one comes first. There is no setting for it.
4. **Bach draws a half transparent black over the finished picture.** It leaves the light behind the screen alone: that is the person's and `bach-power`'s (ADR 0717), and most monitors on a cable offer none that Linux could change. What another program captures of a screen or a window is not darker. Only `bachctl screenshot` is, because it copies what was sent to the monitor (ADR 0240).
5. **On the page "Power" the time stands in both columns,** in place of the cell for `screens-off-after-minutes`.

## Consequences

- Once Bach has begun to ask, each answer counts for a minute. When the charger is pulled out and the time for the battery has passed by the next answer, the screens go off at once, without the darker picture before. When it is plugged in, the next answer can come too late, and the screens still go off by the time for the battery.
- Without logind the page "Power" shows the time for the battery in grey and says that the system does not answer.
- At a lock of Bach's and at its login the picture gets darker too, half a minute before the screens go off.
- Safe mode and the nested window have no clock (ADR 0169) and so none of this.
- **Tests.** Both times, what Bach asks and when, and how dark the picture is at which moment: `backend/idle.rs`. The question itself, with a stand-in for logind on a real bus: `backend/power.rs`. The darker picture, dot by dot: `backend.rs`. In the part `--unused` of the VM test a picture of the screen must be half as bright 33 seconds after the last use as right after it. That the screens go off sooner on battery is not tried in a VM, since it would take one more minute.

## In plain words

You can now say that your laptop's screen goes dark sooner on battery than on the charger, for example after 2 minutes and after 10. Without the setting nothing changes there.

New for everybody: half a minute before the screens go dark, or before Bach locks because nobody touched the computer, the picture gets darker. If you are still reading, move the mouse, and it is as bright as before. A film that plays stays bright.
