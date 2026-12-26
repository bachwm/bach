# 0455: A line in the `lock` block lets nothing hold the lock off

Status: Accepted

## Context

An app that asks to keep the screens on holds the lock by time off as well (ADR 0393), and so does one that captures a screen or a window (ADR 0351, 0352). Since ADR 0454 `bachctl status` names it. That is what a person wants during a film. But an assistant that works for hours, a call that nobody ended or a player that was left running keeps the session open just as long, although nobody sits there.

It has two sides. A video in a browser goes on holding the lock off, without any setting. Whoever wants a stricter lock adds a line to the `lock` block.

## Decision

1. **`held-off-by` in the `lock` block says who can hold the lock by time off.** It takes one of two words:
   - `any-app` is what Bach did before, and what it does without the line: an app that asks for it and has a window in sight, and one that captures a screen or a window.
   - `nothing`: the lock comes once nobody used the machine for `after-minutes`, whatever runs.
2. **With `nothing` the minutes count from the last use by a person.** They do not begin anew when an app stops asking. So the lock can come at once when the line is saved, if nobody touched the machine for that long, as with shorter minutes (ADR 0393).
3. **An app still keeps the screens on until the lock.** Without that a film would go dark before its time. Once the session is locked, no window is in sight and the screens go dark after a minute, unless `screens-off-after-minutes 0` keeps them lit.
4. **`bachctl status` says it:** `lock: no app can hold it off`, while the session is open and a lock by time is due some day. An app that asks is then named for the screens alone, as long as these go dark by time at all: ``screens: kept on by `mpv` (process 9), which asks to keep the screens on``. The doctor says it where it names the lock that Bach uses, and on a line of its own when another lock stands in for a program that would fail.
5. **`held-off-by nothing` together with `after-minutes 0` is a mistake in the file,** and Bach says so at the line. Whoever writes both wants a strict lock and would get none by time.
6. **What idle tools such as `swayidle` hear stays the same** (ADR 0170). The notices they usually ask for wait while an app keeps the screens on, and those that count input alone do not. Bach's own lock does not depend on them.

## What was left out

- **Naming the apps that may, or may not.** Bach knows an app only by what it calls itself. A strict lock should not rest on that. And the list would have to be kept up to date by hand.
- **Only an app that fills the screen, or one whose picture moves.** The first would end a film in a window. The second does not tell a film from an assistant that writes while it works.
- The setting takes a word and not yes or no, so another word can be added later and today's files keep their meaning.

## Consequences

- Nothing changes for anyone who does not write the line.
- With `nothing` a film is covered by the lock after `after-minutes`. The sound goes on, since Bach has no part in it.
- No app can make Bach believe that somebody uses the machine. Only a device that the seat gives to Bach can, and Bach offers no way to send keys or movements from a program. A program with the right to create devices in the kernel can do it, and so can a mouse that moves by itself; `bachctl status` names the device that was used last.
- Tests: the line, its mistakes and what the block says without it (`bach-config`); that the lock comes although a window in sight asks, and not a moment too early (`wayland/by_itself.rs`); the lines of the status (`control.rs`) and of the doctor (`doctor/tests.rs`); the template shows the line with its usual word (ADR 0580).
- In the part `--unused` of the VM test an app asks to keep the screens on, and the settings are then saved with `held-off-by nothing`. The session must lock although that app still runs, and once it is open again the status must say that no app can hold the lock off, and name the app for the screens. A planted bug goes with it, in which the app holds the lock off all the same.

## In plain words

Normally your session does not lock while a video plays, or while another program asks to keep the screen on. If you prefer a lock that comes no matter what, write `held-off-by nothing` into the `lock` block of `config.kdl`. Then only you can hold it off, by touching a key, the mouse or the touchpad.
