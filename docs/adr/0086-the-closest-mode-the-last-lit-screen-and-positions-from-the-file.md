# 0086: The closest mode, the last lit screen, and positions from the file

Status: Accepted

## Context

A monitor's block in the settings file can give its mode and its position and switch it off (ADR 0085). The reader knows the file only. What Bach does with those three lines for the monitors that are connected right now has cases the file cannot settle:

- the monitor has no mode of the wanted size, or none at the wanted rate;
- the file switches off every monitor that is there;
- the positions of the monitors that are there overlap, or leave one standing apart, or place only some of them.

A wanted mode that the monitor lacks means the closest working one, with a warning; of the same size the closest rate, and without the size the monitor's own best mode. For the other two: the file never switches off the last lit screen, and positions that do not fit together are not obeyed; Bach says which and arranges the screens itself.

All three are pure questions: modes, place numbers and positions in, an answer out. So they belong to `bach-model`. `bach-core` asks them in the next PR; until then nothing on a screen changes.

## Decision

1. **Which mode a monitor gets for a wanted one** (`closest`). It takes what the file wants, a size and perhaps a rate, and the monitor's list of modes, whose first mode is the monitor's best (ADR 0054 rule 2). It answers with one mode of that list and with how well it fits: as wanted, another rate, or another size. Apart from which mode is first, the order of the list plays no part.

2. **A size and a rate: the mode of that size whose rate is nearest.** When two are as near, the faster one. A rate less than half a hertz away counts as the wanted one, because monitors offer 59.951 or 143.998 where a person writes 60 or 144. Half a hertz away or more is another rate, which Bach will say.

3. **A size alone: the monitor's best mode when that has the size, otherwise the fastest mode of that size.** So `mode "2560x1440"` on a monitor whose best mode is 2560 by 1440 changes nothing, also when the monitor has a faster mode of that size; a person who wants the faster one writes the rate. For a size that is not the best mode's there is nothing the monitor prefers, and the fastest is the best guess.

4. **A size the monitor lacks: the monitor's best mode**, whatever rate was wanted. Bach does not look for a size that is "near": a picture of another shape or another sharpness is not what was asked for, and the monitor's own choice is the safest picture.

5. **A monitor without modes has no answer.**

6. **The chosen mode is the top of the monitor's ladder** (ADR 0054 rule 2). The caller puts it first in the list it gives the output model. So a screen that the display refuses still steps down by itself, from the wanted mode, and never to a bigger picture than was wanted.

7. **The file never switches off every screen** (`stays_lit`). It takes the monitors that count, each with whether the file switches it off. When the file switches off every one of them, the one with the lowest place stays lit against the file, and Bach will say so. When one is left on, nobody stays lit against the file. Who counts is the caller's matter, decided with `bach-core`'s part.

8. **A position is a wish that comes with a screen.** `Screen` in the arrangement (ADR 0050) gains `wished`, the position the file gives that monitor. It is the top left corner of the screen's rectangle on the desktop, in desktop units: the rectangle as it is after the monitor's scale and turn (ADR 0057), so for a monitor on its side the corner of the upright picture. The ordinary way to arrange looks at the wishes of the screens it is given, before the memory and before where the screens stand.

9. **Positions count from the top left corner of what they place.** The screens that have a wish are moved together so that their bounding box starts at 0,0 (ADR 0050 rule 1). So only the distances between positions matter. One screen with a position stands at the corner, wherever the file put it, and a file written for three monitors still places two of them when the third is not there and they touch.

10. **Wishes that are sound together are obeyed.** Sound is ADR 0050 rule 2 for the screens that have a wish: no two overlap, and every one touches another along a side, directly or through others. The arrangement then says that it goes by the file (`Basis::File`).

11. **A screen without a wish goes to the right** of everything placed so far, top edges aligned, in the order of the sockets, as a newcomer always does (ADR 0050 rule 4). The memory is not asked for it: a file that places some monitors is in charge of the whole desktop.

