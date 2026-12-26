# 0608: The login places the monitors as the last person did

Status: Accepted

## Context

The login screen knows no person's settings, because nobody has logged in yet. So it guesses the scale of each monitor, puts them side by side in the order in which they came, and turns none. Somebody whose monitor stands on its side, or whose main screen is the one in the middle, sees that anew at each login. `/etc/bach/login.kdl` can say it all for the whole computer ([ADR 0595](0595-a-mistake-in-login-kdl-costs-only-its-part.md), [ADR 0613](0613-the-login-begins-on-the-main-screen.md)), but it has to be written by hand, a second time.

RFC 0055 plans a second file beside the lock's picture for this. The picture is built ([ADR 0607](0607-the-lock-s-picture-can-show-on-the-login-screen.md)), with a folder, a thread that writes and one that reads.

## Decision

1. **A person's Bach leaves the file `NUMBER.monitors`** beside the picture in `/var/lib/bach-looks`, under the same line `show-on-login yes`. The rules of ADR 0607 for writing, removing and reading hold for it too. The names of monitors can hold their serial numbers, and others can read the file, so it is off without that line.
2. **It says how the screens stand,** in the words of the settings file: for each monitor that is here its spot, scale, turn and flip, and then the main screens that were named. It comes from the code that saves a screen profile (ADR 0561), so changes made in the settings window count as well. Nothing on trial goes into it.
3. **Bach writes it when the screens have stood still for the grace period** and it differs from what was written last, also when a change on trial is kept. A save of other settings writes it only when it is not there. When the monitors cannot be told apart, or there are more than eight, the file names none, so that no old one counts.
4. **The login takes nothing else from it.** The file is at most 16 KiB. One with a mistake is not used at all. A mode, a mirror, `screen off` and every other setting are left out, whoever wrote them there. So nobody can make the login dark with it.
5. **`login.kdl` wins.** When it holds a `main-screen`, a `name` or an `output`, the person's file does not count. These lines are one part (ADR 0595), and half of each file could mean something nobody wrote.
6. **It arrives a moment after the first picture,** because the login first learns who logged in last. Bach then goes on as after a save of the settings. The field moves to the main screen unless somebody has used a key or the mouse by then (ADR 0610).
7. **It counts also after the login program failed,** other than the picture. It holds numbers in the bounds of the settings file, and Bach reads it, not that program.

Rule 4 of ADR 0613 said that a main screen named with `bachctl` counts only for the session. With `show-on-login yes` it now counts for the login too.

## Considered

- **`bachctl login setup` copies the monitors into `login.kdl`.** No file from a person would be read, but the copy is old after the next change.
- **Leaving all profiles.** The login would then know every set of monitors. The last one is what is plugged in nearly always, and a monitor that the file does not name is placed as before.

## Consequences

- On a computer with several people the login changes with the one who logged in last. Somebody can leave their login turned upside down for the next person. `login.kdl` prevents that.
- With `show-last-name no` nobody knows the last person, so the login guesses as before.
- A monitor that somebody uses in another resolution than its best one has its best one at the login. The spots may then overlap. In that case the login keeps its usual order, and only the scale, the turn and the main screen are the person's.
- `bachctl status` says so when the file cannot be written or removed, on a line beside that of the picture, and `bachctl lock check` waits for both.
- No new dependency and no `unsafe` code.
- Tests: the text written by one driver and obeyed by another, a trial and its end, dark and mirrored monitors, twins, another resolution, a login program that failed, files that are too long or wrong, and `login.kdl` beside it. In the VM a session with a scaled main screen is killed, and the login after it must have the same.

## In plain words

If you use `show-on-login yes`, the login screen now also arranges your monitors the way you had them: which one is where, how big things are, which one is turned, and on which one you type your password. You do not have to write that down a second time.

Your Bach leaves a small note about it each time your screens change and stay that way. The login only takes places, sizes and turns from that note. It never switches a monitor off because of it.
