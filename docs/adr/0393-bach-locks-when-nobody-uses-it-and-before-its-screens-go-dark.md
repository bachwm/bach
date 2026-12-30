# 0393: Bach locks when nobody uses it and before its screens go dark

Status: Accepted, partly superseded by 0500 (a docked laptop with its lid closed); since 0718 the picture gets darker half a minute before Bach locks by time

## Context

Until now something had to ask for the lock: `bachctl lock`, the lock key or a program such as `swayidle`. A person who walks away without asking leaves an open session. Whoever sees dark screens takes them for locked ones, and Bach switches its screens off by itself after ten minutes (ADR 0169) without locking anything. RFC 0055 says that Bach locks after 5 minutes without use and that dark means locked. The time is 5 minutes and a setting.

## Decision

1. **`after-minutes N` in the `lock` block** says after how many minutes without use Bach locks. It takes 0 to 1440, is 5 when left out, and 0 means never by time. Without a `lock` block nothing changes, since Bach has no lock program to start then.
2. **The time without use has a clock of its own,** apart from the one that switches the screens off. It takes the longer of two kernel clocks, of which one goes on while the machine sleeps, so a night asleep counts as a night. It also runs while another console is shown, and coming back from there is no use by itself: only a key, a click or a movement is.
3. **It is looked at before anything of the person is passed on:** at each key, click and movement, at each tick of the idle clock and when Bach gets its console back, before the first frame. A key that comes after the time has passed meets a locked session, even when no tick came between.
4. **What holds the screens on holds the lock off too,** as a video in a drawn window does (ADR 0170). It does so only while Bach has the display. Bach asks for it at the moment the time is up, so that a video that began a moment before counts. It does not ask when the machine slept since the last use, which the two clocks tell: then the time ran out in the sleep, and it locks although a video holds the screens on. What held them on before a sleep, or before another console was shown, does not count afterwards either.
5. **Dark means locked.** Before the screens go off, by time or by `bachctl screens off`, Bach locks. With `after-minutes 0` it does not, since that setting says that the person wants no lock they did not ask for.
6. **While the session is locked by the settings' lock program, the screens go off after one minute** without use, or sooner when `screens-off-after-minutes` says so, and never when that is 0. A lock never puts off a time that was running already: with 5 minutes for both, the screens go off at the fifth minute and not at the sixth. A lock that came from another program changes nothing there.
7. **The key or button that lights dark screens goes to nobody.** Nobody knows what a blind press meant, and it must not land in the password. The press reaches nobody anyway: the keyboard and the pointer go only to something that is drawn (ADR 0160), and on dark screens nothing is. But a fast machine draws the lock before the finger is up again, and the lock program then heard the key being let go, which the VM test showed on the CI machine. So while the session is locked, a key that goes down when nobody has the keyboard is told to nobody at all, neither as held when the lock is drawn nor when it is let go. Shift and the like still count for the next key.
8. **`bachctl status` says it:** `lock: open; 5 minutes without use, Ctrl+Alt+Shift+l or`, followed by `bachctl lock` and the program. The black box says why the session was locked: `the screens go off` or `nobody used the machine`.

### A docked laptop with its lid closed

Dark screens can make logind count no monitor at the dock, and with a closed lid it then puts the machine to sleep. So it was before this step, ten minutes after the last use. Now it can come one minute after a lock, so after about six minutes, or a minute after the lock key.

Nothing is built against that here. Bach locks before the screens go dark, so the session is locked when the machine sleeps, and it is no hole. Bach's part in lids and power is a piece of work of its own, which comes later (the roadmap, end of M4). Whoever wants the docked machine to stay awake until then has two ways: `screens-off-after-minutes 0` in Bach's settings, or `HandleLidSwitch=ignore` for logind.

## Consequences

- Whoever has a `lock` block today gets the 5 minutes with this change. There is no lock program of ours yet, so nobody has such a block by default.
- An idle tool beside Bach, such as `swayidle`, is no longer needed for locking. When both run, whoever is first locks, and the other one finds the session locked.
- Not built yet: the lock before a sleep and after one that nobody announced, which is the next step. A machine that slept past the time is already found locked by rule 3, but only when it wakes, not before it sleeps.
- Tests: the clock over a sleep and the two times that end the light (`backend/idle.rs`), the rules of time, of dark screens and of the one minute, with `after-minutes` left out, 0, 5 and 60, with and without a lock, with a window that holds the screens on (`wayland/by_itself.rs`), the settings and the status line. The VM test gets a ninth part, `--unused`: `bachctl screens off` must lock an open session and must not when the `lock` block is gone, the key that lights the screens, held down until the lock is drawn, must not reach the lock program and the next one must, and a session behind another console, to which the person came back for a moment in between, must be locked a minute after its last use, with no open frame on the return. One planted bug leaves the session open when the screens go off, one stops the clock while another console is shown, one takes the return from there for use, and one lets the lock program hear the key that lights the screens being let go.

## In plain words

Bach now locks by itself, after 5 minutes in which nobody touched the machine, or after as many as you write in the settings. A film that plays keeps it open. It also locks whenever it switches the screens off, so a dark screen is a locked one. The key you press to light the screens again is not typed into the password field. One thing to know: on a dock with the lid closed, Linux can put the laptop to sleep when all screens are dark, and that now happens some minutes sooner than before. Your session is locked then, and a setting keeps the screens on if you do not want it.
