# 0683: The settings window picks the theme

Status: Accepted

## Context

Bach brings nine themes, each dark and light (ADR 0682), but choosing one means editing `theme.kdl`. A person has to know their names and cannot see them beforehand.

## Decision

1. **The settings window gets a second page, "Colours",** beside "Displays". It shows the nine themes as small desktops, in the mode of now and with the person's own accent, and a switch for dark or light. One click applies. There is no question afterwards, because the next click takes it back.
2. **A click changes `theme` and `mode` in `theme.kdl` and nothing else in it.** The words around them stay, also comments. A setting that is missing is added at the end, and a missing file is made. Both are always written: saving the file ends a mode chosen with `bach-theme toggle`, so what is seen at the click has to stand in the file.
3. **A file with a mistake is not touched.** The window says what is wrong and where. A file that is a link stays one, and the file it leads to is changed.
4. **The window writes the file itself, through the library `bach-theme`.** Nothing has to be told: every program looks at the file once a second. The page works also when Bach does not answer. When a change of the monitors is on trial, the window goes to "Displays", so its question is always seen.
5. **Launchers find the window as "Settings"** (this replaces rule 8 of ADR 0482 in this point). It is still offered only in a session of Bach.

## Consequences

- A theme of the person's own is not on the page. While one is worn, none of the nine is marked, and dark or light still works.
- The accent, and the parts that always stay dark or light, are still set in the file alone.
- The small desktops are drawn from the colours of each theme, because the wallpapers come with `bach-desktop`, which may not be installed.
- On a narrow window the word "Profile" is left out beside the list of profiles.

## In plain words

The settings window has a page where you see all nine themes and pick one with a click, dark or light. Everything changes within about a second, and your settings file keeps the rest of what you wrote in it.
