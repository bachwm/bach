# 0717: `bach-power` dims the laptop's screen on battery

Status: Accepted. Supersedes in part 0501 (rule 3) and 0715 (rule 2): one more setting.

## Context

The light behind the built-in screen is one of the larger things that a laptop with little to do spends its battery on. Linux offers it as a number in `/sys/class/backlight/NAME/brightness`, from 0 to `max_brightness`, and only root may write it. systemd's logind does it for whoever sits at the computer, with `SetBrightness` and without a password, as long as that session is the one in front. Monitors on a cable are not among these devices.

A person who wants a darker screen on battery has to press the brightness keys each time the charger is pulled or plugged in.

## Decision

1. **One setting in `power.kdl`,** `dim-on-battery-to`, a percentage of the full brightness from 0 to 99. 0 is never, and that is what counts without the line. There is none for the charger: there the screen is as bright as the person left it.
2. **It only makes the screen darker.** One that is below the percentage already stays as it is, and none goes down to 0, which on some computers is black.
3. **With the charger back, the screen is as bright as before,** unless the brightness is no longer the one that `bach-power` set. Then the person chose it, and it stays. The same counts when the setting goes away.
4. **`bach-power` asks logind,** for every device in `/sys/class/backlight`. `bach-core` has no part in it: this belongs to the battery, like everything else in `power.kdl`, and changes nothing about a monitor's place or mode. When logind refuses, for example while another user is in front, `bach-power` writes the reason once and tries again every minute. Each device stands for itself: one that cannot be set holds no other up, and the next try leaves those alone that were set already.
5. **`bach-power works` has one more line** (ADR 0714): `backlight`, with `yes` or `none`.
6. **The page "Power" has a row for it** beside the warnings about the battery, which a computer without such a screen does not show. `bachctl doctor` says that Linux finds a screen that can be dimmed, and warns when `power.kdl` dims it and Linux offers nothing to dim.

## Consequences

- The percentage is the one of the number that Linux takes. How bright 50 % looks depends on the computer.
- The brightness from before is known only while `bach-power` runs. systemd keeps the brightness over a restart, so a laptop that was shut down on battery starts with the darker screen, also on the charger, until somebody turns it up.
- **Left out:** logind writes the brightness, but its answer takes more than five seconds. `bach-power` then takes the darker screen for the person's own and does not make it brighter again.
- **Tests.** When it is dimmed: `rules.rs`. What brightness it gets and gets back: `backlight.rs`. The whole program with a stand-in for logind on a real bus: `crates/bach-power/tests/bach.rs`. The doctor and the page each have their own.

## In plain words

Your laptop can now make its screen darker by itself when you pull out the charger, for example to 70 %. When you plug it in again, the screen is as bright as it was. If you change the brightness yourself in between, Bach leaves it as you set it.

It works for the laptop's own screen, not for monitors on a cable. Without the setting nothing changes.
