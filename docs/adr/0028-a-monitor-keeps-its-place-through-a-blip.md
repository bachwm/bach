# 0028: A monitor keeps its place through a blip

Status: Accepted, partly superseded by 0071 (a monitor behind a hub keeps its place twice as long when the settings give no grace period) and by 0072 (every monitor keeps its place for 6 seconds when the settings give no grace period)

## Context

ADR 0011 rule 3 says that blips are not changes: when a monitor disappears, what apps see of it is kept for a grace period of 3 seconds, and a monitor with the same identity that comes back in that time gets it back. The same hold covers a console switch and a sleep.

ADR 0025 gave the model a way to tell whether a monitor is one it has seen (`recognise`). It remembers nothing itself. Something has to remember: which monitors are there, which just went missing, and since when.

The hardware side stays as ADR 0008 made it: a monitor that a scan no longer sees loses its hardware instance at once, and a monitor that comes back gets a new one. What is kept through a blip sits one level above that.

There are no apps yet (M5) and no layout (M3). So this decision builds the keeping itself, as pure logic, and leaves out the parts of rule 3 that only mean something once there is a layout.

## Decision

- **Every monitor Bach knows has a place.** A place is what apps will later see as one output. It has a number that is never given out twice, the monitor's identity (ADR 0025's key) and its port.
- **`Places` in `bach-model` keeps them.** After every fresh scan it is told which monitors are connected (`seen`). It matches them against all its places with `recognise` and answers, for each connected monitor, which place it has, plus what changed.
- **A monitor missing from a scan keeps its place for the grace period**: 3 seconds by default, a setting of `Places`. The place is "held". Later scans that still do not see the monitor do not make the hold longer.
- **A monitor that comes back in that time gets the same place**, also on another port when its identity allows that (ADR 0025).
- **The answer says, for every connected monitor, how it was known**: by key, by serial, by port, or not at all (a new place). That holds for a monitor that never left too, so that whoever writes the diagnostics can say "these two were told apart only by their ports" without matching a second time.
- **When the grace period ends, the place is closed.** A monitor that comes back later is new and gets a new place. A scan that arrives at the very end closes the place first and matches after.
- **Any other monitor gets a new place at once**, also in the port of a held one.
- **A console switch or a sleep freezes everything.** `freeze` holds every place with no end. The first scan after it decides: the monitors it sees have their places back, and only the ones it does not see start their grace period then.
- **A freeze does not bring back a place whose time is over.** `freeze` is told the time, closes the holds that have ended by then, and freezes the rest. So it does not matter whether the timer or the console switch is handled first.
- **The time is the model's time** (ADR 0018), which stands still while the machine sleeps. A sleep that Bach notices late (ADR 0020) therefore costs a hold only the time Bach was awake before it noticed, never the sleep itself.
- **At most 16 places wait for a grace period to end.** When one more starts waiting, the hold that would end soonest is closed early. Attached places need no limit of their own: there is one per connected monitor.
- **Frozen places are outside that limit**, because the freeze has to keep every monitor that was connected. While frozen there are at most as many places as there were connected monitors plus 16. At the first scan after the freeze, the places of monitors that are gone start waiting, and the limit of 16 counts again.
- **`Places` does nothing by itself.** It has no clock and no timer. It says when the next hold ends (`wake_at`), and `expire` closes what is over. The adapter will call it, as it calls the model (ADR 0018).

Left for later, with the reason:

- **A new monitor that waits for a running hold, and arrivals collected for half a second** (rule 3) are about changing the layout once and not several times. They come with layouts (M3). Until then a new monitor is lit as soon as the hardware side can.
- **Holding while Bach has the screens blanked** comes with blanking.
- **A monitor whose EDID arrives late** (rule 3's temporary identity) comes with the adapter reading EDIDs, the next step. Until then such a monitor gets a new place when its EDID shows up, and its first place is closed after the grace period.

## Consequences

- Nothing uses `Places` yet. The next step lets the adapter read EDIDs and ports from the hardware, feed `Places`, and show a monitor's place on its screen, so that a cable pulled and put back within 3 seconds shows the same number.
- A hold with an end is bounded twice: by time, and by the limit of 16. A frozen hold is bounded by the number of connected monitors, and lasts until Bach looks at the screens again.
- Eighteen unit tests, and five planted bugs (ADR 0017): a place matched after its grace period ended, a hold made longer by every scan, a freeze that leaves the grace periods running, a freeze that brings back a place whose time is over, and no limit on held places.

## In plain words

Say your monitor's cable is loose. It drops out for a second and comes back.

Bach now keeps a list of "places", one per monitor. When a monitor disappears, Bach does not cross its place off at once. It keeps the place free for 3 seconds. If the same monitor shows up again in that time, it gets its place back, even if you put the cable into another socket. Later, apps will not notice that anything happened.

If the monitor stays away longer than 3 seconds, its place is given up. If a different monitor shows up, it gets a place of its own.

When you switch to another console or the machine sleeps, the 3 seconds do not run. They start when Bach looks at the screens again, and only for monitors that are then really gone.
