# 0731: The drawing area is chosen over the socket, and Bach keeps it

Status: Accepted

## Context

A drawing tablet covers the active monitor (ADR 0730). On a large monitor a small tablet then turns each short way of the hand into a long one on the screen, and with several monitors the tablet changes over whenever another one becomes active. A person who draws needs to say where the pen draws: on one monitor, or on a part of it. This record calls that the drawing area.

Such an area is chosen by looking at it, with a frame over the windows and not with four numbers in a file. The program for that comes in a later step. This record decides what it asks of Bach, so that a program by somebody else can do the same (RFC 0056).

## Decision

1. **Bach holds the drawing area, and any program chooses it over `bach-control 1`:** `tablet area active`, `tablet area ID` for a whole monitor, and `tablet area ID x=… y=… width=… height=…` for a part of it in the desktop's units. The state tells the tablets with their sizes, the area and whether Bach has kept it. The version stays 1, because names and requests were only added.
2. **An area counts at once and has no clock.** So a program can send one at the end of each drag, and a person tries it with the pen before saving it. A change of a monitor goes back after 15 seconds (ADR 0143) because it can leave a person without a picture. An area cannot: the mouse still goes everywhere.
3. **`tablet keep` writes the area down, `tablet revert` goes back to the one that is written down.** It lies in the file with the kept changes of the monitors, which gets the heading `format 5` once it holds one. Formats 1 to 4 are still read.
4. **`config.kdl` has no setting for it.** Bach never writes that file (ADR 0561), so the picker could not save there, and with two places a rule would have to say which one wins.
5. **An area belongs to a monitor by the name of its hardware and is kept together with the size that the monitor had.** After another scale, mode or turn it covers the same share of the monitor.
6. **While that monitor is unplugged, dark or a mirror, the tablet covers the active monitor.** The chosen area waits and counts again once the monitor is back on the desktop.
7. **A stroke that has begun stays on its area,** as it stays on its monitor by rule 4 of ADR 0730.
8. **Any part of a monitor is accepted.** What a person draws keeps its proportions by rule 5 of ADR 0730, so in a part of another shape a strip along two edges of the tablet does nothing. A program that wants to use the whole tablet gives the area its proportions, which the state tells. Bach does not ask for them: the right ones depend on the tablet that is plugged in, and the area outlasts it.
9. **There is one area for all tablets.**

An area across several monitors was the other choice. Monitors side by side are much wider than a tablet, so most of it would do nothing.

## Consequences

- `crates/bach-model/src/tablets.rs` has the share of a monitor, `adapter/driver/tablets.rs` the choice, `kept.rs` the file, `control/tablets.rs` the words on the socket and `wayland/pens.rs` its use. Their tests stand beside them, and `control/speaking.rs` compares the state with `docs/interfaces.md`.
- An older Bach that finds `format 5` says that the file is of another format and starts without kept changes.
- Two monitors with the same hardware name cannot be told apart, so neither can be chosen (ADR 0059). An area that was chosen before the second one came waits like that of an unplugged monitor.
- The state does not say whether a tablet feels pressure. libinput tells that only of a pen that came near.
- `bachctl` has no command for it.

## In plain words

Bach can now let your drawing tablet cover one monitor of your choice, or only a part of it, and remembers that. There is nothing to click yet: this step is for programs. The next one brings a small program that shows a frame on your screens, which you move to where you want to draw.
