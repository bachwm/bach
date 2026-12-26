# 0560: A profile holds the settings of a set of monitors

Status: Accepted

## Context

Bach remembers where the screens sit for each set of monitors (ADR 0050). Everything else, the mode, the scale and whether a screen is on, belongs to one monitor and is the same wherever that monitor is plugged in. "The laptop's screen off at the desk, on at 100 percent on the go" cannot be said. Outside Bach a tool such as `kanshi` does that, but each of its changes is a trial of 15 seconds in Bach (ADR 0176), so it goes back.

`profile` blocks in `config.kdl` fill the gap, by the names of the monitors, without commands to run, and Bach gets the whole utility: in the settings file, on its socket, in `bachctl` and in the settings window. This record is the first step: the blocks, and Bach picking them. Saving and switching profiles follow in a record of their own.

## Decision

1. **A `profile` block has a name and one `output` block for each of its monitors.**

   ```
   profile "Desk" {
       output "CMN-1417" { screen off }
       output "DEL-U2720Q-7XYZ" { scale 1.5 }
   }
   ```

   The inner blocks are those of ADR 0056, 0082, 0085 and 0146, with the same checks among themselves. One may be empty: the monitor belongs to the set and nothing is asked of it. A profile has 1 to 8 monitors, a file at most 32 profiles. A monitor can only mirror a block of its own profile, since the profile names every monitor there is. When that block's name stands for several monitors (ADR 0147), the mirror takes that name, not one of the monitors: only one of them is here, and nobody knows which.
2. **The name is for people.** It has 1 to 32 letters or digits of any script, spaces, `.`, `_`, `+` and `-`, no space at either end and no `-` at the beginning, so that no option of a command can be taken for a name. `bach_config::profile_name_fits` is the one place that knows this, for every later way to give a name.
3. **A profile fits when exactly its monitors are here.** Not more and not fewer. A name that stands for several monitors (ADR 0147) stands for exactly one of them here, so one profile can be for the desks of a whole office. Two monitors that Bach cannot tell apart fit no profile, because it could not say which gets which settings. The laptop's panel is here also when its lid is closed; the lid only makes it dark (ADR 0500).
4. **A monitor is here as long as Bach holds its place.** A dock brings its monitors one after another, and its profile is taken with the last of them. In between Bach does what it does without a profile, or takes the profile that fits the half that is there. A monitor that goes away for less than the grace period (ADR 0072) changes nothing.
5. **When several fit, the first in the file is taken.** Choosing another one by hand comes with the next step.
6. **Nothing has to be kept.** Bach's own pick is no trial, as a save of the file is none. A trial that runs when another profile is taken is put back and Bach says so, since it was made for other screens.
7. **What wins,** from the strongest: a trial, what was kept while this profile was in use, the profile, what was kept without a profile, the other `output` blocks, Bach's guess. What the profile does not mention comes from further down. A spot or a scale in the profile takes away a `mirror` from further down, and a `mirror` takes away the spot and the scale, because these cannot stand together (ADR 0082).
8. **A kept change belongs to the profile that was in use.** It holds in that profile and nowhere else, and what is kept without a profile lies under all of them. As with the other blocks, the file wins for what it gives at the next save and the next start (ADR 0145), and what was kept in a profile that the file no longer has is dropped. The file of kept changes gets the heading `format 2` only when it holds a change of a profile, and `format 1` is still read, so nothing is lost with the update.
9. **The laptop's panel comes on at once** when the profile in use switches it off and no other monitor that can show a picture is plugged in. Without a profile it stays dark for the grace period, as before. A panel under a closed lid stays dark.
10. **It can be seen.** Bach prints which profile it takes, or that none is for the monitors that are here. When the file has profiles, `bachctl config show` starts its list with `screen profile: "Desk"` or `screen profile: none fits`, and says of each setting whether it comes `from the screen profile`. The state of `bach-control 1` has the new word `profile` for `from`; programs pass over words they do not know. The black box says `profile 2 of 3 is in use`, by the place in the file and never by name.

## Consequences

- `kanshi` is not needed for what its profiles do. Its `exec` lines have no counterpart; a program that wants to react watches the state (ADR 0402).
- An older Bach that finds the file of kept changes in `format 2` says that it is of another format and starts without kept changes.
- With a dock whose monitors come far apart the screens are arranged more than once.
- Where the screens sit is still remembered for the set (ADR 0050), also under a profile that gives no positions.
- **Tests.** Which set fits: `bach-model`. The block: `bach-config`. Taking a profile, the dock, a short loss, the panel, the order of what wins, kept changes, trials, saves and the black box: `adapter/driver/tests/profiles.rs`. The file of kept changes: `kept`. The VM test (`--settings`) docks and undocks two screens one by one. The VM's screens are no laptop panels, so rule 9 is tested in the driver only. Three planted bugs watch over the tests and one over the VM test.
- Not tried on a real dock yet.

## In plain words

A profile says how your screens should be when a certain set of monitors is plugged in. You write it into the settings once, with a name such as "Desk", and Bach uses it whenever exactly those monitors are there.

So the laptop's own screen can be off at your desk and on when you travel, and the same big monitor can have one size of text at home and another in a presentation. When you dock, Bach waits until all monitors of the dock are there. When a cable is loose for a moment, nothing changes. When you undock, the laptop's screen comes on right away.

If you change something with `bachctl` while "Desk" is in use and keep it, it is kept for "Desk" only.
