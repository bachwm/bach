# 0311: Scratchpads that start their program

Status: Accepted

## Context

A scratchpad with a name (ADR 0310) is most useful for one certain app: a terminal for quick notes, or the music player. With 0310 alone the person starts the app, puts its window away by hand, and does both again after each login. The plan for W4 has a key that does it all: the first press starts the app, later presses show and hide it.

## Options considered

- **The program's window is known by its process.** `bach-wm` would take whatever window the program it started opens. Apps that hand their window to a process that already runs, as browsers and Electron apps do, break it, and a window from an earlier start would be missed. Rejected.
- **The person says which window belongs there, with a rule** (ADR 0271). It works however the app was started, and the size and position are given in the same place as for all windows. Chosen.

## Decision

1. **A rule can say `scratchpad "NAME"`**, or `scratchpad` alone for the one without a name. It is a third place beside `workspace` and `monitor`: a rule gives one of them, and over several rules the later one counts.
2. **Such a window opens out of sight**, takes no focus and changes nothing on the screen. So a music player from an `autostart` line waits in its scratchpad after a login.
3. **It opens in sight, with the focus**, when the person is waiting for it:
   - its scratchpad was called and was empty, less than a minute ago, and no window was put away into it or out of it since. Every window that comes in that minute is shown, because some apps show a small window first and the real one after it;
   - the window with the focus is of the same scratchpad, so what an app opens from there is seen;
   - it comes with a token from the person's click (ADR 0207), as from a launcher.
4. **It floats**, half as wide and three quarters as high as the free area and in its middle, unless its rules give a `size` or a `position`. `remember yes` counts as for all floating windows (ADR 0276). `float`, `fullscreen`, `maximize`, `pin` and `focus` say nothing for it, since all of them end when a window is put away (ADR 0310, rule 5).
5. **A dialog opens with its window**, whatever its rules say, as in ADR 0271. When its window is out of sight, in a scratchpad by a rule or by hand, the new dialog waits there with it, takes no focus, and comes up over it when it is called; it is then an ordinary dialog and no member of the scratchpad. It is placed by the rules as they are when it comes up, since it has stood nowhere before. A click that asks for the dialog brings both, and the dialog asked for gets the focus. A window that a rule put into a scratchpad and whose app names its parent only later leaves the scratchpad and opens anew as a dialog, together with the dialogs that waited with it, unless the person has put it away or placed it by hand; if it is in sight and that parent is out of sight, the parent comes to it, on the same workspace.
6. **The line `scratchpad "NAME" "PROGRAM" "ARGUMENT"...`** outside of rules names the program that a call starts when nothing is in that scratchpad. No shell is involved, as for `run`. One line for each scratchpad, at most 64, and none for the one without a name.
7. **A second press within 10 seconds, while no window has come, starts nothing.** After that the program is started again, since it may have failed. When `bach-wm` cannot even hand the program to its starter, the next press tries again at once. A window that has come but was not yet placed counts as there, so a call shows it and starts nothing. Once a window has come and closed again, the next press starts the program at once.
8. **The file is refused when no rule puts a window into a scratchpad that has a program**: each press would start one more. A rule does not count when no window that is no dialog (rule 5) can end up there by it, given what it excludes and which later rules, alone or together, give another place. Patterns are compared as they are written: two that are written differently are taken to be independent of each other, unless both are plain texts. The search stops after 4,000 steps, and the file then counts as fine. Each such line is told, beside all other errors. Whether the rule fits the program's window cannot be checked.
9. **A save counts from the next press and the next window on**, as for all rules. When a save changes the program of a scratchpad, an earlier call of it is forgotten, so a corrected program starts at the next press. A window that is a tile or in another scratchpad by hand stays so, and the scratchpad it left counts as empty.

## Consequences

- The model has no clock, so `bach-wm` tells it the time with `Wm::time_is` before each key, command and round.
- What was called is not in the note. When `bach-wm` restarts between the press and the window, the window opens out of sight, and the next press shows it.
- `bach-wm msg settings` tells the programs, in JSON under the new name `scratchpads`.
- `bach-wm msg scratchpad NAME` starts the program too.

## In plain words

Write two things into `wm.kdl`: which program belongs to the scratchpad, and how to know its window.

```kdl
scratchpad "term" "kitty" "--class" "pad"
rule {
    match app-id="pad"
    scratchpad "term"
}
keys {
    bind "Mod+grave" scratchpad "term"
}
```

The first Super+` opens a terminal in the middle of the screen. The next one hides it, the one after shows it again with everything still in it. Close it, and the next press opens a new one.
