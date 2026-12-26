# 0025: The model tells monitors apart

Status: Accepted

## Context

ADR 0011 rule 1 says how Bach knows a monitor: by what it is (the EDID's maker, product code, serial and manufacture date), and by its port only when that is not enough. It also says that M1's model gains monitor identity and ports.

So far nothing in Bach knows a monitor. The adapter gives each one a number that changes whenever its connector was seen empty (ADR 0018), and the model lights whatever is connected. Pull a cable and put it back, and to Bach a stranger arrived.

Rule 1 is all decisions about data: which bytes count, which serials are placeholders, who wins when two monitors look the same. That is the kind of logic that belongs where it can be tested in milliseconds, without hardware.

## Decision

- **Identity lives in the pure model crate**, in `bach-model`'s `identity` module. It reads no hardware. The adapter will hand it the EDID bytes and the port of each connected monitor.
- **Bach reads the few EDID fields it needs by itself.** `Key::read` takes the base block and returns the maker's three letters, the product code, the serial, and the week and year of manufacture. That is about forty lines, so no EDID library is added. The kernel has already checked the block's checksum (ADR 0011); Bach checks the length, the fixed header and that the maker code is three letters, and treats anything else as "no usable EDID".
- **The serial is the text serial when there is a real one, otherwise the number.** Placeholders count as no serial: the numbers 0, 1 and 0x01010101; a text that is empty, only zeros, "1" or "01010101"; a text with any byte that is not printable ASCII, checked before anything is trimmed, so a tab or a line feed inside it is not quietly dropped. Only the spaces that pad the field are trimmed. A placeholder text does not hide a real number.
- **A port is four things, compared as a whole**: the GPU's bus address, the kind and the number of the physical connector, and for a screen behind a hub the chain of downstream port numbers. Ports have an order (the fields in that sequence), which is the "port order" of rule 1.
- **`recognise(remembered, connected)` is rule 1 as one function.** For every connected monitor it answers "this is remembered monitor N" or "new", and how it knew:
  - by its key, when exactly one remembered and exactly one connected monitor have that key, on any port;
  - by its port, when several share the key: first the ones on a port a remembered twin used, then the rest in port order, taking the remembered twins most recently seen first, and among equally recent ones in the order of their old ports, so the answer never depends on the order in which the remembered monitors are listed;
  - by its maker and text serial, when its key matches nothing remembered, exactly one remembered monitor has that maker and text serial, and no other connected monitor claims them;
  - a monitor without a usable EDID is known only by a remembered monitor without one on the same port.
- **Each remembered monitor is given to at most one connected monitor.** How it was known ("by port") is kept in the answer, for the diagnostics rule 1 asks for.
- **The function does not remember anything itself.** What is remembered, for how long, and what happens to a recognised monitor are the next steps: the grace period (rule 3) uses this function, and the adapter fills in EDIDs and ports.

## Consequences

- Rule 1's cases are unit tests of one function: one monitor, then two identical ones, then one again; twins through a cable swap; twins behind a hub found in either order; the same chain behind another connector; a product code that changes while the text serial stays; a numeric serial that is not enough.
- Five bugs are planted in it (ADR 0017): a text serial claimed by two monitors still carries one, placeholder numbers count as serials, twins are matched in the order they are listed, a tab counts as a printable letter of a text serial, and equally recent twins are given out in the order they are listed.
- Nothing uses the module yet. Bach behaves as before until the next step wires it in.
- The late EDID of ADR 0011 rule 3 (a temporary identity until the EDID arrives) is M2 and not part of this.
- If the EDID fields Bach needs ever grow beyond the base block (a serial in an extension block, DisplayID), `Key::read` grows or a library is weighed again, with an ADR.

## In plain words

Bach gets a way to answer "have I seen this monitor before?".

Every monitor tells the computer who it is: the maker, the model, a serial number, when it was built. Bach reads that and compares it with the monitors it remembers.

- Say you unplug your Dell and plug it into another socket. Its serial is the same, so Bach knows it is the same monitor.
- Say you have two identical monitors that report no serial. Bach cannot tell them apart by what they say, so it goes by the socket each one is in. Swap their cables and their settings swap too. Bach will be able to tell you that this is why.
- Some monitors report a made-up serial like 0 or 01010101. Bach treats that as no serial.

This PR is only the "who is it?" part, with its tests. Nothing on screen changes yet. The next step uses it: a monitor that comes back within 3 seconds keeps its place.
