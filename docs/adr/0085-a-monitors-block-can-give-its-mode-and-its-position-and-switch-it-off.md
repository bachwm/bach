# 0085: A monitor's block can give its mode and its position and switch it off

Status: Accepted

## Context

A monitor's block can say how big things are drawn on it, how it stands, and which monitor it mirrors (ADR 0056, 0082). Three things a person wants to say about a monitor are still missing: which mode it runs in, where it sits on the desktop, and that Bach should leave it dark. The roadmap's M3 asks for all three, and ADR 0056 rule 9 kept them for later.

They come now for the same reason the block came early: until `bachctl` exists, only the settings file can ask for them, and the VM test can check nothing that cannot be asked for. Two pieces of M3 wait for exactly this. A screen that is on can only be shown to change its mode once something asks it to, and Bach can only be shown to follow a changed file once the file can say things that are seen on the screens.

A mode is written as one text, the way niri writes it, and not as named numbers. Sway's form is close and is not accepted as it is: sway leaves the quotes out and may end the rate in `Hz`. The file has one form for each setting (ADR 0012), so the message for a mode that is not understood shows the form and says that nothing follows the rate, `@60` and not `@60Hz`.

This record is about what the file can say and what is refused when it is read. Obeying the lines comes with the next PRs, each with its own record.

## Decision

1. **`mode` is one text: the size, and the refresh rate if wanted.**

   ```kdl
   output "DEL-U2720Q-7XYZ123" {
       mode "3840x2160@60"
   }
   ```

   `mode "3840x2160"` gives the size alone. A mode is copied more often than it is typed, from another compositor's file or from what a tool prints, and this is the form people find there.

2. **The text has one exact shape.** The width, a lowercase `x`, the height, and then perhaps `@` and the rate. The width and the height are whole numbers from 1 to 16384, in plain digits, with no leading zero, no sign and no space. The rate is in hertz, from 1 to 1000, written whole or with one to three digits after the point. Nothing else may stand in the text: no mark for an interlaced mode, no colour depth, no word such as `preferred`. Bach keeps the rate in thousandths of a hertz, so `59.94` is kept exactly.

3. **A rate may end in zeros.** `60`, `60.0` and `60.000` are the same rate and all are accepted. Everywhere else the file has one way to write a value (ADR 0012); here that would refuse what tools print, which is `60.000`, and would defeat the reason for rule 1.

4. **The reader does not know monitors.** It cannot tell whether a monitor has the mode. What Bach does when it has not (the closest mode that works, with a warning, as ADR 0050 says), and which rate a size without a rate means, belong to the record of the next PR.

5. **`position` names two whole numbers, `x` and `y`.**

   ```kdl
   output "BOE-0A1B" {
       position x=2560 y=0
   }
   ```

   Both must be there, each once, in either order. Each is a whole number from -1000000 to 1000000. It is the top left corner of the monitor on the desktop, in the desktop's units (ADR 0050 rule 1). A number below zero is allowed, because people place a monitor to the left of or above the one they think of as the first; Bach moves the whole arrangement so that its corner is at 0, 0, as it does with every arrangement. `-0` is refused: zero has one way to be written.

6. **Positions are not compared between blocks.** Two blocks may give the same position. The monitor at home and the monitor at the office can both be at 0, 0, and they never meet. Whether the positions of the monitors that are there fit together is decided when they are there, and comes with the next PRs.

7. **`position` and `mirror` in one block are an error.** A monitor that mirrors takes no spot on the desktop (ADR 0084), so a position would say nothing. The error is reported at whichever of the two lines comes second, with the line of the other, as for `scale` and `mirror` (ADR 0082 rule 6). `mode` and `mirror` go together: mirrored screens each keep their own mode (ADR 0050 rule 9).

8. **`screen off` leaves a monitor dark; `screen on` says the opposite.** They are words without quotes, as every switch is (ADR 0012 rule 2). The other lines of the block may stay: they say how the monitor is wanted once it is on again.

9. **`screen on` is kept apart from saying nothing.** Today both mean that the monitor is used. They will differ once a monitor can be switched off with `bachctl` and Bach remembers that: a file that says `screen on` wins over what is remembered, and a file that says nothing about it does not (ADR 0012 rule 3). So the settings keep three states: off, on, and not said.

10. **Until Bach obeys these lines, it says so.** `bach-core` prints one line at its start when the settings hold any of them: how many there are, and that it reads them and does not obey them yet. A line `screen on` is not counted: the monitor is on, so nothing is left undone.

11. **The black box is told the mode, the position and the switch of each block.** None of them is a name or made from one (ADR 0058). They join the facts the settings line already tells for each block.

12. **Not in this record:** obeying any of the three; what happens when positions do not fit together; whether the last screen can be switched off; changing the file while Bach runs.

## Consequences

- `bach-config`: `Output` gets `mode: Option<Mode>` (`width`, `height`, `refresh_mhz: Option<u32>`), `position: Option<Position>` (`x`, `y`) and `screen: Option<Switch>` (`On`, `Off`). The ranges are constants beside the others. No `Output` has both a position and a mirror, because a file with any mistake is refused as a whole; the reader itself may hold both for a moment.
- The check for two lines that cannot share a block is now one list of pairs with the reason for each, so the message for `scale` and `mirror` is unchanged and a later pair is one more entry.
- `position` is the first setting read by its properties. A property it does not know, a property given twice, a value that is not a whole number in range and a missing property are each reported at their place; a line that is misshapen in several ways gets the sentence that says what `position` takes once.
- `bach-core`: `settings::not_obeyed_yet` is the line of rule 10 and goes away with the PR that makes Bach obey. `settings::without_names` adds the three facts to each block, so the settings line of a file with blocks is longer; the line of a file without blocks is unchanged.
- A file with these lines is accepted, so Bach keeps its copy as the last settings that worked (ADR 0044). A Bach from before this record refuses such a file, as it refuses any setting it does not know.
- Tests in `bach-config`: the example of the plan; twelve modes that are read, with the rate in thousandths; forty-two texts that are no mode, each refused at its place; a mode that is a number or a word, missing, given twice, with a property, with a block, and outside a block; positions in either order and at both ends of the range; fifteen misshapen positions; an unknown property, each property twice, a block, the line twice and outside a block; two blocks with one position; both words of the switch and what is no switch; `position` with `mirror` in either order and beside `scale`; `mode` and `screen off` in a block that mirrors.
- Tests in `bach-core`: the line of rule 10 with one line and with three, and none for a file without them; the black box's settings line tells the three facts and still holds no name.
- Sixteen breaks of the reader made by hand were each caught by these tests.
- No planted bug: the reader is neither the model nor something the VM test can see yet (as for ADR 0056 and 0082). The VM test gets a settings file with these lines in the PR that makes Bach obey them.

## In plain words

You can now write three more things into a monitor's block.

```kdl
output "DEL-U2720Q-7XYZ123" {
    mode "3840x2160@60"
    position x=0 y=0
}

output "EPS-PROJECTOR-0042" {
    screen off
}
```

- `mode` is the size and, if you want, the refresh rate, in one text. You can copy it from what other tools print.
- `position` is where the monitor's top left corner sits on the desktop.
- `screen off` means Bach should leave the monitor dark.
- A mistake in any of them is reported with its line and column, and then Bach starts with the last settings that worked, as for every mistake in the file.

This PR only reads the lines. Bach does not obey them yet, and says so in one line when it starts. Obeying comes with the next PRs.
