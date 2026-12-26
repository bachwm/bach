# 0029: Bach reads who a monitor is from the hardware

Status: Accepted

## Context

ADR 0025 lets the model tell whether it has seen a monitor before, from the monitor's EDID and its port. ADR 0028 keeps a place for each monitor through a blip. Both are pure logic. Nothing gave them real monitors yet: `bach-core --tty` looked only at which connectors are connected and which modes they offer (ADR 0018).

## Decision

**What a look reads**

- For every connected connector, a look now also reads what the kernel knows about the monitor: the `EDID` property, and for a screen behind a DisplayPort hub the `PATH` property. It also takes the connector's kind and number as the kernel names them (the "HDMI-A" and the "1" of HDMI-A-1).
- **Only the first 128 bytes of an EDID are kept.** That is the block the identity of ADR 0025 is read from. A path longer than 128 bytes, or one that is not text, counts as no path.
- **The properties are found by name.** Their names are asked once and remembered, for at most 64 properties.
- **A property that cannot be read fails the look**, like a connector that cannot be read (ADR 0018): the look is tried again, and after three attempts the scan counts as failed. Bach does not go on with "EDID unknown", because a monitor that seemed to lose its EDID for one look would lose its place.
- **A look checks itself.** The kernel gives no way to read a connector and its properties in one go, so a cable can be pulled between the two. After it has read what a connected monitor says, the look therefore reads the connector once more, without probing, and asks again which EDID and which path the connector holds. If the connector's state or modes differ, or the EDID or the path was replaced meanwhile, the look fails and is tried again. So a monitor that is pulled out in the middle of a look is never taken for a new monitor without an EDID.
- **A connector that says "connected" but shows no modes is probed**, also in a periodic look. The kernel can already call a connector connected before anyone has read the new monitor; its EDID is not there yet either. This adds to ADR 0018, whose periodic look probes only the empty connectors.
- **A look that a hotplug notice overtook is still told to the places.** With the check above, such a look can be late but not wrong about a connector. The model acts on it and Bach looks again at once (ADR 0018); the places follow the same looks as the model, so the two never disagree about what is connected, and a cable that keeps sending notices cannot hold the places back.

**What a port is made of**

- **The card** is named by where it sits on the bus: the device behind `/sys/class/drm/<card>/device`, read once at the start. If that cannot be read, the name of the device node is used. Within one run both tell cards apart; the bus address also stays the same when cards are numbered differently after a restart.
- **A connector on the card itself**: its kind and its number.
- **A screen behind a hub**: the kernel's path for it is `mst:<the hub's connector>-<port>-<port>…`. Its port is the kind and number of the hub's connector on the card, plus the chain of port numbers. The screen's own connector number is not used, because the kernel gives those out in the order the screens are found. The connector's object id never becomes part of a port, because it changes between restarts.
- **If the card does not list the hub's connector, the look fails** and is tried again. Bach does not make up a port: two screens behind two such hubs would otherwise look like one socket.

**When the places are told**

- After every scan the model accepts, the driver tells `Places` which monitors are connected.
- **Whenever Bach stops trusting what it knows about the screens, every place is frozen**: when the seat takes the display away, when it gives it back, at a sleep notice, and at a wake-up, also one that nobody announced and that Bach found by the clocks (ADR 0020). The first scan after that decides who is still there.
- On every timer tick the driver closes the places whose grace period is over.

**What can be seen of it**

- Nothing uses a place yet; apps come with M5. So that it can be checked, the last line of `bach-core --tty` ends with the places that were given, in order: `places given: 1 1 2` means a first monitor, the same one back, then one Bach took for new. At most 32 are listed, then a count.
- Showing the number on the screen itself is the next step.

**How the VM test checks it**

- VKMS monitors have no EDID, so in the VM a monitor is known by its port alone. The third run of bach-core unplugs its only screen, waits until the kernel shows it dark, and plugs it back in. Then it unplugs it again, waits 3.5 seconds after the kernel shows it dark, and plugs it back in. Bach must end with `places given: 1 1 2`.
- **The quick replug is timed.** If it took 2.5 seconds or more from the unplug to the lit screen, the VM was too slow to tell whether the place had to be kept. That run is not judged and is done again, at most three times; three slow runs fail the test and say so.
- Two planted VM bugs (ADR 0024): a place that is given up at once, and one that is never given up.
- Reading real EDIDs is covered by unit tests with made-up hardware here, and by the hardware tests of step 7.

**Left for later**

- **A monitor whose EDID arrives late.** ADR 0028 expected its temporary identity in this step. It stays with M2, where ADR 0011 puts its tests, because it needs outputs that apps can see. Until then such a monitor gets a new place when its EDID shows up.
- **One monitor seen in two sockets by one look**, because it was moved while Bach was reading the sockets one after the other. Bach takes it for a second, identical monitor, so it ends up with a new place and the old one is given up after the grace period. That costs no more than leaving the cable out for longer than 3 seconds. Not telling the places about any look that a hotplug notice overtook would catch most of these, but then one loose cable that keeps sending notices would stop the places of every other monitor from being updated. Collecting arrivals for a moment (rule 3, M3) is the right place to absorb it.
- **Telling the user why** two identical monitors swapped (ADR 0011 rule 1). The model's answer already says how each monitor was known; nothing prints it yet.

## Consequences

- A look makes a few more calls to the kernel for each connected monitor: the properties, the connector once more, and the properties' ids once more. They run on the scan thread, not on the main loop.
- The hardware a look reads is now changeable, because it remembers property names.
- Bach's last line has one more part. The VM test's first two runs do not look at it: how many places they give depends on how fast the steps follow each other.
- Tests: reading properties (found by name, cut to 128 bytes, names asked once and bounded, nothing said, a bad path, a failed read), the look (what each monitor says, a monitor pulled out while it is read, an EDID replaced while it is read, connected with no modes, a hub the card does not list, a path that is no hub path), ports (on the card, behind a hub in either order, two hubs that are missing), the driver (back within the grace period, back later, another socket with and without an EDID, a console switch, a sleep, a sleep nobody announced, a place whose time ran out before a console switch, a give-back with no take-away before it, the tick that closes a place, a look that a hotplug notice overtook, the bounded list), and the card's name.

## In plain words

Until now Bach could remember monitors only in theory. It never asked a real monitor who it is.

Now it does. Every time Bach looks at the sockets, it also reads each monitor's "name tag" (maker, model, serial) and notes which socket it sits in. With that, the rules from the last two steps work on real screens:

- Pull a cable and put it back within 3 seconds: Bach knows it is the same monitor, in the same place.
- Leave it out longer: its place is given up, and it comes back as a new one.
- Switch to another console, or let the machine sleep: the 3 seconds do not run.

You cannot see places yet, so Bach prints them when it stops: `places given: 1 1 2` reads "monitor one, monitor one again, then a new one". The test machine does exactly that with a pretend monitor and checks the line.
