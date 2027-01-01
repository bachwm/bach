# 0716: `bach-power` sets the power profile for battery and charger

Status: Accepted. Supersedes in part 0501 (rule 3) and 0715 (rule 2): two more settings.

## Context

A power profile says how fast a computer may work: `power-saver`, `balanced` or `performance`. What it changes in the processor and the firmware differs from computer to computer and needs root. There are programs for that: power-profiles-daemon, tuned with its `tuned-ppd`, and TLP with its `tlp-pd`. All of them offer one interface on the system bus, `org.freedesktop.UPower.PowerProfiles`, and let whoever sits at the computer switch without a password.

The interface has one active profile and knows nothing of a profile for the battery and one for the charger. A person who wants both has to switch by hand each time.

## Decision

1. **Two settings in `power.kdl`,** `profile-on-battery` and `profile-on-charger`, each with one of the three words. What counts as "on the charger" is what ADR 0501 says, so a computer without a battery is always there.
2. **Without both, `bach-power` leaves the profile alone.** With one of them the other counts as `balanced`. Otherwise a laptop with only `profile-on-battery power-saver` would stay slow on the charger.
3. **It is set when something changes, and not in between:** when `bach-power` starts, when the charger is plugged in or pulled, and when the settings give another profile for what counts now. A profile that was chosen elsewhere, in a bar or with `powerprofilesctl`, holds until then. With `manage no`, `bach-power` sets none.
4. **It asks the program behind that interface and nobody else.** Bach has no code for any processor, needs no root and takes no new dependency. When nobody answers or the program refuses, `bach-power` writes the reason once and tries again every minute. Right after the computer started, that program can come later than the login.
5. **`bach-power works` has two more lines** (ADR 0714):

   | Line | Answers |
   |---|---|
   | `profile` | the one that is on, or `none` |
   | `profiles` | those that this computer has, with a space between them, or `none` when no program offers any or answers within a second |

6. **The page "Power" has one more row,** at its top, with a profile for battery and one for the charger. A computer without a battery has one profile. The row is grey and says so when no program offers profiles; `bachctl doctor` names the package that is missing. A profile that the computer does not have is grey in the list. The line at the top of the page names the profile that is on.
7. **`bachctl doctor` names the profile that is on.** It warns when `power.kdl` sets a profile and no program can switch it, with the package for this distribution, and when the computer does not have that profile.

## Consequences

- Nothing installs one of these programs. On Arch the package `bach` names power-profiles-daemon as optional.
- How much a profile saves is up to that program and the computer.
- A program that holds a profile for a while, as a tool for games can, loses it when the charger changes: power-profiles-daemon ends such holds as soon as somebody sets another profile.
- **Tests.** When a profile is set and when not: `rules.rs`. The whole program with a stand-in for power-profiles-daemon on a real bus: `crates/bach-power/tests/bach.rs`. The doctor and the page each have their own.

## In plain words

You can now say how fast your laptop may work on battery, and how fast on the charger. With "Power saver" on battery it is slower and quieter, and the battery lasts longer. When you plug in the charger, Bach switches back by itself.

Bach only does the switching. The work is done by a small program that many computers have already, power-profiles-daemon. When it is missing, the settings window and `bachctl doctor` say so.
