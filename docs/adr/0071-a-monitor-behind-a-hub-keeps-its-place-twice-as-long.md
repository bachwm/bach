# 0071: A monitor behind a hub keeps its place twice as long

Status: Accepted, partly superseded by 0072 (every monitor keeps its place for 6 seconds when the settings give no grace period)

## Context

ADR 0011 rule 3 keeps the place of a monitor that goes away for a grace period, 3 seconds by default, so that a blip is not a change. ADR 0028 built it, with one length for every monitor, and the settings file can give another (`grace-period-ms`, ADR 0043, 0044).

A test on a laptop with a dock on 2026-12-19 showed that one length does not fit every monitor:

- The Dell 4K on a cable straight to the laptop was pulled for 2 seconds and kept its place.
- The Dell Full HD sits behind a Dell dock with an MST hub. The dock was pulled for about a second. The kernel saw the monitor go at 136.46 s into the run and saw it back only at 139.75 s, 3.2 seconds later, so its place had already been given up and it got a new one.

A monitor behind an MST hub is slow to come back by nature: the link to the hub is trained first, then the hub lists the monitors behind it again, then each monitor's EDID is read through the hub. The kernel also makes new connectors for them each time, so the Full HD had another connector name after every replug.

Bach can tell such a monitor apart. The kernel's `PATH` property of a connector behind a hub reads `mst:<connector>-<port>-...`, and Bach keeps that way through the hub in the monitor's socket since ADR 0029 (`Port.chain`). A monitor on a cable to the card has no way through a hub.

So a monitor behind a hub gets twice the usual grace period, and the places otherwise behave as they do.

## Decision

1. **Without a grace period in the settings, a monitor behind an MST hub keeps its place for 6 seconds, twice the usual 3.** A monitor on a cable to the card keeps 3, as before. Which one applies is decided by the socket the monitor left from: a socket with a way through a hub (`Port::behind_a_hub`) gets 6.
2. **A grace period written in the settings counts for every monitor,** behind a hub or not. Whoever writes 10 seconds expects 10 seconds, and a doubled setting could reach two minutes. So `grace-period-ms` becomes optional: `bach-config` reads it as `None` when the file does not write it, and only then does Bach choose by socket.
3. **A set of monitors is remembered once it has stood still for the longest grace period of its monitors** (ADR 0051 rule 4). A set with a monitor behind a hub therefore waits 6 seconds. A dock that shows a stand-in EDID for a moment is the case ADR 0011 rule 2 guards against, and it is a dock that is slow here.
4. **Nothing else about places changes.** The same monitor back in time keeps its place, later it gets a new one, and another monitor always gets a new one (ADR 0028). The hold's end is fixed when it starts; a later scan does not move it.

## Consequences

- `bach-model`: `places::Grace` is `Usual` or `Set(ms)`, and `Grace::for_port` gives the length for a socket (`GRACE` 3 s, `GRACE_BEHIND_A_HUB` 6 s). `Places::new` and `Places::keep_for` take a `Grace`, and each hold ends by the socket of its own monitor. `Port::behind_a_hub` says whether the way through a hub is not empty.
- `bach-config`: `Settings.grace_period_ms` is an `Option<u64>`, and `GRACE_PERIOD_MS` is gone: the usual lengths belong to the places, not to the parser. The range stays 0 to 60 seconds.
- `bach-core`: `settings::grace` turns the settings into a `Grace`; `Driver::new` and `Driver::settings_changed` take one, and a set settles after the longest grace of its monitors. The black box's settings line (ADR 0058) writes `grace_period_ms: None` when the file writes no grace period and `Some(...)` when it does, through the same list of what may be written.
- Not every dock has an MST hub. A dock that passes one DisplayPort or HDMI straight through shows its monitor like one on a cable, and that monitor keeps 3 seconds; so does a monitor through a Thunderbolt or USB4 tunnel that leads to no hub. More runs on real hardware will show whether those need longer too.
- ADR 0011 rule 3 also says that a new monitor arriving while another is held waits for that hold. That is not built yet (ADR 0051 rule 6). When it is, the wait should stop after the usual 3 seconds, so that a longer hold behind a hub never makes a different monitor wait longer than today; rule 3 already says what happens then: the new monitor is lit on the right and moves nobody.
- Tests: the places keep a monitor behind a hub twice as long and give a grace period from the settings to every monitor; the driver keeps a place after 5.9 seconds behind a hub and gives a new one on a cable, gives a set grace period to a monitor behind a hub, and remembers a set with a monitor behind a hub only after 6 seconds; `bach-config` reads a file without the setting as `None`. Each rule was broken once by hand and a test failed. Two planted bugs (ADR 0017): a monitor behind a hub held only as long as one on a cable, and a grace period from the settings not counted behind a hub.
- The VM test cannot show it: VKMS has no hubs. The real-hardware check is the laptop test script with the dock, whose verdict has to know which monitor is behind the hub.

## In plain words

When a monitor goes away for a moment, Bach keeps its number for 3 seconds, so that a wobbly cable changes nothing. A monitor behind your dock needs longer: the dock wakes up first and then lists its monitors again. On the laptop your Full HD came back 3.2 seconds after it went, just too late, so it got a new number.

Now a monitor behind a dock's hub keeps its number for 6 seconds, and a monitor on a cable keeps 3. If you write your own grace period in the settings, it counts for every monitor, because a number you write yourself should mean exactly that.
