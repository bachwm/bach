# 0555: Without a line in the settings the window manager is bach-wm

Status: Accepted. Builds the first part of step 5 of RFC 0054. Changes rule 1 of 0198, rule 3 of 0350 and rule 4 of 0580, whose one exception is gone.

## Context

A window manager ran only when `config.kdl` named one. Without the file, or in a file that only sets the scale of a monitor, Bach showed the numbers of its screens and started nothing. Someone who installs Bach and logs in for the first time could do nothing there.

So settings which name no window manager mean `bach-wm`.

## Options considered

- **A settings file that is made at the first start.** It would stop hearing of better defaults, and a person who writes their own file for one monitor would still lose their windows. Rejected, as RFC 0054 says for every file.
- **`"bach-wm"` as the default, and an empty value for nobody.** `window-manager` with nothing behind it looks like a mistake, and is one today. Rejected.
- **`bach-wm` as the default, and the word `none`.** Chosen.

## Decision

1. **Without a `window-manager` line Bach starts `bach-wm`,** exactly as if `window-manager "bach-wm"` stood there: the file beside `bach`, or one in `PATH` (ADR 0551), started again when it goes, given up on after five short runs (ADR 0198). It is so with a file that lacks the line, with no file, and when the file has a mistake and no copy of earlier settings is kept.
2. **`window-manager none`, without quotes, means that no window manager runs.** `"none"` in quotes is a program of that name, as every quoted word there.
3. **Safe mode starts none,** as before, and so do the login screen and Bach in a window.
4. **A line that is taken out of the file while Bach runs** no longer means that the window manager will not come back. If another one runs, `bachctl wm restart` brings `bach-wm`.
5. **The numbers on the screens** (ADR 0350) are seen with `window-manager none`, in safe mode, and after Bach gave up on a window manager or the emergency key ended it.
6. **`bachctl doctor` goes by the same rule.** It names a missing `bach-wm` and the programs of `wm.kdl` also when `config.kdl` has no line or is not there, looks for a bare `bach-wm` where Bach does, first beside Bach (ADR 0551), says without a warning that there is no file, and warns only of `none`.
7. **Tests and scripts that want no window manager say `none`.** The hands-on guide's own settings start with that line, and its part C takes it out.

## Consequences

- A settings file without the line that worked until now gets `bach-wm` with the next start. Bach has not been released yet.
- A Bach from before this change refuses `window-manager none`.
- Where `bach-wm` is not installed and nothing is written, Bach tries five times, says so, and goes on in safe mode's simple way.
- The default `wm.kdl` for a desktop, and the lock by itself, are the next parts of the step.

## In plain words

Bach now starts its window manager by itself. Whoever installs it and logs in has tiled windows and all keys without writing a file. If you want no window manager, you write `window-manager none`.
