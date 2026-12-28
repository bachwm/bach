# 0640: A theme names its colours by what they are for

Status: Accepted, partly superseded by 0680 (rules 3 and 5: the built-in theme is Aurora)

## Context

The lock, the settings window, the screenshot tool and the overview each have colours written into their code, all of them dark. Bach gets themes: full colour themes, each with a dark and a light set, from one place, so that everything stays consistent. The public alpha gets Bach's own theme, Glow, in dark and light.

This ADR settles what a theme is and how it is written down. The programs that go by it follow, each in a step of its own.

## Decision

1. **A theme is fifteen colours, each named by what it is for,** once for dark and once for light: `background`, `card`, `chosen`, `text`, `soft-text`, `quiet-text`, `accent`, `accent-end`, `accent-text`, `on-accent`, `focus`, `ring`, `glow`, `error` and `warning`. A theme names no program and no shape. All fifteen have to be there in both blocks, so a theme is never half dark.
2. **A theme is one file, `NAME.kdl`,** with the blocks `dark` and `light`, read by `bach-config` with the rules of every other settings file. A name is 1 to 64 letters, digits, `.`, `_` and `-` and begins with a letter, so it can never lead out of its folder.
3. **Glow is built in,** so no missing or broken file leaves a program without colours. Its dark set is what Bach's programs draw today. `share/bach/themes/glow.kdl` holds the same colours with an explanation of each, as a file to copy. A test compares the two.
4. **A theme in which text cannot be read is refused.** Contrast is counted as the web guidelines (WCAG 2) do. Text on `background`, `card` and `chosen`, and `on-accent` on the accent, at both ends of its fade and at fifteen steps between them, needs 4.5. The edge around what has the keyboard and the ring around a chosen monitor need 3. The mistake names the line, the two colours and the number.
5. **`~/.config/bach/theme.kdl` holds the person's choice:** `theme "NAME"`, `mode dark` or `mode light`, and `accent "#rrggbb"`. Without the file it is Glow in dark. What a later step brings, such as set times or a part that stays dark, gets its line in that step, so that no line stands in the file that does nothing.
6. **An accent of the person's own replaces the theme's fade with one colour.** It is used as it is for edges and light. For words, for the edge of the keyboard and for the ring it is moved towards the text colour until the numbers of rule 4 hold. Words on the accent become black or white, whichever is easier to read. So an own accent is never refused.

## Consequences

- Nothing looks different yet. No program reads these files until the next step, the settings window.
- In light, `focus` and `ring` are darker than the accent, because the accent itself is too pale for a thin line on white.
- An accent that fades into a second colour of the person's own is not offered. Who wants that writes a theme.
- `accent` and `glow` have no rule of contrast. Window borders lie on wallpapers that no theme knows.
- Tests: the file of Glow and the built-in one are equal; every colour that is missing, given twice or badly written is a mistake; 1,024 accents, among them black, white and greys, can be read on Glow in dark and light.

## In plain words

A theme is now a small file with fifteen colours for dark and fifteen for light. Each says what it is for, such as "background" or "error". Bach refuses a theme whose text would be hard to read and says which line is to blame. A second small file says which theme you want, dark or light, and an accent colour if you want your own. This step only teaches Bach to read both files. The next one makes the settings window follow them.
