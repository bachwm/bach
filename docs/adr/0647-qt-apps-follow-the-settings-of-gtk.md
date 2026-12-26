# 0647: Qt apps follow the settings of GTK

Status: Accepted

## Context

`bach-theme` (ADR 0646) tells apps through the settings of GTK to be dark or light. Qt 6 apps look there only when `QT_QPA_PLATFORMTHEME` names a helper that does. Under a desktop that Qt does not know, and it does not know Bach, a Qt app is otherwise always light. The helper `gtk3` comes with Qt itself. It was tried with Qt 6.12: it takes colours, icons and font from GTK and follows a change while the app runs. `gnome` says dark and paints light, and `xdgdesktopportal` has no icons and no font.

## Decision

**Bach tells the programs it starts `QT_QPA_PLATFORMTHEME=gtk3`, unless the variable is set when Bach starts.** It stands beside the variables that ADR 0243 already gives them. Someone who uses `qt6ct` or `kde` sets the variable for the whole login, as they had to before, and keeps it.

A setting in `wm.kdl` for variables of any name was weighed. It would be one more setting, one more list to read and to check, and every person would have to know this very variable. When another variable is asked for, that can still come.

## Consequences

- Qt 5 apps ship this helper as well, but it was not tried with them.
- Where the helper is not installed, Qt says nothing and looks as before.
- Apps that D-Bus or systemd start do not get the variable, as with the one for Electron.
- Tests: the starter's variables with and without a value of the person's own, and the table in `docs/interfaces.md`, which a test holds against the code.

## In plain words

Apps made with Qt now turn dark and light together with the others. If you had chosen a look for them yourself, yours stays.
