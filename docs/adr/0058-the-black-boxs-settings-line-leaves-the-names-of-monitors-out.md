# 0058: The black box's settings line leaves the names of monitors out

Status: Accepted

## Context

ADR 0045 gave the black box a `settings` record: the settings Bach runs with, and where they came from. It called that line the configuration version: "two runs with the same line used the same settings". When it was written the settings were one number, the grace period, and the sentence was true.

ADR 0056 added the `output` block. A block is named by a text a person typed, and that text holds part of a monitor's serial number. ADR 0045's privacy rule and the allowlist of ADR 0013 let neither into the black box. So since ADR 0056 the line is written field by field: the grace period, then the scale and the turn of every block in the order of the file, and no name.

That leaves two accepted records that disagree. With

```
output "A" { scale 1.5; }
```

in one file and

```
output "B" { scale 1.5; }
```

in another, both runs write the same line. A reader who follows ADR 0045 would conclude that both runs used the same settings. They did not: one scales monitor A, the other monitor B.

## Decision

1. **The privacy rule wins.** The settings line never holds the name of a monitor, nor any other text a person typed into the settings file. It is put together from fields that are named one by one, and never from the whole debug form of the settings, so a setting added later reaches the black box only when someone lets it.

2. **Nothing made from a name is recorded either.** No hash and no shortened form. A name is short and follows a known pattern (a maker, a model and the end of a serial number, ADR 0012), so a hash of it can be found again by trying names.

3. **The line is the configuration version of everything but the names.** Two runs with the same line used the same grace period and the same number of blocks, in the same order, with the same scale and the same turn in each. They may have named different monitors. This takes the place of ADR 0045's sentence that two runs with the same line used the same settings.

4. **Which screen got which scale and turn is not in this record.** Today Bach reads the blocks and applies none (ADR 0056 rule 8), so no screen gets either. The PR that applies them decides how the black box tells it, by something Bach hands out itself and not by a name or a serial number. The number of the screen's place (ADR 0028) is the candidate.

## Consequences

- ADR 0045 is partly superseded: its sentence about the configuration version. Its privacy rule and everything else of it stand.
- ADR 0056 stays as it was accepted. Its consequences already say that the black box is told the scale and the turn of every block and not its name.
- No code changes with this record. `settings::without_names` writes the line this way since ADR 0056's PR, and the test `the_black_box_is_told_which_settings_were_used_where_they_came_from_and_why` holds that no name reaches the record.
- Someone who compares two black boxes and finds the same settings line knows less than before: the runs agree in everything but which monitors the blocks meant. Until rule 4 is settled, the settings file itself is the only place that says which.

## In plain words

Bach keeps a black box: a small record of what it was told and what it did, for looking into a problem later.

One line of it says which settings Bach started with. Your settings can now name a monitor, and that name holds part of the monitor's serial number. Bach keeps such things out of the black box, so the line says "a monitor is scaled to 1.5" and not which one.

So two runs can write the same line and still have meant different monitors. An older record said the same line always means the same settings. This record corrects that sentence: the same line means the same settings, except for the names.
