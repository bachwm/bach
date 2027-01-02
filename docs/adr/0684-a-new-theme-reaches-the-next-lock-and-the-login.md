# 0684: A new theme reaches the next lock and the login

Status: Accepted; what it says about a `plain` lock program under "Consequences" is superseded by 0660

## Context

The lock's colours and wallpaper are made ready beforehand, so that nothing slow is read while the session is locked (ADR 0397, 0645). Bach had the lock prepare when it started and after each opening. So a new theme showed only at the second lock after the change. That was a small matter while a theme was a line in a file. Now it is one click in the settings window (ADR 0683), and the lock that comes next looks wrong.

The login had the theme's colours only with `show-on-login yes`. That line is off by default because of the wallpaper and the names of the monitors, which other people on the computer can then see. Three colours tell nothing about anybody.

## Decision

1. **Bach has the lock prepare again when `theme.kdl` or `lock.kdl` is saved.** The thread that looks after `config.kdl` looks at these two files beside it, as often and in the same way. Bach reads neither for itself. While the session is locked nothing happens, because the lock prepares after the opening anyway.
2. **The login has the three colours without any setting.** `show-on-login yes` is now only about the wallpaper and the monitors.
3. **Without that line Bach blackens the picture before it writes it.** The file keeps its place, its size and its checks (ADR 0607). A login that finds every dot black draws its plain background in the three colours. `bach-lock` need not know the setting, and any other guarded lock gives its colours in the same way.
4. **Without the line a missing file is no trouble.** Most people have no login of ours, so nothing is said when the folder is not there or the lock gave no colours. That an earlier file cannot be removed is told as before.
5. **An earlier picture goes first.** When Bach starts, or the `lock` block changes, it removes the file before the lock prepares anew, so a wallpaper that is no longer wanted does not wait for the lock. Without the line it is also removed right before the colours are written, in the same step of the thread that writes them.

## Consequences

- The next lock has the new theme, as long as a second or two pass between the save and the lock. A lock never waits for the preparing. It has the earlier colours then.
- A change inside a theme's own file, `themes/NAME.kdl`, is not noticed, and neither is a wallpaper that is replaced under the same name. Both count after the next opening, or at once with `bachctl lock check`.
- Before anybody has logged in, with `show-last-name no`, with a `plain` lock program that has no fallback, and without the folder that `sudo bachctl login setup gui` makes, the login wears Aurora.
- A wallpaper that is black in every dot counts as none.
- Tests: a save of each file is told once; the lock prepares anew, but not while it is locked; the file for the login holds the colours and only black dots; the picture that was there before is gone; the login draws its plain background from it.

## In plain words

When you pick another theme, your lock screen has it the next time it comes, and not only the time after that. Your login screen has the theme of whoever logged in last, without any setting. Your wallpaper is still shown there only when you ask for it.
