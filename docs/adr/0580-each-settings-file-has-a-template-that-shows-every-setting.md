# 0580: Each settings file has a template that shows every setting

Status: Accepted; the exception in rule 4 superseded by 0555 (without the line it is `bach-wm`, so the copied file starts nothing else). Rules 3 and 4 are changed for `wm.kdl` by 0763, whose command also copies the templates

## Context

Bach reads five settings files: `config.kdl`, `wm.kdl`, `lock.kdl`, `power.kdl` and `autoname.kdl`. What they take is spread over the records of the features that added it. Somebody who wants to change something has to know that it can be changed, and what it is called.

A template should explain itself, so that people can copy it and read about every setting, and a rule should make it grow with each feature.

New features add settings all the time, so a list of them that nothing checks is soon wrong.

## Decision

1. **One template for each file,** in `share/bach/templates` under the file's own name. It holds every setting, with a few lines in plain words above it: what it does, which values it takes and what happens without it. A package installs the folder with the rest of `share/bach`.
2. **A setting that is not used stands behind `/-`,** KDL's own mark for "leave this out", and text stands behind `//`. So a person can see what is a setting and what is text, switches a setting on by taking two characters away, and a whole block with the same two characters. With `//` for both, a block would need a change on each line, and a tool could not tell the two apart.
3. **A switched-off setting shows what happens anyway.** Whoever switches it on changes nothing until they change the value. Where that cannot be, because nothing of the kind is there by itself or it depends on the machine, the text above it says "Example".
4. **A template copied as it is changes nothing,** with one exception: `config.kdl` starts `bach-wm`, since there is no tiling without that line.
5. **Tests hold the templates to the programs.** The templates are read with the same code as a person's file, once as they are and once with every `/-` taken away.
   - Each part of the settings in memory has to be set by the template. The tests take these structures apart field by field, so a new setting does not compile until the tests, and then the template, know it.
   - Each word that a setting can have, each action and each key name has to be mentioned. The tests take them from the lists that the reader uses.
   - What is not called an example has to be what the program does without the line.
6. **`CLAUDE.md` says so.** A change to what a settings file takes changes its template in the same PR.

## Consequences

- The text around a setting is not checked by a test: a wrong range or a sentence that is no longer true is for the review to find.
- A setting whose parts are optional inside one line, such as the second colours of a border, is only checked by its name.
- The keys that `bach-wm` has by itself stand in the template as well as in the program. A test compares them.
- Bach does not copy a template by itself, and no program writes one. Whether a first start does that is for the package to decide.

## In plain words

For every settings file of Bach there is now a file you can copy and read from top to bottom. It has every setting in it, with what it does and what you can write there.

Nothing in it is switched on at first, except the line in `config.kdl` that starts the window manager. To use a setting, take away the two characters `/-` in front of it. What you then see is what Bach did all along, and you change it from there. Where a setting is only an example, the text says so.

When somebody adds a setting to Bach and forgets the template, the tests fail.
