# 0082: A monitor's block can say which monitor it mirrors

Status: Accepted

## Context

The next step of M3 is mirroring: one monitor shows the same picture as another. The usual case is a projector that shows what the laptop's own screen shows.

Bach never mirrors unless asked (ADR 0011). So something must be able to ask. Until `bachctl` exists, the only thing that can is the settings file, and without it the VM test could not check mirroring at all. This is the same reason the `output` block came early (ADR 0056).

How mirrored screens look is decided (ADR 0050 rule 9): each keeps its own best mode, and the shared picture is scaled to fit each, with black bars where the shapes differ.

Three things had to be settled for the file.

- Where it is written. Mirroring ties two monitors together. It could be a setting of its own that names both, or a line in the block of one of them.
- What it means next to the other lines of a block. A scale says how big things are drawn on a monitor's own part of the desktop. A monitor that copies another has no part of its own.
- Which combinations make no sense and should be refused when the file is read, where the mistake still has a line number.

ADR 0056 rule 9 kept one more thing for later: a picture that is shown as in a mirror, left and right swapped. That needs a word too, and it must not be the same word.

## Decision

1. **The monitor that copies says so in its own block.**

   ```kdl
   output "EPS-PROJECTOR-0042" {
       mirror "BOE-0A1B"
   }
   ```

   The projector shows what the monitor called `BOE-0A1B` shows. Everything about one monitor stays in its one block, and a file can only say one thing about whom a monitor copies, because a block is there once (ADR 0056 rule 3) and a line in it once.

2. **`mirror` takes one name, written like the name of a block.** It is one text in quotes, 1 to 128 bytes long, with no property and no block. `bach-config` does not look inside it. It names the same monitor as a block when the bytes are the same (ADR 0056 rule 2, ADR 0059).

3. **The monitor that is copied needs no block.** It may have one, with a scale and a turn of its own. It may be a monitor that is not connected (ADR 0056 rule 7): the file describes monitors that may come.

4. **Several monitors may copy the same one.** Two projectors can both name the laptop's screen.

5. **`turned` stays what it is on a mirror.** It says how the monitor stands. A projector that hangs from the ceiling is `turned upside-down` whether it mirrors or not.

6. **`scale` and `mirror` in one block are an error.** A mirror shows another monitor's picture fitted to its own screen, so a scale of its own would say nothing. The error is reported at whichever of the two lines comes second, with the line of the other.

   A later record can allow the two together, for instance to say which scale the monitor gets while it does not mirror. Refusing now keeps that open; allowing now and refusing later would break files.

7. **A monitor cannot mirror itself.** `output "A" { mirror "A" }` is an error at the `mirror` line. It is reported also in a second block for the same monitor, beside the error for the second block: the mistake can be seen in that block alone, and a person who deletes the first block should not meet it only then.

8. **A monitor that mirrors cannot be mirrored.** If the block of `A` says `mirror "B"` and the block of `B` has a `mirror` line too, that is an error at `A`'s line, with the line of `B`'s. A ring, where `A` copies `B` and `B` copies `A`, is two such errors. The blocks may stand in any order in the file, so this is checked once every block is read. The file never has to be followed further than one step to know whose picture a monitor shows.

   A `mirror` line that is itself refused (a wrong value, rule 7, or a second block for the same monitor) does not count as a mirror for this rule. One mistake gives one error.

9. **The word for the mirror image is kept free.** A picture with left and right swapped will be called `flipped` when it is built. `mirror` always means copying another monitor.

10. **Until Bach mirrors, it says so.** This record only reads the line. `bach-core` prints one line at its start when the settings ask a monitor to mirror: it does not mirror yet, and each monitor shows its own picture. A monitor with a `mirror` line is until then an ordinary screen with its turn and a guessed scale.

11. **The black box is told that a block mirrors, never whom.** The settings line (ADR 0058) gets one more named fact for each block: whether the monitor shows its own picture or a mirrored one. The name after `mirror` is a monitor's name like any other and is not recorded, nor anything made from it.

12. **Not in this record:** which connected monitor a name means when the monitors are there, how the copied picture is fitted, what a mirror does while the monitor it copies is away, where a mirror stands on the desktop, and switching mirroring while Bach runs. The first four come with the next two PRs of this step, each with its record. The last comes with `bachctl`.

## Consequences

- `bach-config`: `Output` gets `mirror: Option<String>`, the name that is copied. Rules 6 to 8 are checked there, so every user of the settings can rely on them: no `Output` has both a scale and a mirror, none names itself, and the monitor a mirror names has no `mirror` of its own.
- The check of rule 8 keeps, for every block with a good `mirror` line, where that line is. That is bounded by the size of the file like the list of names (ADR 0056). The line number of the other block is worked out only for an error that is reported, as before.
- `bach-core`: `settings::not_mirrored_yet` is the line of rule 10. It goes away with the PR that makes the screens mirror. `settings::without_names` writes `Own` or `Mirrored` for each block; the settings line of a file without blocks is unchanged, and the line of a file with blocks has one more word in each block.
- A file with a `mirror` line is accepted, so Bach keeps its copy as the last settings that worked (ADR 0044). A file that breaks rule 6, 7 or 8 is a file with a mistake: Bach uses the last settings that worked and says why.
- A Bach from before this record refuses a file with `mirror`, as it refuses any setting it does not know.
- Tests in `bach-config`: a mirror alone, with a turn, written as another form of text, several mirrors of one monitor, a copied monitor with and without a block; names that differ in case or by a space are different monitors, so such a block does not mirror itself; every wrong form of the value with its place; a property, a block, the line given twice, the line outside a block; a scale in either order, also when one of the two lines is wrong in itself; a monitor that mirrors itself, also written in another form of text and in a second block for the same monitor; a mirror of a mirror in either order of the blocks, a ring, two mirrors of one mirror, beside other mistakes, and that a refused line does not count; the check still runs for blocks past the 64th; a file at the size limit full of chained mirrors costs no more line lookups than two for each reported error, and a good file full of mirrors costs none. The random documents of the referee tests use the word `mirror` too.
- Tests in `bach-core`: a file with a mirror is read, kept, and gives the line of rule 10; the black box's settings line tells `Mirrored` and holds neither the block's name nor the name that is copied.
- No planted bug: the reader is neither the model nor something the VM test can see yet (as for ADR 0056). The VM test gets a settings file with a mirror in the PR that makes the screens mirror.

## In plain words

You can now write into a monitor's block that it mirrors another monitor.

```kdl
output "EPS-PROJECTOR-0042" {
    mirror "BOE-0A1B"
}
```

- The name after `mirror` is the name Bach prints for the other monitor when it starts.
- `turned` still works in such a block. `scale` does not: a mirror shows the other monitor's picture, fitted to its own screen.
- A monitor that mirrors itself, and a mirror of a monitor that is a mirror itself, are errors with their line numbers.

This PR only reads the line. Bach does not mirror anything yet, and says so in one line when it starts. That comes with the next two PRs.
