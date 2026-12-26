# 0147: Names you give monitors

Status: Accepted

## Context

A monitor is called by what it says about itself, as in `DEL-U2720Q-7XYZ` (ADR 0059). Such a name is long, hard to remember, and different for every monitor, even for two that play the same part: the big screen at home and the big screen at work. ADR 0012 rule 3 promised names a person chooses ("aliases"): unique, each binding one or more monitors, usable in `output` blocks, and checked so that two blocks never select one monitor. ADR 0059 rule 9 left them to a later record. ADR 0012 also assumed how a second monitor of one name is numbered (`desk-2`), for the names applications see.

## Decision

1. **A top-level `name` line gives a name to one or more monitors.** `name "big" "DEL-U2720Q-7XYZ" "GSM-LG-ULTRAGEAR-1234"`. The name is 1 to 32 bytes of letters, digits, `.`, `_`, `+` and `-`, beginning with a letter, so it never looks like a port's name or a place's number and is one word for `bachctl`. It is not `none`, which `mirror none` means. It stands for 1 to 8 monitors, each named as in ADR 0059. At most 64 `name` lines.

2. **One name is given once, and one monitor has one name.** A name given twice, a monitor in two `name` lines, and a name that is also a monitor's own name in a `name` line are refused, each with the line of the other.

3. **An `output` block may use the name; it is then a block for each monitor the name stands for.** Bach reads such a block as one block per monitor, so everything after the file, the bachctl trial (ADR 0143), the kept changes (ADR 0145) and the layouts' memory (ADR 0050), stays tied to the monitor itself. Renaming a monitor in the file loses none of them.

4. **Two blocks that can be for one monitor are refused, whatever is plugged in.** With `name "big" "A" "B"`, `output "big"` next to `output "B"` is refused even when only A is plugged in (ADR 0012 rule 3). A `mirror` may name a name: it copies the monitor of that name that is plugged in, the one at the lowest place when there are several; a monitor whose place is held while it is unplugged is not plugged in. When none of its monitors is plugged in, the mirror copies nobody and is an ordinary screen, even when another monitor's own name is spelled like the name. A `bachctl output ... mirror` of a name that is given to no monitor at that moment copies the one at the lowest place too. A `bachctl output ... mirror` that names a name is laid over the file, and kept, as the own name of the monitor it copies at that moment, so a later rename changes nothing about it, and a name the file later gives that is spelled like that monitor's own name does not turn it into a copy of another. A name and one of its monitors are one monitor for the rules that a monitor cannot mirror itself or a mirror (ADR 0082).

5. **Bach calls a monitor by its name, and a second one of the same name by the name and a number.** When two monitors of one name are there at once, the first gets the name and the next `big-2`, `big-3`, in the order of their places. A number is never one that makes a name the file gives or a name a monitor carries, so a second `big` never becomes a monitor called `big-2` by the file; the search for a number goes on until it finds one. A monitor keeps what it was given while it stays, also when the first one goes, unless the file now gives that name or a monitor now carries it. When a save gives a monitor another name, what it was given under the old one goes, so `big-2` renamed `big` is called `big`. A name taken out of the file stops at once.

6. **The name is said with the monitor's own.** `place 1 is the monitor "big" ("DEL-U2720Q-7XYZ"): scale 1.5 (from the settings), not turned`. `bachctl output big ...` and `bachctl output big-2 ...` find the monitor by what Bach gave it; the monitor's own name still works. bachctl's answers and the list of changes in `bachctl status` show the given name.

7. **The black box never records a given name**, as it never records a monitor's own (ADR 0058). Its settings line says how many names the file gives.

8. **Not in this record:** names given with `bachctl` and kept by Bach (ADR 0012 mentions them), and the names applications see for each screen, which come with M5's screen work and then use rule 5's numbering.

## Consequences

- `bach-config`: `Settings.names`, `Name`; the checks of rules 1, 2 and 4. `bach-core`: `settings::wishes` expands a block for a name; `adapter::given_names` hands out names; the driver keeps what it gave per place and finds monitors by it.
- Two monitors of one model without a serial still share their own name (ADR 0059 rule 7) and still cannot be told apart by bachctl, even when they have numbered given names, because a change sticks to the monitor's own name.
- The VM test's scale and turn run names its first screen `big` and scales it through the name: Bach must say both names, and the black box must hold neither. Two bugs are planted there: a block for a name is not applied to its monitors, and Bach does not say the given name.

## In plain words

You can now call a monitor by a name you choose.

```
name "big" "DEL-U2720Q-7XYZ" "GSM-LG-ULTRAGEAR-1234"

output "big" {
    scale 1.5
}
```

- One name can stand for several monitors, such as the big screen at home and the one at work. The block then works for whichever is plugged in.
- `bachctl output big mode 2560x1440` works too.
- If both are plugged in at once, the second is called `big-2`.
- Changes you keep with bachctl stay with the monitor itself, so renaming it loses nothing.
- Bach refuses a file where two blocks could be for one monitor, even if only one is plugged in right now.
