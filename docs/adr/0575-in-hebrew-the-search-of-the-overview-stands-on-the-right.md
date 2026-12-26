# 0575: In Hebrew the search of the overview stands on the right

Status: Accepted

## Context

The lock screen (ADR 0573) and the settings window (ADR 0574) speak Hebrew. The overview and the battery warnings are the last two programs whose texts stand in files. The overview has a field at the top left in which a person types to find a window (ADR 0443), and small labels on the cards and windows (ADR 0442).

## Decision

1. **The field moves to the top right and is mirrored** in a language that runs leftwards: the magnifying glass on the right, then what is typed, then the count. It grows to the left. That is where such a text starts.
2. **The labels on cards and windows stay where they are.** Each hangs at a corner of its card or window, which are pictures of the desk like the monitors in the settings window. Bach takes the place of a label as a distance from the left edge, and a new way to say it would need a change to `bach-wm-v1` for no gain in reading.
3. **Every language now has the texts of every program.** This takes back point 6 of ADR 0573. A new language comes with all of them or not at all, and a test says so. A program that alone stayed English would look broken.
4. **The battery warnings** are only texts. The program that shows notifications lays them out, and the invisible marks tell it the direction. A percentage goes into a text as a whole, with its sign, so that it stays "15%".

## Consequences

- A warning's title starts with an invisible mark. A program for notifications that follows Unicode's rules does not show it. Not tried yet with the usual ones.
- Tests: the field in Hebrew starts at the right edge and has room, the font has every letter, and a warning in Hebrew.

## In plain words

On a Hebrew system the overview and the battery warnings are now in Hebrew too. The field for finding a window stands on the right there.
