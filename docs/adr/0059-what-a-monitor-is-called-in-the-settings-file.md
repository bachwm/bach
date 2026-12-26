# 0059: What a monitor is called in the settings file

Status: Accepted

## Context

A block of the settings file names one monitor by a text (ADR 0056). ADR 0012 decided what kind of text: the monitor's identity, not the socket it is plugged into, so that a block follows the monitor when a dock renumbers its sockets. The shape is decided there: maker, model and the end of the serial number, as in `DEL-U2720Q-7XYZ`; maker and model for a monitor without a usable serial number; the port for a monitor that does not say who it is.

Nothing in the code makes such a name yet. The identity key of ADR 0025 holds the maker's three letters, the product's number and the serial number, and no model text. Before a block can be applied, the name needs an exact form: a block is compared with it byte for byte (ADR 0056 rule 2).

What a monitor says about itself is its EDID. Bach keeps the first 128 bytes of it (ADR 0029). They hold the maker's three letters, a product number, a serial number as a number, and up to four small fields, one of which may hold the model as a text of at most 13 characters (`DELL U2720Q`) and one the serial number as a text.

sway and niri name a monitor by maker, model and the whole serial number, with spaces between them. Bach's name is shorter, has no space, and holds only the end of the serial number.

## Decision

1. **A monitor that says who it is is called `MAKER-MODEL-END`.** The maker is the three capital letters of its EDID. The name is made from what the monitor says and from nothing Bach remembers. So a monitor has the same name in every socket and after every restart as long as it says the same about itself. Some monitors do not: one may give another product number on its HDMI input than on its DisplayPort input. Whether Bach still knows such a monitor as the same one is ADR 0025's matter and not the name's: it does where the monitor writes its serial number as text and no other monitor of that maker, connected or remembered, carries the same text, and then a place Bach still remembers for it stays. A serial that is only a number, or one that several share, does not carry a monitor through such a change, and Bach takes it for a new one. Either way its name changes with what it says, and a block written for the other name no longer counts. A name a person chooses for a monitor, which rule 9 leaves to a later record, is the way to cover that.

2. **The model is the monitor's own model text, tidied.** Letters, digits, `.`, `_` and `+` stay as they are, in the case the monitor wrote them. Every run of other characters becomes one `-`, and none stays at the start or the end. A first word that begins with the maker's three letters, in capitals or not, only repeats the maker and is left out when more follows: `DELL U2720Q` of maker `DEL` gives `U2720Q`. A maker's word that does not begin that way stays: `LG ULTRAGEAR` of maker `GSM` gives `LG-ULTRAGEAR`.

3. **A monitor without a model text gets its product number.** Four digits in base 16, in capitals: `BOE-0A1B`. That is what most laptop panels get. A model text that cannot be read counts as none. So does one in which no letter or digit is left, also after the maker's word is left out: a model of only `.`, `_` and `+` would tell two products apart by nothing.

4. **The end is the last four letters and digits of the serial number.** The serial number written as text comes before the one written as a number, as for the identity key (ADR 0025). Characters that are neither letters nor digits are left out before the four are counted. A serial number that is only a number is written in base 10. A shorter serial number is taken whole. A monitor without a usable serial number, or with one of the placeholders ADR 0025 names, has no end: its name is `MAKER-MODEL`.

5. **A monitor that does not say who it is is called by its port.** `port:` and then the kernel's word for the kind of socket, a `-` and the socket's number: `port:HDMI-A-1`. Behind hubs, the port of every hub on the way follows after a `/`: `port:DP-2/1/3`. A kind the kernel's list does not have yet is written as its number. Such a name follows the port, not the monitor. No name of rule 1 can look like it: those have no `:`.

6. **The graphics card is no part of a port's name.** Bach drives one card at a time, so kind and number name one socket among those it sees. When Bach drives several cards, a later record adds a form that names the card; the short form keeps its meaning where it names one socket.

7. **A name is not unique.** Two monitors of one model without a usable serial number carry the same name, and so do two whose serial numbers end alike. A block with that name is for each of them. The numbered names of ADR 0012 (`-2`, `-3`) are for the names applications see, which must be unique; the settings file uses the name without a number.

8. **A name can change while the monitor stays plugged in.** A monitor that says who it is late (ADR 0038) is called by its port until then. A block is for the monitors that carry its name at that moment.

9. **Not in this record:** applying a block to a monitor and telling a person the names of the connected monitors (the next PR), other names for monitors that a person chooses, and the unique names applications see.

## Consequences

- `bach-model`: `identity::name(edid, port)` gives the name. It is pure and reads only the first 128 bytes. Nothing calls it yet.
- A name of rule 1 is at most 22 bytes long. A name of rule 5 fits the 128 bytes a block's name may have (ADR 0056) for every chain of hubs that DisplayPort allows; a longer one could not be written in a block.
- A name holds the end of a serial number. The black box never records one, nor anything made from one (ADR 0058). The PR that shows names prints them to Bach's own output only.
- The rule about the first word is a guess at what a maker writes. Where it guesses wrong the name is longer or shorter than a person would choose, and still the same every time.
- Changing any of these rules later changes names, so blocks that work would stop matching. A later record that changes one has to say what happens to such files.
- Tests in `bach-model`: the example of ADR 0012; first words that repeat the maker and first words that do not; the characters that stay and those that become a dash; no model text, an empty one, one without a letter or digit (of characters that are dropped, of characters that stay, and after the maker's word is left out), one that cannot be read; the end of a text serial, of a number, of a short one, of one with other characters, and none for a placeholder; ports of several kinds, behind hubs, of a kind unknown to the list; the card left out; one name in every port for a monitor that says who it is; for every printable character in the model and the serial, a name of at most 22 bytes made of the allowed characters only.
- Three bugs are planted in it (ADR 0017): the first word that repeats the maker stays in the name, the end of a serial is counted before its other characters are left out, and the name of a port leaves out the hubs on the way. The VM test cannot see a name yet; the PR that applies the blocks adds its planted bugs there.

## In plain words

To give one monitor its own scale or turn, your settings file has to say which monitor you mean. This record fixes what you write.

A monitor is called by what it says about itself: its maker, its model, and the last four characters of its serial number. A Dell U2720Q whose serial number ends in Z123 is

```
output "DEL-U2720Q-Z123" { scale 1.5; }
```

It keeps that name in whatever socket you plug it, so the block follows the monitor. The name comes from what the monitor says. A few monitors say something else on another input, for example on HDMI instead of DisplayPort; such a monitor then has another name there.

A laptop's own screen usually says no model. It gets a number instead, like `BOE-0A1B`.

A monitor that says nothing about itself, which is rare, is called by where it is plugged in, like `port:HDMI-A-1`.

Two monitors of the same model that give no serial number get the same name. A block with that name then counts for both.

You will not have to work a name out. Bach will tell you the names of the monitors it sees; that comes with the next step.
