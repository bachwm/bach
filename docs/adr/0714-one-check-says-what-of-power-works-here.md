# 0714: One check says what of sleep, battery, lid and power button works here

Status: Accepted. Supersedes in part 0501.

## Context

Whether a computer can sleep, has a battery or a lid, and who decides what the lid and the power button do depends on the computer and on settings of the system. Until now nobody said so. A virtual machine without sleep, a rule that forbids it, or a second login that makes logind ask for a password all looked the same: nothing happened. `bachctl doctor` read only `power.kdl` and looked whether something starts `bach-power`.

The settings window is to show these settings too, and then it has to show what cannot work and why. Two programs that ask the system in two ways would sooner or later say different things.

## Decision

1. **`bach-power works` is the one check.** It prints one line for each thing, a name and its answer, and ends with success whenever it could look:

   | Line | Answers | Where from |
   |---|---|---|
   | `sleep` | `yes`; `no unsupported`: Linux finds no way; `no forbidden`: a setting forbids it; `no password`: logind asks for an administrator first; `no logind`: it does not answer | logind's `CanSuspend` |
   | `battery` | what is left in percent, or `none` | `/sys/class/power_supply`, as ADR 0501 reads it |
   | `lid` | `none`, or who decides what closing it does: `bach`, `system`, or `unknown` when logind does not answer | the switch `SW_LID` in `/sys/class/input`, and logind's list of locks |
   | `button` | who decides what the power button does, in the same words | logind's list of locks |

   A program that reads this passes over a line that it does not know. Whoever decides is told by the lock that Bach really holds (ADR 0713), not by the settings.
2. **`bach-power` asks, and nobody else.** It talks to logind and reads the batteries anyway. `bachctl` needs no D-Bus for it, and the settings window neither.
3. **A program that holds off a sleep for a while does not count as "cannot sleep".** Up to systemd 259, logind answers `challenge` both then and when it wants a password, so the list of locks decides between the two.
4. **`bachctl doctor` has a group "Power".** Each of these things gets a line, and one that does not work says why and what to do:
   - A computer that cannot sleep is a warning, and so is a computer with a battery on which `bach-power` does not run.
   - A lid or a button that `config.kdl` sets and that the system still decides about is a problem, and so is `power-button ask` without `bach-logout`.
   - What the computer does not have, a battery or a lid, is named in one line that says "ok".
   - Without a setting for the lid or the button the line says that the system decides, and names the setting. That is so beside another monitor too, where Bach holds the lock for the lid (ADR 0500): what happens then is what the system's own setting says.
5. **`manage no` in `power.kdl` leaves all that `bach-power` does to another program.** It goes on running and does nothing, and the doctor asks for nothing any more. The lid and the button are Bach's and not part of it.

## Consequences

- The doctor's group says "not checked" when `bach-power` is not installed or logind does not answer.
- While a program holds off the sleep, the check does not see that logind would ask for a password as well. Only the version of systemd could tell, and the state passes.
- A battery whose charge cannot be read counts as no battery, as for the warnings.
- The check asks and tries nothing: a computer that logind calls able to sleep can still fail to wake up.
- A setting that comes later, such as a limit for charging, brings its own line.
- Of ADR 0501, rule 9 no longer holds, and the table of rule 3 has a sixth setting.

## In plain words

Not every computer can do everything: some cannot sleep, some have no battery, and sometimes a setting of the system is in the way. `bachctl doctor` now has a part called "Power". It says for each of these things whether it works here, and if not, why and what you can do.

If you use another program for the battery and for sleep, write `manage no` in `power.kdl`, and Bach leaves both to it.
