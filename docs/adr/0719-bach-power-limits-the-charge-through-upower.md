# 0719: `bach-power` limits the charge of the battery through UPower

Status: Accepted. Supersedes in part 0501 (rule 3) and 0715 (rule 2): one more setting.

## Context

A lithium battery that is always full ages faster than one that stops at about 80 %. That matters for a laptop that stands on its charger most of the time. Many laptops can stop there, and Linux offers it for some of them as `charge_control_end_threshold` and `charge_control_start_threshold` in `/sys/class/power_supply/BAT*`. Only root may write them, and which numbers a battery takes depends on its maker.

UPower, which most distributions install with their desktops, writes these files. It has a list of the numbers that suit each computer, 75 and 80 % where nothing else is known. It keeps the choice over a restart, and asks whoever sits at the computer for no password.

## Decision

1. **One setting in `power.kdl`,** `charge-limit`, with `yes` or `no`. Without the line `bach-power` leaves the limit alone, because another program or the computer's own setup may have set one. There is no percentage to choose, since UPower takes none.
2. **`bach-power` asks UPower** with `EnableChargeThreshold`, for every battery that feeds the computer and of which UPower says that it can be limited. `bach-power` writes no file of the system and has no list of computers of its own.
3. **It asks when it starts and when the setting changes,** as for the power profile (ADR 0716), and never in between. A battery that is as the file wants it is not asked for again. When UPower refuses, or does not tell about one of its devices, `bach-power` writes the reason once and tries again every minute. The first device of which nothing is told ends the try, because the warnings of the battery wait for it. With `manage no` it asks nothing.
4. **`bach-power works` has two more lines** (ADR 0714):

   | Line | Answers |
   |---|---|
   | `limit` | `on` when every battery that can be limited is, otherwise `off`; `none` when UPower finds no way to limit one; `no upower` when it does not answer |
   | `limit-at` | the percentage at which charging stops, or `none` where UPower does not know it or two batteries differ |

5. **The page "Power" has a cell for it,** "To 80%" or "Fully", with the number that UPower names. A computer whose battery cannot be limited does not show it. When UPower does not answer, the cell is grey and says so. `bachctl doctor` tells whether the charge is limited or could be. It warns when that is not what `power.kdl` says, and when `power.kdl` says something and UPower does not answer.

## Consequences

- UPower is no dependency. Without it nothing else is missing, and `bachctl doctor` names the package.
- Which laptops can do it depends on the version of UPower. The one of Debian 13, 1.90.9, knows only batteries that have both files.
- The limit stays when `bach-power` ends or Bach is taken away, since it is UPower's. Only `charge-limit no` takes it back.
- Where one of two batteries refuses, `limit` is `off`. So `bachctl doctor` sees that with `yes` and not with `no`. `bach-power` writes it in both cases.
- There is no way to charge fully once, before a journey. `no`, and `yes` again afterwards, does it.
- **Tests.** When it is asked: `rules.rs`. The whole program with a stand-in for UPower on a real bus: `crates/bach-power/tests/bach.rs`. The doctor and the page each have their own. By hand, the code has limited a pretended battery through the real UPower 1.90.9: both files changed, and the limit was still there after UPower had started again.

## In plain words

A laptop that is on its charger all day keeps its battery full, and that wears the battery out. With one click on the page "Power", or one line in a file, charging now stops at about 80 %, and the battery stays good for longer.

UPower does the work, a program that most systems have. It knows which laptops can do it and at which percentage. On the others Bach does not show the setting.
