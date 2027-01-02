# 0660: A lock program that Bach starts is always a guarded one

Status: Accepted. Supersedes what 0381, 0383, 0392, 0394, 0450, 0451, 0452, 0607 and 0684 say about a `plain` lock program that the settings name, and rule 7 of 0399. Is step 13 of RFC 0058.

## Context

The `lock` block of `config.kdl` could name two kinds of lock program. With `contract "guarded 1"` the program shows the lock and Bach's guard checks the password. With `contract "plain"` a program such as `hyprlock` checks the password itself and tells Bach to open.

With the second kind Bach was only as safe as that program. A grace time in its settings opened the session on any key, after every restart again. Bach could not see it hang. And nobody but the person could know whether Bach's own lock may take its place, which is why there was `fallback yes`. Each failure, each sleep and each restart had a second rule for this kind.

Such programs do not need Bach to start them. They ask for the lock themselves, as on every other compositor.

## Decision

1. **The `lock` block names only a program that speaks `guarded 1`.** `contract "guarded 1"` still has to stand beside it, so a file with such a program goes on working as it is. `contract "plain"` and `fallback` go. Bach's own lock always stands in for a program that fails.
2. **Any other lock program works with `lock none`.** A key binding or an idle tool starts it, and it locks the open session by itself (ADR 0173). Bach then neither locks before a sleep nor starts the program again after a crash.
3. **A file with `contract "plain"` is never turned into another lock in silence.** Its program may ask for more than a password, and Bach's own lock asks only for that.
   - Saved while Bach runs, it is refused, and the settings from before stay.
   - At a start Bach begins no session and names the line. This comes before the copy of the last settings that worked, and holds for that copy too. Otherwise Bach would start with a lock that the person did not choose, or with none.
   - Safe mode reads no settings and starts all the same.
4. **`bachctl lock take PROGRAM` still gives the lock to a program that checks the password itself** (ADR 0385). It is the way back in when Bach can start nothing any more. `--contract plain` may still stand there.
5. **The stage takes no `--plain` any more.** It tries programs that Bach can start.

## Consequences

- Only the guard's yes opens a session that Bach locked. The one exception is a program that somebody with a login on this computer ran by hand.
- The rules for the two kinds stay in `bach-model` only for a program run by hand and for one that locks by itself: taking over, a sleep, an end, an opening.
- The VM test's own lock program speaks `guarded 1` when Bach starts it, and has the guard check a password. Run by hand it unlocks by itself as before.
- Whoever has `contract "plain"` in the file has to change it before the next login. The changelog says so.

## In plain words

You could tell Bach to start a lock screen such as hyprlock, which checks your password itself. Bach then had to trust it: a mistake in it, or a setting that opens on any key, opened your session. That is gone. A lock that Bach starts only draws, and Bach checks the password.

You can still use hyprlock or swaylock. Write `lock none` and start it yourself with a key or an idle tool, as you would anywhere else. If your settings still name one in the old way, Bach does not guess what you want. It says which line to change, and does not start until you have changed it.
