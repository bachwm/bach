# 0561: Screen profiles are saved, switched and kept over the socket

Status: Accepted

## Context

ADR 0560 gave Bach profiles that a person writes into `config.kdl`. All of it works over Bach's socket and with `bachctl` too, the settings window builds on that, and Keep changes the profile in use. This record is that second step. The window follows.

The question under it is where a profile lives that nobody wrote into the file. Bach never writes `config.kdl`: it belongs to the person, who may keep it under version control.

## Decision

1. **Bach saves profiles beside the changes it keeps,** in the same file in its state folder, at most 32. That file gets the heading `format 3` once it holds one; formats 1 and 2 are still read. `bachctl profile show NAME` prints any profile as text for `config.kdl`, so a person can move one there.
2. **Saving takes the screens as they are.** For each monitor that is here: its mode, turn and flip where something asks for them, its scale, also when Bach guessed it, the spot of each screen when all of them have one, whether it is switched off, and whom it mirrors. Monitors are named by their hardware, never by a name that the settings give. The new profile is in use at once and nothing moves. What was kept before stays where it was.

   The spots are those the screens have, not the positions of the settings, which can overlap or leave a gap, so that Bach obeys none of them. While the screens still change, their spots are not known yet. Then the profile first holds what the settings say, and gets the spots once the screens stood still for the grace period, as the memory of the desktop does (ADR 0051). So does another one saved with the same settings before that; one that differs gets them the next time it is in use. A dark monitor has no spot. It keeps its position, moved along with the others, when the positions counted, and none otherwise.
3. **A saved profile is whole.** Nothing from the `output` blocks or from kept changes comes through under it. What it does not say, Bach guesses. So it gives the same screens whatever the file says later. A profile of the file goes on lying over the other blocks (ADR 0560).
4. **Which profile is taken:** the one last picked for exactly this set of monitors, else the first that fits, those of the file before the saved ones, the oldest first. Bach remembers the last pick of at most 64 sets. Picking `--automatic` is remembered too: no profile is used for that set until one is picked.
5. **A pick by hand is a trial of 15 seconds,** like every change by hand (ADR 0144). It puts another trial back first. A change made while it runs joins it. Keep keeps the pick and those changes. Revert, or the end of the time, brings back the profile from before. Picking that one again ends the trial too. When the monitors change, the trial ends. Bach's own pick is no trial.
6. **Keep changes the profile in use.** A saved one is saved anew, as it is now. For one of the file the change is kept on top of it until the file is saved or Bach starts again, as ADR 0560 says.
7. **Every request names its profile.** None means "the one in use", which can change between the look and the request. Names are checked by Bach alone, with the one rule of ADR 0560. A profile of the file can be used and shown, but renamed and deleted only in the file. When the file brings a profile with the name of a saved one, the saved one is out of sight until the file lets go of the name. Saving under a name that is taken is refused.
8. **Saving, renaming and deleting wait until no trial runs.** Otherwise a person could save what goes away a moment later.
9. **On the socket** the requests of `bach-control 1` are `profile use`, `automatic`, `save`, `rename`, `delete` and `show`. The two that switch name the trial that the program saw, like `change`. The state tells the profiles, which one is in use, whether Automatic was picked, and of a trial whether it switches and from which profile. The version stays 1, because names and requests were only added. The new refusals are `name`, `taken`, `profile`, `fits` and `file`.
10. **The black box** says that a profile was saved, renamed or deleted and which one is in use by its number, never its name.

## Considered

- **Writing into `config.kdl`.** Bach would have to keep comments and order of a file it does not own.
- **Saving only what differs from the file.** Shorter, but the saved screens would change when the file does.
- **Keep as an own layer over a saved profile.** Then `show` and what is on the screens would differ.

## Consequences

- An older Bach that finds `format 3` says that the file is of another format and starts without kept changes.
- A program that asks "Keep these settings?" has to read `switches`, or it asks about a switch without saying so.
- When the settings give a monitor's own hardware name to another monitor, the text of a saved profile means that other one in the file.
- **Tests.** The trial of a switch: `bach-model`. Saving, positions that do not fit, picking, keeping, going back, refusals and the text, read again by `bach-config`: `adapter/driver/tests/saving.rs`. The file: `kept`. The socket: `control/speaking.rs`, which also compares `docs/interfaces.md`. The VM test (`--settings`) saves, switches, puts back, keeps and deletes with `bachctl`. Planted bugs watch over the model and the VM test.

## In plain words

Arrange your screens the way you like, then run `bachctl profile save "Desk"`. From then on Bach arranges them that way whenever exactly these monitors are plugged in. You do not have to write anything into a file.

You can have several profiles for the same monitors, such as "Work" and "Movie", and switch with `bachctl profile use "Movie"`. Like every change by hand it goes back after 15 seconds unless you say `bachctl keep`. Bach then remembers which one you chose last. If you change something while "Desk" is in use and keep it, "Desk" is changed.
