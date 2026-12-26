# 0334: The VM test kills bach-wm in the middle of a workspace switch

Status: Accepted

## Context

W6 is done when killing `bach-wm` in the middle of a workspace switch leaves every window at its committed place (`docs/bach-wm-roadmap.md`). A test of `bach-core` shows this with the drawing code called directly and a clock of its own. It does not show it for the real programs, where `bach-wm` dies without a word and Bach hears of it through the closed connection, while its own loop draws.

## Decision

1. **It goes into the run that looks at the looks** (ADR 0298), which already has `bach-wm`, a graphics card drawing and a scene whose window differs from the wallpaper at every point.
2. **The switch takes 2 seconds**, at an even pace. The settings file asks for it, so the test has the time to take a screenshot on the way.
3. **Only a switch that is seen on its way counts.** The window comes back from an empty workspace. A screenshot must show it on the left and not yet on the right before `bach-wm` is killed. The switch back is asked for only once `bach-wm msg settings` tells the slow switch and `bachctl status` says that nothing is left out, because it would jump otherwise.
4. **The next `bach-wm` is held back.** Bach starts a new one at once (ADR 0198), and one that takes control ends every motion and lays the windows anew, so it could hide a fault. The settings start `bach-wm` through a small shell line that waits while a file is there. The test makes that file before the kill and removes it once the picture is judged, so what it judges is Bach alone.
5. **The window must stand at its place within 0.8 seconds of the kill, and before the switch would have ended.** Both are counted to the moment when the screenshot is there. Its place is told by its left and right edge, to the pixel. A window that is still elsewhere in a screenshot begun more than 0.8 seconds after Bach noticed the loss fails the run. One that is there, but was not seen there in time, proves nothing, because it could have slid there, and the test tries again. The same holds while `bachctl status`, asked right after that screenshot, says that effects are left out: Bach then ended the slide because the graphics card is late (ADR 0330), not because `bach-wm` is gone. Effects stay out for at least 10 seconds, so the question comes in time.
6. **It tries for 90 seconds, with at most three kills.** No kill is made and no picture counts as a success after that. Bach gives up on a window manager after five short runs (ADR 0198), and a slow machine may leave motion out for a while (ADR 0294). While it does, the test only asks `bachctl status` and takes no screenshots: each one costs the machine time, and Bach brings motion back only after 10 seconds in a row without strain. When no switch could be judged in that time, the run fails.
7. **At the end every look must be back**, drawn for the `bach-wm` that Bach started anew.

## Consequences

- The run of `--managed` gets a few seconds longer, and longer still on a machine that is late.
- One planted bug lets the switch go on when the window manager is gone. The run must notice it.
- How smooth the motion is stays for a run on a laptop.

## In plain words

The automatic test in the virtual machine now changes the workspace slowly, kills the window manager while the window is still halfway, and checks on a screenshot that the window is at its right place at once.
