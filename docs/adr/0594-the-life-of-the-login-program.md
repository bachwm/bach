# 0594: The life of the login program, and the three ends of a login

Status: Accepted

## Context

`bach-core --login` is to show the login screen, a program that Bach starts, with a guard beside it that alone speaks with greetd ([ADR 0591](0591-the-guard-of-the-drawn-login-speaks-login-1.md)). Either of the two can crash, hang or show nothing. RFC 0055 says what Bach does then. As at the lock ([ADR 0381](0381-the-lock-program-s-life-and-what-opens-the-session.md)), these rules go into `bach-model` before anything in Bach follows them.

The rules of the lock (`locker`) do not fit as they are. A lock guards an open session and must stay whatever happens. A login guards nothing: its session does not exist yet. So a login that does not work should end, and end in a way that tells the script why ([ADR 0593](0593-a-script-stands-between-greetd-and-the-logins.md)), because the text login can only come after it. Nobody takes a login over by hand, no word opens it, and no setting says how often it may start again.

## Decision

1. **`greeter` in `bach-model` holds the rules.** It is told what happens and answers with what to do: start the guard, start a login program, end one of them, or finish.
2. **There are three ends.** `SessionStarts`: the guard says that greetd starts the session, and Bach ends with 0. `GaveUp`: another try would not help, and Bach ends with 10, so that the text login comes at once. `Failed`: any other end, which the script counts as one of its three.
3. **Bach gives up in four cases:** after five failures in all, however long each program ran; 10 seconds after the guard says that nobody can log in here, counted from the first time it says so; at once with the emergency key; and at once when no program is left that fits.
4. **Bach fails in two cases:** when the guard says that greetd is gone, and when the process that starts programs for Bach is gone and a login program would have to be started. One that still runs then stays, because it may be all that is needed. When no program is left that fits, Bach gives up all the same, since a new Bach would find the same programs.
5. **One failure is:** a login program that ends, hangs or breaks its contract, a guard that ends, together with the program that goes with it, and a program that has shown nothing on any lit screen for 30 seconds. While every screen is dark or none is plugged in, those 30 seconds do not run, and they begin anew when a screen is lit. They begin when the program is really started and not when Bach asks for it, because the start can be slow on a cold disk. The start itself has 30 seconds as well: a process that starts programs and stands still must not hold the login up for good, and nobody else would notice it. A guard that ends while no login program runs comes back with the next one and is no failure.
6. **The order is the lock's:** the program of the settings twice, then Bach's own, and Bach's own also for the last start that is left. A program that does not fit gives way at once, without a pause, and is not started again. The pauses after the others are none, 1, 2 and 4 seconds.
7. **A sleep is no failure.** Bach ends the login program at the notice of a sleep, starts none until the wake-up, and starts a new one then. A pause that was running is not cut short. A guard notices a sleep by itself too, from the clocks, and lets the program go. That is free once for each sleep that Bach knows of. The next time counts as a failure, so that a guard with a wrong clock cannot go on for ever.
8. **What an earlier program or guard still says changes nothing.** Each start has a number, and a word that carries an old one is not heard.
9. **The rules check themselves,** as the lock's do (`Greeter::broken`).

## Consequences

- Nothing in Bach changes yet. The next step makes `bach-core --login`, which follows these rules.
- A login with nobody in front of it never fails by itself: five failures need programs that break.
- Someone who presses the emergency key at a login that works gets the text login. It asks for the same password, so nothing is won by it.
- Tests: 20 for single rules, and a random test that keeps its own books: which program may come and when, which failures there were, what is due next, that nothing starts twice or during a sleep, that no old word counts, and which of the three ends has to come. 28 planted bugs.
- Three small things from the last review of ADR 0593 are repaired here: the script switches the echo off before it asks the terminal for anything else, so that a password typed at that moment is not shown; it signals its log program only while that is still its own child; and a test of the login screen no longer depends on how much of the minute is left.

## In plain words

When a login screen breaks, waiting does not help anyone. So Bach starts it again, but only a few times. After five failures Bach ends itself, and you get the plain text login instead.

For example, you try somebody else's login screen, and it crashes. Bach starts it once more. It crashes again, so Bach's own login screen comes, and you log in as usual. If that one breaks too, the text login comes, about ten seconds after the first crash.

A login screen that runs but shows nothing counts as broken after 30 seconds. A computer without a monitor just waits. These are only the rules, with their tests. The next step makes Bach follow them.
