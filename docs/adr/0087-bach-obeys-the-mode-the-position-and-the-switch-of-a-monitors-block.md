# 0087: Bach obeys the mode, the position and the switch of a monitor's block

Status: Accepted

## Context

A monitor's block in the settings file can give its mode and its position and switch it off (ADR 0085). The model can say which mode a monitor gets for a wanted one, which screen the file never switches off, and whether the positions fit together (ADR 0086). Nothing used either: Bach read the three lines and said that it does not obey them yet.

This record makes the real screens do it, when Bach starts. The model left these things to `bach-core`:

- which monitors count when the model is asked who stays lit;
- how a monitor that the file switches off is kept dark;
- how the chosen mode reaches the screen;
- what Bach says, and what it writes into the black box.

The settings are still read once, at the start. Reading them again while Bach runs comes in the next PR, and a lit screen that changes its mode in place after that.

## Decision

1. **The wanted mode goes first in the monitor's list.** After every look at the hardware Bach asks the model for the closest mode of each monitor whose block has a `mode` line (ADR 0086 rules 1 to 5), and puts that mode first in the list it hands the output model. The first mode is the one a screen is lit with, and the top of its ladder (ADR 0054 rule 2). So the test before a new screen (ADR 0055) and the step down work for a wanted mode as for any other, and a screen never gets a bigger picture than was wanted.

2. **A mode that is not as wanted is said once.** `the monitor "DEL-U2720Q-7K3" (place 2) has no mode of 1234x567; it gets 3840x2160 at 60 Hz, its own best mode`, or `... has no mode 2560x1440 at 144 Hz; it gets 2560x1440 at 59.951 Hz, the nearest rate at that size`. It is said again only when the answer changes or the monitor was away in between. A rate within half a hertz is as wanted and nothing is said. Nothing is said about a monitor while the file keeps it dark: its mode is said when it comes on.

3. **A monitor that the file switches off is not shown to the output model.** For the model its socket is empty. So the model never lights it, and switches it off when it is lit, with the rules it already has for a monitor that left. Nothing new is asked of the kernel.

4. **It keeps its place.** The monitor is connected, so its place stays open (ADR 0028) and its number is not given to another. It has no spot on the desktop, it is not part of the set Bach remembers (ADR 0050), and no monitor can mirror it: a monitor whose block mirrors a switched-off one is an ordinary screen, as when the monitor to copy is not there (ADR 0084).

5. **Who counts for the last lit screen: every open place that can show a picture.** That is every monitor that is connected and every one that is held through a short unplugging, except a connected monitor that cannot be lit as it stands: one that offers no mode, or one that no controller of the card can drive. Take a laptop whose file switches its own screen off, with a monitor on a dock that the kernel calls connected and gives no mode. That monitor keeps its place, and it does not keep the laptop's screen dark. Bach asks the model (`stays_lit`, ADR 0086 rule 7) with the ones that count. When the file switches every one of them off, the lowest of them stays on against the file. A controller that is only busy for a moment (ADR 0039) still counts as one that can drive the monitor, so a frame that is owed does not bring a switched-off screen on. A monitor that is held counts as it counted when Bach last saw it connected: one that could not be lit then does not begin to count because its plug is pulled. Bach keeps that by place and forgets it when the place is closed.

6. **A held monitor that could show a picture counts as there.** Take a laptop whose file switches the laptop's own screen off, with one external monitor. Pull the monitor's plug for a moment: the laptop's screen stays dark, as the desktop stays as it was through any short unplugging (ADR 0051). Only when the grace period is over and the place is closed does the laptop's screen come on. Bach looks at the hardware again at that moment for this reason; until now a closed place changed only the arrangement. The hold keeps a picture that was there. It never takes one away: pull the plug of a monitor that offered no mode, and the screen that was lit beside it stays lit through the grace period.

7. **What Bach says about the switch, once per change.** `place 1 is the monitor "BOE-0A1B": switched off by the settings`, and when the file leaves nobody on, `the settings switch off every monitor that can show a picture; the monitor "BOE-0A1B" (place 1) stays on`. A monitor that comes on again gets the ordinary line that names a place (ADR 0080 rule 6).

8. **Positions go with the screens to the arrangement.** Each screen that Bach puts on the desktop carries the position of its monitor's block (ADR 0086 rule 8). The model obeys them when they fit together, moves nobody while a monitor is held, and does not remember an arrangement that came from the file (ADR 0086 rules 10 to 15).

9. **Positions that do not fit together are said once.** `the positions the settings give the monitors "A" (place 1) and "B" (place 2) overlap; Bach obeys no position and arranges the screens itself`, or `the position the settings give the monitor "C" (place 3) leaves it apart from the others; ...`. It is said again when the reason changes, not on every arranging.

