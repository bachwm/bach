# 0080: A monitor's block shapes its screen on the desktop

Status: Accepted

## Context

The settings file can give one monitor a scale and a turn (ADR 0056). The model knows how big a scaled or turned screen is on the desktop and which scale to guess (ADR 0057). A monitor has a name a block can use (ADR 0059). Until now `bach-core` read the blocks and applied none, and said so at its start (ADR 0056 rule 8).

ADR 0058 left one thing to the PR that applies the blocks: how the black box tells which screen got which scale and turn, without a monitor's name.

`bach-core` tells applications nothing about screens yet, and the only picture on a screen is Bach's own. So a scale and a turn show in three places: where the screens sit on the desktop, what Bach says, and the picture Bach draws.

## Decision

1. **Every lit screen has a scale and a turn.** They come from the block that carries the monitor's name (ADR 0059). What the block does not say, and everything for a monitor without a block, is filled in: the scale is Bach's guess (ADR 0057), and the screen is not turned.

2. **The guess takes the monitor's size from the kernel.** The kernel gives a width and a height in millimetres for every socket; it takes them from what the monitor says in whole centimetres. Mutter, wlroots and niri go by the same two numbers. Bach does not read the size out of the EDID a second time. A monitor without a size, or with one of the sizes ADR 0057 does not believe, gets scale 1.

3. **The size on the desktop is the scaled and turned one.** The arrangement of ADR 0050 and 0051 works with the size ADR 0057 gives. A set of monitors that Bach remembers with other sizes is put in a row again, once (ADR 0050 rule 5).

4. **A block is for every connected monitor that carries its name, and for none when none does.** Two monitors with one name both obey it (ADR 0059 rule 7). A block for a monitor that is not connected does nothing (ADR 0056 rule 7).

5. **A name that changes changes the block.** A monitor that says who it is late (ADR 0038) is called by its port until then. From the moment it has its own name, the block with that name counts, and the desktop is arranged with the new size.

6. **Bach says what each monitor is called.** When a place first has a scale and a turn, and whenever the name, the scale or the turn of a place changes, Bach prints one line: `place 1 is the monitor "DEL-U2720Q-Z123": scale 1.5 (from the settings), not turned`. A guessed scale reads `(Bach's guess)`. This is where a person reads the name to write into a block. The line goes to Bach's own output only. At most 64 such lines are printed in one run.

7. **The black box tells a screen by its place.** A record of the kind `look` holds the number of the place, the scale in 120ths, the turn and whether the scale was guessed, each time rule 6 prints a line. It never holds a name. That settles what ADR 0058 rule 4 left open.

8. **The last line tells the scale and the turn.** After a place's size it says `scale 1.5` when the scale is not 1 and `turned right` when the screen is turned. A screen at scale 1 that is not turned reads as before.

9. **The line "this Bach does not scale or turn a screen yet" goes away**, as ADR 0056 rule 8 said it would.

10. **Not in this record:** the picture Bach draws is not turned yet (the next PR); applications are told nothing; changing a block while Bach runs; showing the names with `bachctl`.

## Consequences

- A monitor without a block no longer always counts as scale 1. A 27 inch 4K monitor is 2560 by 1440 on the desktop from now on, also in safe mode: the guess is not a setting.
- `bach-core`: a scan keeps the kernel's size for each socket (`Facts.millimetres`). `adapter::called` names the connected monitors, `adapter::shape` gives one its scale and turn from the blocks (`Wish`) or the guess. The driver passes each lit screen's mode through `on_the_desktop`, keeps what each place got (`looks`), prints rule 6's line through `Display::tell`, which is not recorded, and writes rule 7's record. `settings::wishes` turns the blocks into what the driver takes; `settings::not_applied_yet` is gone.
- The names are only in what Bach prints. Whoever passes that output on passes the end of a serial number on with it.
- Tests in `bach-core`: a block's scale and turn give the sizes on the desktop; a monitor without a block gets the guess from its size, and scale 1 without a believable size; a block with only a turn or only a scale; two monitors with one name; blocks that name nobody, or a name in other letters; the name is told once and again when it changes, and no record of the black box and no remark holds it; a monitor that names itself late; a monitor that is gone for good leaves nothing behind; the scale is told the way the settings file writes it; every scale the settings file may name is one the model takes; the last line.
- The VM test gets a fifth run with a settings file: it starts Bach with both screens, a block that scales the first to 1.5 and one that turns the second to the right. The imaginary screens say nothing about themselves, so the blocks name them by port. The last line must give 683 by 512 with `scale 1.5` and 768 by 1024 with `turned right`, side by side; Bach must have said what the scaled monitor is called; the black box must hold both `look` records and no name. Bach never waits for its black box (ADR 0045), so the run gives the two records up to 3 seconds to appear before it stops Bach, and reads the black box after Bach has ended.
- Five bugs are planted for the VM test (ADR 0024): a block's scale is not used, a turned screen keeps its width and height, the first block is taken for every monitor, the name is not told, and the black box is told the name.

## In plain words

Until now Bach read what your settings file says about a monitor and did nothing with it. Now it does.

```
output "DEL-U2720Q-Z123" { scale 1.5; }
```

With this block your 4K monitor counts as 2560 by 1440 on the desktop, and the screens beside it are placed against that size. `turned right` swaps its width and height.

A monitor you wrote no block for gets a scale Bach guesses from its size. A small, dense screen gets a bigger scale; when Bach cannot tell, it takes 1.

When Bach starts, it prints one line for every monitor: its place, what it is called, its scale and its turn. Copy the name from that line into a block.

One thing is still missing: the picture Bach itself draws is not turned yet. That is the next small step.
