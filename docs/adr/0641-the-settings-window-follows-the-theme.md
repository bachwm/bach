# 0641: The settings window follows the theme

Status: Accepted, partly superseded by 0680 (rules 1 and 3: Aurora is the theme that comes from memory)

## Context

ADR 0640 says what a theme is and how the person's choice is written down. No program reads either file yet. The settings window is the first, because it shows every kind of thing that Bach's programs draw: cards, buttons, lists, questions and light. The other programs come after it and need the same thing: find the files, read them, notice when they are saved, and never be without colours.

## Decision

1. **A library, `bach-theme`, finds the theme for all of our programs.** It reads `theme.kdl` in the person's `bach` folder, then the theme it names: first `themes/NAME.kdl` beside it, then `/usr/share/bach/themes/NAME.kdl`. Glow comes from memory, unless the person has a `glow.kdl` of their own. It uses `bach-config` for the reading and `rustix` to open files, and knows neither Wayland nor drawing. `bach-config` stays without I/O.
2. **A program looks once a second, from its own loop.** The library starts no thread. A look reads at most two small files and compares them with those of the look before, so a save by any editor counts, also one that puts a new file in the place of the old. A folder or a pipe in the place of a file is a mistake and holds nobody up.
3. **A mistake changes nothing.** The program keeps the colours it has and says once, with file and line, what is wrong. At its start it takes Glow, in the mode that was asked for when only the theme is at fault.
4. **The window has no colours of its own any more.** What it draws takes one of the fifteen colours, or a mix of them that follows a rule. On a dark background it lifts plates with a little of the text colour and shades with a darker background. On a light one its plates are the colour of cards, and it shades with the text colour. Dark or light is told from the colours themselves, not from the line in the file, so a theme whose "dark" set is light still works.
5. **Words on the button that deletes have the background's colour,** because ADR 0640 promises that this can be told from `error`, and promises nothing of the kind for `on-accent`.
6. **Words on the accent have to be readable on its whole fade.** Rule 4 of ADR 0640 looked only at the two ends. A theme could pass whose fade goes through the colour of the words. It now looks at fifteen steps between them too.

## Consequences

- In dark, the window looks as before to the eye. Its colours are not the same to the last bit: the small pictures of the monitors differ by up to 12 of 255, everything else by up to 5, because a few colours that stood only in this window are now mixed from the theme's.
- A running window wakes once a second to look at the files, also when nothing happens. It did so already while it looked for a Bach that is gone. While it is connected this is new.
- When the disk with the person's settings stands still, the window stands still with it, like every program that reads its settings. The rule that nothing may wait is for Bach itself, which reads none of this. A change that is on trial is put back by Bach, not by the window.
- The library is linked into the program, so nothing new is installed.
- Tests: where the files are looked for, a save, a mistake in each file, a missing theme and a pipe; the window's real loop against Bach's server, which has to turn light when the file is saved and dark when it is gone.

## In plain words

The settings window now takes its colours from your theme. Write two lines into `~/.config/bach/theme.kdl`, `version 1` and `mode light`, save, and an open window turns light within a second. If the file has a mistake, nothing changes and the program says which line is wrong. The lock, the overview and the screenshot tool will use the same piece of code in the next steps.