10. **The black box gets place numbers and never a name** (ADR 0058): a `mode` record `place 3 wanted 1234x567 mhz None gets 1024x768 mhz 60004 OtherSize`, a `look` record `place 1 switched off` or `place 1 stays on, all switched off`, and a `positions` record `not obeyed: places 1 and 2 overlap`, `not obeyed: place 3 stands apart` or `obeyed, or none given`.

11. **A file that switches every screen off is a file that works.** Bach keeps its copy as the last settings that worked (ADR 0044). With rule 5 such a file never leaves a person without a picture while any monitor can show one.

12. **The line "this Bach reads them and does not obey them yet" goes away**, as ADR 0085 said it would.

13. **A value written without quotes is told to go in quotes.** `mode 1920x1080` is stopped by the rule for numbers before any setting sees it. That rule's message now ends with "a text goes in quotes". The reader's syntax still knows no setting by name.

14. **Not in this record:** reading the file again while Bach runs; a lit screen that changes its mode in place; `bachctl status` leaves a switched-off monitor out, like an empty socket, until the display commands name it; applications are told nothing; a laptop lid; a monitor that has a mode and a controller and still fails to light counts as there, and whether one that Bach has stopped trying should count is left to a later record.

## Consequences

- `bach-core`: `Wish` carries the wanted mode, the position and the switch, and `settings::not_obeyed_yet` is gone. The driver keeps what each open place is called. After a look at the hardware it puts the wanted modes first (`wanted_first`), takes the switched-off monitors out of what the model is shown (`switch_off`), and gives every screen's wish to the arrangement. When a place is closed and the file switches anything off, it raises a look at the hardware (rule 6).
- A monitor that is switched off and is the only one keeps running, and Bach says so every time that comes about. A person who wants a dark machine has no way to get it from the file. That is wanted: a file is not the place to switch the last picture off.
- With rule 6 a laptop whose only external monitor is unplugged shows nothing for the grace period (3 seconds unless the file says otherwise). That is the price of not relighting the laptop's screen on every flicker of a dock.
- With rule 3 a switched-off monitor looks to the output model like an empty socket. When the file is read again later and the line is gone, the monitor arrives for the model like a newly plugged one.
- Tests in `bach-core`: a monitor is lit with the mode its block wants; a mode the monitor lacks gets the closest one and Bach says it once; a wanted mode that the display refuses steps down from there; how a rate is written; a switched-off monitor stays dark and keeps its place; the last screen stays on and Bach says so; it comes on when the other is given up, and not before; a monitor without a mode, or one no controller can drive, does not keep the switched-off one dark, and the switched-off one goes dark when the other can be lit; controllers that are busy for a moment do not bring it on; when all are switched off the one that stays on is one that can be lit, and it stays lit while the other is unplugged, held and given up; a held monitor that could not be lit does not switch the lit one off, and one that could be lit counts while it is held; a switched-off monitor is told its other mode only when it comes on; a mirror of a switched-off monitor is an ordinary screen, and a switched-off monitor that asks to mirror copies nobody; a name that arrives late brings its block with it; the name of a place goes when the place is given up; positions are obeyed and not remembered; positions that overlap or stand apart are said once, also when the screens are arranged again; three monitors with the VM test's file end as the VM test expects.
- The VM test gets a seventh run with a settings file for three screens: the first is switched off, the second wants 800 by 600 and stands to the right, the third wants a size it lacks and stands at the corner. Screens two and three must be lit and the first dark, Bach's last line must be `3 at 0,0 1024x768, 2 at 1024,0 800x600`, Bach must have said which monitor is switched off and which gets another mode, and the black box must hold both by place number and no name.
- Eight planted VM bugs (`vm/planted-bugs.toml`): a switched-off monitor is lit all the same; the switch is lost on the way from the settings; the wanted mode is not the one the monitor is lit with; the positions do not reach the arrangement; Bach keeps quiet about another mode; Bach does not say which monitor is switched off; the black box is not told of the switch; the black box is not told of the other mode.
- The VM's screens take every mode they offer, so the VM test cannot show a wanted mode that is refused. That rests on the driver's test and on the ladder's own tests. The VM's screens also always offer a mode and a controller, so rule 5's exception rests on the driver's tests.

## In plain words

Bach now does what these three lines say.

```kdl
output "BOE-0A1B" {
    screen off
}
output "DEL-U2720Q-7K3" {
    mode "2560x1440@144"
    position x=0 y=0
}
output "DEL-P2419H-9XX" {
    position x=2560 y=0
}
```

- The laptop's screen stays dark. The first Dell runs at 2560 by 1440 and 144 Hz and stands on the left, the second stands to its right.
- If a monitor has no such mode, it gets the closest one and Bach says which.
- If the positions overlap or leave a gap, Bach says so and arranges the screens by itself.
- If the file switches off every monitor that can show a picture, one stays on anyway, and Bach says which. Unplug both Dells and the laptop's screen comes on after the grace period.
- A monitor that is plugged in and cannot show a picture, because it offers no mode, does not keep the laptop's screen dark.
- All this happens when Bach starts. Changing the file while Bach runs comes next.
