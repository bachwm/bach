# 0454: Bach says who holds the lock off, and the doctor names the lock that Bach uses

Status: Accepted, partly superseded by 0452 (the first rule under point 8: the doctor looks at the lock by the block that Bach says it goes by, also when `config.kdl` has another one), by 0653 (point 1: the line after the eight names says `others` and no number), and by 0659 (the rule under point 8 on what else starts a lock program: the doctor no longer reads the settings of `hypridle` and the arguments of `swayidle`)

## Context

A `lock` block said `after-minutes 1`, and the session did not lock. Bach was right by its own rules: an app asked it to keep the screens on, and by ADR 0393 such an app holds the lock off as well. The app was the desktop app of an assistant, which does so while the assistant works. But nothing said so. Neither `bachctl status` nor the log nor the black box had a word about it, and it took most of an hour to find.

A lock that does not come is a thing a person has to understand at once. Otherwise they take the lock for broken, or they walk away from an open session.

`bachctl doctor` did not help either. It said that hyprlock's settings were fine, while Bach locked with its own lock screen. And it did not say that `hypridle`, which was still started, called `hyprlock` at each lock, which Bach refuses with a `lock` block (ADR 0383).

## Decision

1. **`bachctl status` names each app that holds the lock off,** right under the line of the lock, with what it does: ``lock: held off by `claude-desktop` (process 4711), which asks to keep the screens on``. An app that captures a screen or a window holds them on as well (ADR 0351, 0352) and is named with that. There are at most 8 such lines, and then one with the number of the others.
2. **The name is what the app calls itself, and the number is the kernel's.** The name is the app id of the window that asks, or the name of the program when the window gives none. An app can call itself anything, so the number of its process stands beside it. The title of a window is never shown, since it tells what the person looks at.
3. **An app that asks but is not in sight is named too,** with the reason why it holds nothing off: ``lock: `mpv` (process 9) would hold it off, but its window is not in sight``. That explains the opposite surprise, a lock that comes while a film plays on another workspace.
4. **When the lock was due and an app held it off, Bach notes it once** for each stretch in which nobody used the machine. The log gets the names, the black box only what the apps did, since it holds no names (ADR 0045). The status keeps it until the session is locked: ``lock: 2 minutes ago it was due, after a minute without use, and `mpv` (process 9) held it off``. Whoever asks for the status has pressed keys to do so, and the film may be over by then, so the present alone would explain nothing.
   - The two clocks of ADR 0169 and 0393, for the screens and for the lock, are each read twice: as they are, and as they would stand if no app had held anything. What the second reading says has come, and the first says has not, was held off. So nothing else has to be guessed, and what sets a clock anew sets both readings, such as the console that comes back. Bach looks once a second and also right before a key, a movement, the console or `bachctl screens on` sets them anew, so a key pressed just after the lock was due hides nothing. Before `bachctl screens on` it only takes this note. Whether to lock is not decided there, since that request leaves the lock's own clock alone.
   - The lock is due at the first of its own minutes and those of the screens, because the session is locked before the screens go dark (ADR 0393).
   - The name is that of the app that held it last in that stretch, also when it had stopped by the time the lock was due.
5. **The status says what last used the machine:** ``last used: 75 s ago: `MX Master 3` moved the pointer``. A mouse that sends movements by itself is a person to Bach, and this line shows it. It names a key, a button, a movement, a scroll, a gesture or the lid, and the device. It never says which key.
6. **Without a lock by time the same lines speak of the screens,** which then go dark by time alone: ``screens: kept on by …``.
7. **While the session is locked none of this is said.** Nothing holds a lock off that is there, and what the person did last is nobody's business then.
8. **`bachctl doctor` begins its part about the lock with the one that Bach uses:** `Bach locks with its own lock screen, after a minute without use`. When a Bach runs, this comes from its status and not from the settings file.
   - **It looks further only when the running Bach and `config.kdl` say the same:** whether the program, the guard and their files are there, and whether hyprlock's settings work in Bach. After `bachctl config rollback`, or with a mistake in the file, the two differ. Then the doctor names the lock that Bach uses, says that it looked at nothing more, and says what brings the two together. Checks of a file that nobody uses would only mislead.
   - **A lock that would fail or that another one stands in for, and a session that is locked now, are told first and in Bach's own words.** No lock is then called the one that Bach uses.
   - **What else starts a lock program is measured by the `lock` block that Bach runs with.** With such a block Bach refuses it. So the doctor warns when something started with Bach still starts `hyprlock`, `swaylock` or `gtklock` by itself, and says what to write instead. It finds this in the settings of `hypridle`, in the arguments of `swayidle` and in the lines of `wm.kdl`, and also in idle tools that run in this session although no file names them.
   - The new lines of the status are shown as they are and count as no fault, since a film that plays is none. A line about an earlier lock, or about a lock program that Bach did not start, does not mean that Bach runs with a `lock` block.

## Consequences

- Nothing changes in when Bach locks. A setting for people who want no app to hold their lock off is the next step.
- The kernel cuts the name of a program after 15 letters. Where that happened Bach now completes it from the name of the program's file, also in the line it writes when it lets an app go (ADR 0266).
- Bach names only what it hears itself, through Wayland. An app that asks through D-Bus alone holds nothing in Bach and is not named.
- This was tried with a real Chrome, version 159, on Bach's real server. A playing video holds the lock off, also without sound and also after another window has taken the keyboard, and it stops doing so when it is paused. One case is missing. Chrome asks through Wayland only while one of its own windows has the keyboard, so a video that begins at another moment, such as the next one of a list, holds nothing off. It asks for that through D-Bus too, where nobody answers it in Bach. That gets a step of its own.
- Tests: who is named and with which reason, for asking windows in sight and out of sight, for one app with several windows, for captures of a screen and a window, and for nobody while locked (`wayland/idling.rs`, `capturing.rs`, `sharing.rs`); the lines (`control/awake.rs`, `control.rs`); when the lock or the dark screens were due, whichever comes first, also when the app stopped before that, and that it is noted once (`backend/idle.rs`); the doctor's findings (`doctor/tests.rs`).
- In the part `--unused` of the VM test an app now asks to keep the screens on. The status must name it with its real process and say which keyboard was used last. The session must still be open after a minute without use, the log must say why with the name and the black box without it. Once the app is gone the status must say that the lock was due and who held it off, and after the next lock it must say so no more. Two planted bugs go with that: a status that names nobody, and a Bach that notes nothing.

## In plain words

If your session does not lock although you left it alone, `bachctl status` now tells you why. It names the program that keeps it open, for example a browser that plays a video. It also tells you when the lock should have come the last time, and what last touched the machine, so you can spot a mouse that moves by itself.

`bachctl doctor` now says which lock screen Bach really uses. If an old helper program still tries to start another one, it tells you which file to change.
