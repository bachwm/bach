# 0659: The doctor reads only Bach's settings

Status: Accepted. Supersedes in part 0420, 0421, 0453 and 0454.

## Context

RFC 0058, step 12. The doctor read the settings of eight other programs: `hyprlock`, `hypridle` and the arguments of `swayidle` (ADR 0420, 0421 and 0454), and greetd, GDM, SDDM, Plasma Login Manager and LightDM (ADR 0453, point 5). Each has its own file format, its own folders and its own rules for which file wins. The code followed each of them from its source, about 1,300 lines with the tests, and it is right only until one of these programs changes. When it is wrong, the doctor says "ok" about something that is not.

So the doctor stops reading them.

## Decision

1. **The doctor reads the settings of Bach and of Bach's own programs, and of no other.** greetd's settings count as Bach's when their command is the one that `bachctl login setup` writes, and no `initial_session` stands beside it.
2. **What another program's settings would tell is `not checked`,** with the name of the program whose settings to look at. It is never `ok`.
   - A login screen that is not Bach's: whether it lets somebody in without a password.
   - `hypridle` or `swayidle` beside a Bach that locks: whether it starts a lock of its own. With `lock none`: whether it locks at all.
   - `hyprlock` as Bach's lock program: whether its settings work in Bach. The line says which two can make it crash.
3. **A line of `wm.kdl` that starts another lock program stays a warning,** because that is Bach's own file. The doctor sees the program that a line starts, also as the first one after `sh -c`, and looks no further into a shell command. A `gsettings set` it sees only where a line starts `gsettings` itself (ADR 0421, point 8).
4. **The doctor proposes no `lock` block for `hyprlock` any more** (ADR 0421, point 9). It advises to let the other program run `bachctl lock`.
5. **Everything else around the lock stays as it is:** the guard, the PAM files, the keyboards, the text consoles, the shell beneath Bach, and Bach's own answer whether the next lock would work.

## Consequences

- Somebody whose `hyprlock` copies the screen no longer hears it as a problem. They hear that it was not checked, and what to look for.
- A login screen that logs a person in by itself no longer counts as a way past the lock. The check says that it does not know.
- `bachctl lock check` says "not everything could be checked" on a computer with another login screen.

## In plain words

The doctor used to open the settings of other people's programs and guess what they mean. That was much code, and a new version of such a program could make the doctor wrong without anybody noticing.

Now it reads our own settings only. Where another program decides, it says so and tells you where to look.
