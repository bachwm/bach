# 0597: A login that hangs ends, and its buttons reach logind

Status: Accepted

## Context

`bach --login` shows the login screen (ADR 0596). Two things were left open there.

A thread watches whether Bach's main loop still turns, and writes a note when it stands still (ADR 0109). In a session it does no more, because ending Bach would cost the person their apps. At the login there is nothing to lose, and a picture that stands still keeps everybody out: no key is heard, so not even the emergency key brings the text login.

The login screen has buttons for a sleep, a restart and switching off. Bach heard them and did nothing.

## Decision

1. **A login whose main loop has stood still for 30 seconds ends itself.** A thread of its own looks once a second. The script that greetd runs then tries again, and after three such ends the text login comes (ADR 0593).
2. **That thread is the first thing a login starts, and it is never stopped.** So it also covers what comes before the first turn of the loop, such as opening the seat, and the way out. When it cannot be started, the login fails at once. It opens nothing before the starter runs, because the starter must inherit no handle (ADR 0191). Only then it blocks the stop signals for itself, as the main thread does. If the end comes so early that the thread that prints does not run yet, it says nothing: printing could wait for a reader that never comes.
3. **It ends Bach with `SIGKILL`.** Any gentler way runs code that could hang as well, such as that of a graphics driver, and a crash could leave a file with what was in Bach's memory. The kernel takes the display back by itself.
4. **A stopped process has not hung.** When the thread itself could not run for a while, each look counts for 2 seconds at most. The time of a sleep does not count at all.
5. **The three buttons are calls to logind:** `Suspend`, `Reboot` and `PowerOff`, each from a short-lived thread, with 5 seconds from the press for everything, the connection to the bus included. These seconds go on while the computer sleeps. What was not passed on by then is dropped, so no button works minutes later. So is a press that Bach had not passed on when the computer fell asleep or when the program that asked was gone: Bach looks for a sleep before it hears anything from the login. One runs at a time. Another button pressed meanwhile is told at once that nothing came of it, and the same one again is not asked twice. Bach tells logind that nobody can answer a question. So logind refuses what would need a password, for example a restart while somebody else is logged in.
6. **What logind did not do is said on the screen.** `login 1` gets the word `power-failed`, with what was asked for. When logind heard the call and its answer did not come, the computer may still go down, and the word is `power-unsure`. Only the program that asked is told, not one that was started since. A program that does not know these words passes over them, as the contract says, so the version stays 1. The reason stands in Bach's output alone: it can name who else is logged in, so the black box only hears that nothing came of it.

## Consequences

- A graphics driver that needs longer than 30 seconds to start would never get through. The time begins anew before the card is taken, and again after it.
- `bach-login` shows the failure until the next key or click, and beside the reason when nobody can log in.
- Tests: the count of the seconds with a clock of its own, a thread that ends what stands still, and the three calls against a stand-in logind on a real bus, also one that refuses, one that is gone, one that never answers, a bus that says nothing at all, and one that says something only after a sleep. Tried by hand in a VM with the real greetd: with the seat's service stopped, Bach waited for a new keyboard for ever. It ended after 30 seconds, two more starts ended the same way, and then the text login stood there. The part of the VM test for the login, which follows, does the same.

## In plain words

If the login screen freezes, it now ends by itself after half a minute and starts again. If it keeps freezing, the plain text login comes. You never have to switch the computer off for it.

The buttons "Sleep", "Restart" and "Shut down" on the login screen now do what they say. When the system refuses, for example because somebody else is still logged in, the screen tells you that it did not happen.
