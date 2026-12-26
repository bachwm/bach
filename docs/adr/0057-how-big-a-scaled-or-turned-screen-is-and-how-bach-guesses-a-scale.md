# 0057: How big a scaled or turned screen is, and how Bach guesses a scale

Status: Accepted

## Context

ADR 0050 rule 1 says how big a screen is on the desktop: its mode's size divided by its scale, after rotation. Until now there was neither a scale nor a rotation, so the size was the mode's size. ADR 0056 lets the settings file ask for both. This record says what the two are in the model, how the size is worked out, and what scale a monitor gets when nobody asked for one.

Bach guesses the scale of a monitor from its physical size and its resolution, in the steps 1, 1.25, 1.5 and 2.

Two things the division leaves open.

- A size that does not divide evenly. 1366 pixels at scale 1.5 are 910.67 units. Positions on the desktop are whole numbers (ADR 0050 rule 1), so the size must be one too.
- A monitor that tells no size, or a wrong one. The size comes from the monitor's own description. Some report nothing. Some write the shape of the picture where the size belongs: "160 by 90 millimetres" for a 16:9 screen of any size.

How others do it.

- The size: sway and wlroots cut the fraction off. GNOME looks for scales that divide the mode evenly. niri keeps the fraction.
- The guess: GNOME (`meta-monitor.c`) aims at 135 dots per inch for a screen under 20 inches and 110 above, takes the nearest quarter step up to 4, refuses a step that leaves too little room (600 by 600 units), and gives scale 1 to six sizes known to be shapes. niri follows GNOME's rule, with 800 by 480 units as the least room. sway does not guess. Windows counts from 96 dots per inch.

## Decision

1. **A scale is one of nine steps, from 1 to 3 in quarters, counted in 120ths** (`Scale`). They are the steps the settings file can ask for (ADR 0056 rule 5). Nothing else can be made into a scale, so no code that divides by one has to ask whether it is zero.

2. **A turn is one of four: upright, right, left, upside-down** (`Turn`), with the meaning of ADR 0056 rule 6. Upright is what a screen has when nothing was said.

3. **The size on the desktop** (`on_the_desktop`): a monitor turned right or left swaps its width and height. Then each side is divided by the scale and goes to the nearest whole unit, a half going up. A side never becomes 0. Example: 1366 by 768 at scale 1.5 is 911 by 512; turned right it is 512 by 911.

   Why the nearest: the units stand for the screen's real pixels. Cutting off leaves a strip of almost one unit at the right and the bottom that the desktop does not reach, which is almost three pixels at scale 3; going up makes the desktop reach as far past the screen. The nearest whole number halves both. Where the mode divides evenly, as in most common monitors, all three give the same.

4. **The guess** (`guess`), for a monitor nobody gave a scale. It takes the size of the picture in pixels and the size of the monitor in millimetres.
   - It works out how dense the pixels are along the diagonal, against an ordinary desktop monitor at 96 dots per inch. A 27 inch 4K monitor has 163 dots per inch, which is 1.7 times as dense.
   - It goes **down** to the nearest of 1, 1.25, 1.5 and 2. So 1.7 becomes 1.5. Too small a guess leaves things small and sharp; too large a guess leaves little room and is the one people have to undo.
   - It takes a step only if that leaves the screen at least as much room as 800 by 480 units (niri's number). A 7 inch handheld with 1280 by 800 pixels is dense enough for 2, which would leave 640 by 400; it gets 1.5.
   - A monitor on its side gets the same guess: the diagonal does not change.

5. **No size, no guess.** The guess is 1 when the monitor tells no size, when either side is 0, and when the size is one of the six that are shapes and not sizes: 1600 by 900, 1600 by 1000, 160 by 90, 160 by 100, 16 by 9 and 16 by 10 millimetres, either way round. These are GNOME's six. A real monitor of exactly such a size gets 1, which is the safe side.

6. **The guess is made for the picture the screen shows.** A screen that steps down to a lower mode (ADR 0054) is guessed again for that mode, so that things keep about the same size on the glass.

7. **A scale in the settings file wins over the guess** (ADR 0050 rule 9). That choice is made where the settings meet the monitors, in the PR that follows.

8. **The arrangement does not change.** `layout` takes a size for every screen and never asked where it came from. A screen whose size on the desktop changed is put in a row again with its set, in the remembered order (ADR 0050 rule 5). So the first start after a scale or a turn is written into the file rows that set once, and the result is remembered like any other.

9. **The output model does not change.** Scale and turn change nothing the kernel is asked for: Bach turns and scales its own picture. So no command, no answer and no rule of the reconcile loop knows about them.

## Consequences

- `bach-model`: the new module `scale` holds `Scale`, `Turn`, `on_the_desktop`, `guess` and `believable`. It uses whole numbers only, so the same input gives the same answer on every machine.
- Where the rule differs from GNOME's and niri's: a 14 inch laptop with 1920 by 1200 pixels gets 1.5 here and 1.25 there; a 23.5 inch 4K monitor gets 1.5 here and 1.75 there. A 27 inch 4K monitor gets 1.5 in both. The differences follow from counting from 96 and going down, which is this rule. The guess never goes above 2, theirs goes up to 4. A file can ask for up to 3.
- Tests: the nine steps and nothing else; the size at scale 1, at steps that divide evenly and at steps that do not; a side never 0; the swap for right and left and none for upside-down; thirteen common monitors; every width of a 16:10 screen from 100 to 700 millimetres against the rule worked out with fractions; the guess is always one of the four, the same for a monitor on its side, never higher for a larger monitor and never lower for more pixels; the room a guess must leave, at the edge; no size, a side of 0 and the six shapes.
- Nothing in `bach-core` uses this yet. The next PR reads the monitor's size in millimetres, matches the blocks of the settings file to the monitors, feeds the sizes to the arrangement, draws Bach's picture scaled and turned, and checks it in the VM.
- No planted bug: the planted bugs of the model are caught by its scenarios and random runs, and these are pure functions with their own tests. The next PR, which lets the arrangement see them, adds scenarios and planted bugs.

## In plain words

Every screen now has a scale and a turn in Bach's model, and Bach can work out how big the screen is on the desktop from them.

- A 4K monitor at scale 1.5 is 2560 by 1440 on the desktop.
- A monitor standing on its side swaps width and height.
- When a size does not divide evenly, Bach takes the nearest whole number.

For a monitor without a scale in the settings file, Bach guesses one from how dense its pixels are: 1, 1.25, 1.5 or 2, always the lower one when in doubt. A monitor that does not say how big it is gets 1.

| Monitor | Guess |
| --- | --- |
| 24 inch, 1920 by 1080 | 1 |
| 27 inch, 2560 by 1440 | 1 |
| 27 inch, 4K | 1.5 |
| 14 inch laptop, 1920 by 1200 | 1.5 |
| 14 inch laptop, 2880 by 1800 | 2 |
| 55 inch TV, 4K | 1 |

Nothing on a real screen changes with this PR. The next one connects it.
