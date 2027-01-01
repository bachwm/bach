# 0721: The settings say what closing the lid does beside another monitor

Status: Accepted. Supersedes in part 0713 (rules 1, 2 and 5) and 0715 (rule 2).

## Context

The two settings of ADR 0713 for a closed lid count only while no other monitor is plugged in. Beside one the laptop always stays awake, as logind does by itself. Someone who leaves the desk and closes the lid, with the monitors still plugged in, leaves a computer that runs on.

logind has a setting for it, `HandleLidSwitchDocked`. It needs an administrator, counts for everybody on the computer, and does not count at all once Bach holds logind's lock for the lid.

## Decision

1. **A third setting in `config.kdl`: `lid-closed-with-monitors sleep|stay-awake`.** While another monitor is plugged in, it alone says what closing the lid does, on battery and on the charger. What counts as plugged in stays as in rule 5 of ADR 0713.
2. **When one of the three lines is there, Bach takes the lid.** A missing line counts as `sleep` without another monitor and as `stay-awake` beside one. So nobody who has the two older lines notices a change, and without all three logind decides as before.
3. **Beside a monitor the closing counts, not the closed lid.** Without a monitor nobody can use a computer whose lid is closed, so it goes to sleep again half a minute after something woke it (rule 6 of ADR 0713). Beside one somebody can: they woke it with the keyboard on the desk. So Bach asks for a sleep there only after the lid went from open to closed.
   - It asks 5 seconds after that, and again every 30 seconds, because a program may block the sleep for a while. It stops when the computer wakes up, comes back from another console or gets new settings, when the lid opens and when the monitor goes.
   - A lid that Bach finds closed at its start was not closed just now. Neither was one of which it hears in the first 5 seconds after its start, a wake-up or the way back from another console: after the last two the kernel reports only then that the lid was closed in the meantime.
   - A monitor that is plugged in while the lid is closed puts nothing to sleep.
4. **The page "Power" shows it as a cell of its own,** "Closing the lid", with "When another screen is plugged in" below. The row for battery and charger says "When no other screen is plugged in"; the narrow window has no room for that line and leaves it out. The page no longer looks for monitors to say that the laptop stays awake beside one.

## Consequences

- The first of the three that someone sets takes the lid from logind, so the other two then show a value instead of "The system decides".
- **Left out,** because each is rare:
  - An answer for battery and one for the charger beside a monitor. A laptop at a desk is on its charger nearly always.
  - Someone who opens the lid, which wakes the computer, and closes it again within 5 seconds keeps it awake beside a monitor.
- **Tests.** Which closing asks for a sleep, at which moment and how often: `backend/lid.rs`. The settings and their template: `bach-config`. The page: `bach-settings`. In the VM test (`--unused`) the lid closes beside a monitor, and Bach must ask for the sleep.
- Not tried on a real laptop yet.

## In plain words

Closing the lid can now put your laptop to sleep also while other monitors are plugged in. You choose it on the page "Power". Without that choice it stays awake there, as before, so that you can work on the monitors with the lid closed.

After such a sleep you can wake the laptop with the keyboard on your desk and go on working with the lid closed. It goes to sleep again only when you close the lid once more.
