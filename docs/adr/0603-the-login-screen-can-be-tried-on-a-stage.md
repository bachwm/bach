# 0603: The login screen can be tried on a stage

Status: Accepted

## Context

A login screen that does not work is found out after a restart, by a person who then stands before their own computer and cannot get in. So it has to be seen and used before anybody turns it on, and whoever writes another login program for Bach needs the same. The lock screen has a stage for this, Bach in a window with a password that everybody knows (ADR 0399). The login could so far be seen only in the VM test and as pictures.

What is tried should be what runs later, as with the lock: a second login beside the real one would show nothing about the real one.

## Decision

1. **`cargo xtask login-stage [PROGRAM ARGS]` builds the stage from the checkout and opens it.** It is the window, the screens and the keys of the lock's stage. What differs between a lock and a login on it is one trait, `Piece`, with one file for each (`stage/locks.rs`, `stage/logs_in.rs`). Like the lock's, it is an example program, `login-stage`, and the installed `bach` has no way to open it.
2. **It runs the code of a real login:** the rules by which the login program and the guard are started and given up on, both lines, the guard's own loop, the list of sessions that are installed on this computer, and `bach-login` or the program that is named. It reads `/etc/bach/login.kdl` by the rules of a real login, also the one that a file which cannot be read within 5 seconds counts as one with a mistake. So a person who has written that file sees its keyboard, and the program that it names, before it counts.
3. **Only greetd is a stand-in.** The example `stage-guard` has a small one, which the guard reaches over a socket as it reaches the real one. The socket has no name and both ends of it are in that one process, so nothing is made or removed for it anywhere. Like greetd it starts a session only for somebody who was let in, and refuses what comes in the wrong order. Every name may log in there. The password `bach` is right, and other words show what else can happen: `slow` takes 5 seconds, `talk` says two lines first, `code` asks a second question, `new` asks for a new password twice, `broken` cannot be checked. Everything else is wrong. Nobody's real password is asked for or checked, and no account is touched.
4. **A login has an end, and the stage shows it.** When the session would start, or the text login would come, the window is dark for 3 seconds, the terminal says what would happen on a real computer, and the login screen comes back, as if that session had ended. What is pressed while the window is dark counts for no login, each login begins in the first keyboard layout, and the next one waits until the programs of the last one were told to end. When that is not possible within 10 seconds more, the stage ends and says why. It waits at most 5 seconds for the program that starts its programs, says so when that one stands still, and does not kill it: that one ends its programs and itself as soon as it runs again.
5. **It changes nothing.** The buttons for sleep, restart and switching off reach the stage and nothing beyond it. It says that nothing came of them, so the login screen shows that case. Who logged in last is kept in the stage's own folder, so the second login of a stage knows the name, and it is gone when the stage ends.
6. **F1 to F3 plug screens in and out, and F4 crashes the login program,** as on the lock's stage. All other keys go to the login, the emergency key too.

## Consequences

- The guard's loop for a login takes the folder in which it keeps who logged in last. `bach-guard` uses `/var/lib/bach-login`, the stage its own folder, which the starter of this stage names in `BACH_LOGIN_STAGE`; the stage of the lock has no such name. The installed guard does not know that name, and no lock or login program is told of it.
- The stage says nothing about PAM, greetd, the script that greetd starts, or the change to the session. The VM test covers these with the real greetd (ADR 0598).
- A computer without an installed session shows on the stage what it would show at a login: that nobody can log in.
- No test in CI opens the window. Tests cover the stand-in for greetd with each of its words, and the dark moment after each end with the new beginning after it. By hand, in an X server without a monitor, all the words of point 3 were tried, and so were screens that come and go, the crash, a button and the emergency key.

## In plain words

You can now look at the login screen and use it without logging out and without any risk. `cargo xtask login-stage` opens a window with it. Type any name and the password `bach`. The window goes dark for a moment, where your session would start, and then the login screen is back and knows your name.

Your real password has no place there, and the buttons for sleep and switching off do nothing. Whoever writes another login screen for Bach can try it the same way.
