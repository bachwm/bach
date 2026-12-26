# 0072: Every monitor keeps its place for 6 seconds

Status: Accepted

## Context

ADR 0011 rule 3 keeps the place of a monitor that goes away for a grace period, so that a blip is not a change. ADR 0028 built it with 3 seconds by default, and ADR 0071 gave a monitor behind an MST hub 6 seconds, because a dock's hub lists its monitors again only after it wakes up.

The second run on the laptop on 2026-12-19, at ADR 0071's code, showed that 3 seconds is too short for a monitor on a cable too. The 4K, plugged straight into its port, was pulled for about 2 seconds; the kernel saw it away for 3.7 seconds, from the unplug to the moment the monitor had woken up and answered again, and Bach gave it a new place. The same monitor pulled for 1.7 seconds kept its place. The time a monitor takes to wake up and say who it is counts against the grace period, whatever lies between it and the card.

So every monitor gets 6 seconds, the length ADR 0071 gave a monitor behind a hub.

## Decision

1. **Without a grace period in the settings, every monitor keeps its place for 6 seconds,** behind a hub or on a cable. Bach no longer looks at the socket to choose the length.
2. **A grace period written in the settings counts for every monitor,** as ADR 0071 rule 2 says. `grace-period-ms` stays optional, and 0 to 60 seconds.
3. **A set of monitors is remembered once it has stood still for the grace period** (ADR 0051 rule 4), now one length for every set.
4. **Nothing else about places changes** (ADR 0028, ADR 0071 rule 4).

This replaces ADR 0071 rules 1 and 3, and the 3 seconds of ADR 0011 rule 3 and ADR 0028.

## Consequences

- `bach-model`: `GRACE` is 6 seconds; `GRACE_BEHIND_A_HUB`, `Grace::for_port` and `Port::behind_a_hub` are gone, and `Grace::millis` gives the length of the usual or the written grace period. The way through a hub stays in the socket (ADR 0029): it still tells monitors apart.
- `bach-core`: a set settles after `Grace::millis`.
- A monitor that is really gone keeps the desktop waiting 3 seconds longer before its screen's spot is given up, and a laptop whose only external monitor is unplugged shows nothing for 6 seconds (ADR 0087 rule 6). That is better than new places after short pulls.
- ADR 0038's temporary place for a monitor that has not said its name yet is 6 seconds too; the two lengths are now equal by chance, not by rule.
- When ADR 0011 rule 3's wait for a running hold is built (ADR 0051 rule 6), ADR 0071's advice still holds: a new monitor waits at most 3 seconds for another monitor's hold.
- Tests: the places keep a monitor 6 seconds by default and give a written grace period instead; the driver keeps the places of a monitor behind a hub and of one on a cable for 6 seconds and remembers a set after 6 seconds. Tests about other rules that leaned on the old 3 seconds now name the grace period they use. One planted bug (ADR 0017): the default back at 3 seconds. ADR 0071's two planted bugs are gone with the rule they guarded.
- The VM test's run that checks a grace period from the settings file (ADR 0044) asked for 6 seconds, now the built-in length, so a Bach that ignored the file would pass. That run now asks for 9 seconds and pulls the plug for 7 seconds in the middle, which keeps the place only under the file's grace period; the other runs keep their file of 6 seconds. The real-hardware check is the laptop test script, whose verdict now expects 6 seconds for every monitor.

## In plain words

When a monitor goes away for a moment, Bach keeps its number for a while, so that a wobbly cable changes nothing. Until now that was 3 seconds, and 6 behind your dock. On the laptop your 4K, pulled for about 2 seconds, needed 3.7 seconds to wake up and say who it is, so it got a new number.

Now every monitor keeps its number for 6 seconds. If you write your own grace period in the settings, that one counts for every monitor.
