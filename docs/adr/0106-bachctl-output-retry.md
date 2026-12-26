# 0106: `bachctl output retry` tries every monitor that is put aside again, at once

Status: Accepted

## Context

ADR 0013 rule 2 lists `bachctl output retry` among the things that end a quarantine, and ADR 0102 rule 4 left it for this step. A monitor that is put aside is tried again only once every few seconds (ADR 0102). A person who has just pushed the cable back in should not have to wait for the slow try, replug, or switch VT.

`bachctl` can send a request since ADR 0105. It cannot name a monitor yet: the status tells monitors apart by connector number, and the names of the settings file (ADR 0059) reach `bachctl` only with M3's later steps.

## Decision

1. **The command takes no name.** `bachctl output retry` sends the request `output retry`, and Bach tries every monitor that is put aside again. A name can be added to the request later without changing what the bare command does.
2. **Only a monitor that is put aside is touched.** For each one the model forgets its failure count, link failure count and stall count and makes its next try due now (`Event::Retry`). A monitor that is lit, one that still has quick retries left, and every monitor while the session is away or asleep stay exactly as they are.
3. **So the command cannot be used to hammer the display.** After a retry the monitor is no longer put aside, so a second command does nothing for it until it has failed through all its quick retries again, which takes their backoff (ADR 0008 rule 7).
4. **Bach answers what it did:** how many monitors are tried again, or that none is put aside. The black box records the request as an event, and the end of the quarantine as before (ADR 0102 rule 3).

## Consequences

- The model gets `Event::Retry`. The random test sends it among its other events, and the rig lets a monitor be tried at once after it only when that monitor was put aside.
- Simulation: a monitor that is put aside is lit at once after the request, without time passing; it gets its quick retries again and is put aside again only after the fifth new failure; a monitor in its quick retries and a session that is away are left unchanged; stalls are forgotten too. A monitor put aside because its link kept breaking loses that count too. Five planted bugs guard each of the three counts, the immediate try and the limit to monitors that are put aside.
- Driver: the request lights a monitor put aside by stalls with no wait, and the black box holds the request and both quarantine records, also when the request comes before the driver has turned since the stall that put the monitor aside: the driver writes down who is put aside right before it carries the request out. `bachctl` is tested to send the line and show the answer.
- VKMS never fails, so in the VM nothing is ever put aside: the VM test only checks that `bachctl output retry` reaches Bach and is told that there is nothing to try again; a planted VM bug (Bach does not know the request) checks that.

## In plain words

When a monitor keeps failing, Bach puts it aside and tries it again only every few seconds. If you have just fixed the cable, you can now type `bachctl output retry`, and Bach tries that monitor again right away, with a fresh start: quick tries first, as if it had just been plugged in.

The command does nothing to monitors that work, and typing it again and again does not make Bach try faster than its normal quick tries. It answers with how many monitors it is trying again, or that none is put aside.

There is no way yet to name one monitor; the command covers every monitor that is put aside. Usually that is one.
