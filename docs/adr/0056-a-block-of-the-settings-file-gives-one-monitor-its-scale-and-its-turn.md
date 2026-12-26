# 0056: A block of the settings file gives one monitor its scale and its turn

Status: Accepted

## Context

The next step of M3 gives every screen two more properties: a scale (how much bigger things are drawn on it) and a turn (how the monitor stands). Both change how big the screen is on the desktop, so both change where its neighbours sit.

Bach guesses the scale of a monitor from its physical size, and a scale written in the settings file wins over the guess. A turn cannot be guessed at all: a monitor does not say how it stands.

So something must be able to ask for a scale and a turn. Until `bachctl` exists, the only thing that can is the settings file. Without it the VM test could check neither.

ADR 0012 rule 3 already decided what that looks like: an `output` node that names one monitor. The plan of M3 had that node in a later step, together with the mode, the position, switching a monitor off, other names for monitors, and reloading the file while Bach runs.

How the file says "turned" was open. It says it in words (`right`, `left`, `upside-down`), not in degrees.

ADR 0043 rule 2 says how values are written: a word used as a value is written without quotes, any other text in quotes, a number as plain decimal.

## Decision

1. **The `output` block comes now, with two settings.** The rest of it stays where the plan had it.

   ```kdl
   output "DEL-U2720Q-7XYZ" {
       scale 1.5
       turned right
   }
   ```

   The file is still read when Bach starts and not again (ADR 0044).

2. **The block is named by one text in quotes.** It is the name Bach gives the monitor (ADR 0012: maker, model and the end of the serial number; for a monitor that reports nothing about itself, its port). The text is 1 to 128 bytes long. `bach-config` does not look inside it: two names are the same monitor when they are the same bytes.

   The PR that makes Bach print these names and match them to the monitors decides exactly how a name is built. If two different texts can then name one monitor, that PR extends the check of rule 3.

3. **Two blocks for one monitor are an error**, reported at the second with the line of the first (ADR 0012 rule 3). Until monitors can have other names, that means two blocks with the same name. A file has at most 64 blocks.

4. **The block must be there and may be empty.** Inside it only `scale` and `turned` are known, each at most once. Each takes one value, no property and no block. Anything else is an error with its line, as everywhere in the file. Outside a block `scale` and `turned` are unknown settings.

5. **`scale` is one of nine steps: 1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75 and 3.** It is written exactly so. `1.0` and `1.50` are errors, because each setting has one form (ADR 0012 rule 2). A scale below 1 is not offered. The settings keep the scale as a whole number of 120ths (1 is 120, 1.5 is 180), which is how Wayland's fractional scale counts and in which every quarter step is a whole number.

6. **`turned` is one of three words, without quotes.** They say how the monitor stands, seen from in front, compared with how it was built.
   - `right`: a quarter turn clockwise. The edge that was its top is now on the right.
   - `left`: a quarter turn the other way. The edge that was its top is now on the left.
   - `upside-down`: half a turn.

   Bach then draws so that the picture stands upright for the person in front. A monitor that is not turned has no `turned` line; there is no word for "not turned".

7. **A block for a monitor that is not connected is no error.** The file describes monitors that may come.

8. **Until Bach applies them, it says so.** This record only reads the blocks. The PRs that follow give the model its scale and turn and make the real screens obey. Until then `bach-core` prints one line at its start when the file has such a block: it does not scale or turn a screen yet.

9. **Not in this record:** a mirror image (it gets its own setting in the same block), the mode, the position, switching a monitor off, other names for monitors, and reloading the file while Bach runs.

## Consequences

- `bach-config`: `Settings.outputs` holds the blocks in the order of the file, each as `Output { name, scale_120, turned }` with both settings optional. `SCALES` and `TURNS` are the only lists of what may be written; `MAX_OUTPUTS` and `MAX_OUTPUT_NAME_BYTES` are the limits. `output` is the first setting that may repeat, so it is kept apart from the rule "a setting given twice".
- `bach-core`: `settings::not_applied_yet` is the line of rule 8. It goes away with the PR that applies the blocks. A file with blocks is accepted, so Bach keeps its copy as the last settings that worked (ADR 0044), as for any good file.
- The black box (ADR 0045) is told which settings Bach used. It is told the scale and the turn of every block and not the block's name: a name is text a person typed and holds part of a monitor's serial number, and the black box records neither (ADR 0045, privacy). `Loaded::told` writes the settings through `without_names` and no longer through their whole debug form; a test holds that no name reaches the record.
- Tests in `bach-config`: every step of the scale, one way to write it, and what is refused with its place; the three words, and that quotes, degrees and other words are refused; a name that is missing, empty, a bare word, a number, too long (counted in bytes), or two names; a block that is missing or switched off; unknown and repeated settings inside a block; two blocks for one name, also when the name is written in another form of text; names that differ only in case or by a space are different; the order of the file is kept; 64 blocks are read and 65 are refused; mistakes inside blocks are reported beside mistakes elsewhere. A block past the 64th that is named twice is still reported as named twice. The line of an earlier setting is worked out only for an error that is reported: a file at the size limit that is full of blocks costs no more line lookups than two for each of its 32 reported errors, and a good file costs none. The random documents of the referee tests now use the words `scale`, `turned` and `right` too.
- No planted bug: the reader is neither the model nor something the VM test can see yet. The VM test gets a settings file with blocks in the PR that makes the real screens obey.
- A later record can add steps to the scale or raise its upper end; taking a step away would make files that work today fail.

## In plain words

You can now write a block for one monitor into the settings file.

```kdl
output "DEL-U2720Q-7XYZ" {
    scale 1.5
    turned right
}
```

- `scale` says how much bigger things are drawn: 1, 1.25, 1.5 and so on up to 3.
- `turned` says how the monitor stands: `right`, `left` or `upside-down`. A monitor that stands the normal way has no such line.
- Two blocks for the same monitor, a scale such as 1.3, or a word Bach does not know are errors, each with its line number.

This PR only reads the block. Bach does not scale or turn anything yet, and says so in one line when it starts. That comes with the next two PRs.