12. **Wishes that are not sound together are not obeyed, none of them.** The screens are then arranged as if the file gave no position: by the memory, or where they stand, or in order. Obeying some of the wishes would give an arrangement nobody asked for. The arrangement tells why (`Layouts::unsound`): two places that overlap, the pair with the lowest numbers, or one place that stands apart, the lowest that cannot be reached from the lowest place with a wish. Two monitors with the same position overlap. The reason is found where the file put the screens, before they are moved to the corner, so positions at the far ends of the numbers get their true reason. The answer stays until the next ordinary arranging, which sets it afresh.

13. **An arrangement from the file is not remembered.** `Layouts::remember` answers no while the desktop goes by the file. The file is where that arrangement is kept; the memory is for arrangements made while Bach runs.

14. **When the file stops giving positions, the screens go by the memory, or stay.** A set that Bach remembers gets its remembered arrangement back. A set it does not remember stays where the file had put it, and that is then an arrangement like any other, remembered once it has stood still.

15. **While a monitor is held, a position moves nobody** (ADR 0050 rule 6, ADR 0051 rule 3). `Layouts::arrange_around` does not look at wishes. They are obeyed when the last hold ends and the driver arranges the ordinary way. One exception, which the memory has too: while nothing is shown there is nobody to hold still, so arranging around a held monitor on an empty desktop is ordinary arranging, and the wishes count at once.

16. **Positions far outside any desktop cannot break the arithmetic.** The reader keeps them within a million units (ADR 0085). The model takes any number: distances are worked out in a wider type, and a screen that would land beyond the largest number stands apart or overlaps, which rule 12 answers.

## Consequences

- `bach-model`: the new module `wanted` with `Wanted`, `Fit`, `Chosen`, `closest`, `stays_lit` and `NEAR_MHZ`; in `layout`, `Screen.wished`, `Basis::File`, `Unsound` and `Layouts::unsound`. `bach-core` gives every screen no wish for now, so Bach behaves as before.
- A file written for the desk and used on the road can leave positions that do not touch, because the monitor between two others is missing. Bach then arranges those screens itself and says so, every time that set is arranged. A person who minds can give fewer positions.
- With rule 3, a size alone never picks a faster mode than the monitor's best at that size. With rule 6 the ladder then never goes above it either.
- With rule 14 an arrangement that came from the file can end up in the memory after the positions are taken out of the file. That is wanted: nothing jumps because a line was deleted.
- Tests in `bach-model`: for the mode, a size and a rate the monitor has; rates within and at half a hertz; the nearer of two and the faster of two as near; a rate and a size the monitor lacks; a size alone with and without the best mode's size; an empty list; the order of the list; and every wish over four sizes and 300 rates is answered with a mode of the list, of the size when there is one, and no mode of that size is nearer. For the last screen: nobody, one, several, in any order. For positions: obeyed as given; moved to the corner from far and from negative numbers; screens without a wish to the right by socket; the file before the memory and before the desktop; a changed position moves the same screens; not remembered; what happens when the wishes go; overlapping by one unit and standing on one spot; a gap of one unit, a corner, the far ends of the numbers; the true reason for positions at the far ends; nothing moves during a hold, except on an empty desktop; and 4,000 random sets of up to four screens are each either obeyed with every distance kept, or not obeyed with a reason that is true (for a screen that stands apart, the test walks the touching sides itself and expects the lowest place it cannot reach), and always sound.
- Nineteen planted bugs (`crates/bach-test/planted-bugs.toml`): nine for the mode and the last screen, ten for positions. Each is caught. One older bug's text moved with the code it breaks.

## In plain words

Bach can now work out three things about the new lines in a monitor's block. Nothing on a screen changes yet; the next PR makes the real screens obey.

- **Which mode you get.** You write `mode "2560x1440@144"`. If the monitor has that, you get it; 143.998 counts as 144. If it has that size only at 60 and 120, you get 120, the nearest, and Bach will tell you. If it has no 2560 by 1440 at all, you get the monitor's own best mode, and Bach will tell you.
- **The last screen stays on.** If your file says `screen off` for every monitor that is connected, one of them stays lit anyway, the one with the lowest number. Otherwise you would sit in front of a dark desk.
- **Where the screens stand.** Positions from the file win over what Bach remembers. A monitor without a position goes to the right of the others. If two positions overlap, or one monitor would stand apart from the rest, Bach obeys none of them, arranges the screens itself and will say which monitors do not fit.
