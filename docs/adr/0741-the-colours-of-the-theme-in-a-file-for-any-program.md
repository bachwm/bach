# 0741: The colours of the theme in a file for any program

Status: Accepted. Adds a fifth file to the four of 0648.

## Context

Bach's own programs read `theme.kdl` and the files of the themes themselves, with `bach-theme` as a library. Waybar, mako, fuzzel and kitty get their colours from `bach-theme` in four files, each in the form of that program (ADR 0648). Every other program hears only dark or light and the nearest of nine accents (ADR 0646). So a tool that lives outside this repository cannot look like the desktop it runs on, although ADR 0400 wants a replacement to be able to do what ours does.

Such a program could read the theme's own files. Then it needs a parser for KDL, and it has to repeat what Bach does with them: which folder comes first, the accent, the parts that stay dark, `bach-theme toggle`, and what counts while a file has a mistake.

## Decision

1. **`bach-theme` writes a fifth file, `colours.json`,** beside the other four and at the same moments. It holds the 15 colours as they are when it writes, the shade, and the version 1.
2. **JSON,** which nearly every language and bar can read. Its names have `_` where a theme's file has `-`, as everything that Bach says in JSON.
3. **The shade is that of the part `apps`,** because the readers are other people's programs. A person who keeps them dark gets the dark colours here too.
4. **One shade, not both.** A reader shall not have to find out which one counts.
5. **The name of the theme is not in it.** Nothing outside can do anything with it, and a theme of the person's own can have any name.
6. **No program is told of a change.** The file is renamed into place, so a reader never sees half of it, and looks again when it likes.

## Consequences

- `docs/interfaces.md` describes the file. It can still change before the beta (ADR 0709).
- There is no file where `bach-theme` never ran, for example in another compositor. A program needs colours of its own for that. Where `bach-theme` has ended, the file keeps the last colours, and a reader cannot tell.
- Bach's own programs go on reading the theme as before.

## In plain words

Bach now keeps the colours of your theme in one small file that any program can read. A tool made by someone else can use it to match your desktop, and it changes with your theme, also when you switch between dark and light.
