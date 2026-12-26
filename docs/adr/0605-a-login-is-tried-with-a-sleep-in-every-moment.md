# 0605: A login is tried with a sleep in every moment

Status: Accepted

## Context

A laptop is closed in the middle of a login: a password stands in the field, or the session is chosen and about to begin. Hours later somebody else opens it. Whatever was on its way must be worth nothing then. ADR 0590 and 0591 built that: the guard and `bach-guard --begin` compare how long the machine has slept, and a login that a sleep interrupted begins again with the name.

Until now this was tested with a clock that the test moves. Whether it holds with greetd, PAM, a real console and a computer that really sleeps, nobody had seen. RFC 0055 asks for that in the VM (L.18, L.56).

## Decision

1. **The VM part `--login` ends with a real sleep.** After it the VM has no disk any more (ADR 0021), so greetd, Bach, both logins, PAM's modules, a shell and the program that presses the keys are copied into memory first, and the test goes on from there.
2. **One sleep interrupts six logins at once.** The drawn login runs on the screens. Beside it run five text logins, each with a greetd, a terminal and a person of its own. Each is brought to another moment and held there until after the wake-up:

   | The sleep comes | Held by |
   |---|---|
   | after the password was typed and before Enter, as text | nothing is pressed |
   | after Enter, before the drawn login has told the guard the password | the login program is stopped, and goes on only after the wake-up |
   | while PAM checks the password | a script in PAM's service |
   | after the password was right, while the session is asked for | nothing is pressed |
   | after the person's own shell was picked, before `--begin` looks at the clock | a script in PAM's service |
   | while the person's profile runs | the profile itself |

3. **None of the six may begin a session.** Each login has to say why and ask for the name again, and Enter alone may do nothing. The profile leaves a mark: it may stand there only for the login whose profile ran before the sleep. After that each of the six gets in with the password.
4. **After the sleep Bach and the guard are the same, and the login program is a new one.** That is what ADR 0591 (point 6) and ADR 0594 (point 7) want: nothing that was typed before it is still in any program that somebody sees. The password that the stopped one sends when it goes on is thrown away. The black box has to say that the sleep was the reason, so a program that crashes at the wake-up does not pass.
5. **The terminals of the text logins are made by the test** and not by the kernel's consoles, because there is only one console that shows, and the drawn login has it. greetd is told `vt = "none"` for them. What greetd prints goes into a file of its own, so that the test reads on the terminal only what a person would.

## Consequences

- Nothing in how Bach, the guard or the logins behave had to change: all six began again at the first try. Bach only says the reason now also when it notices the sleep before its guard does ([ADR 0602](0602-four-small-corrections-to-the-login.md)).
- The test does not guess when a key has arrived. The keyboard says when it has pressed what it was asked to, and the test then looks, without taking anything away, at what waits for the stopped login program: the sleep comes only once Enter lies there.
- A sleep that comes while the person's Bach has begun and shows no picture yet is not covered here. The person's Bach compares the time of the sleep then and locks ([ADR 0606](0606-a-sleep-right-after-the-login-locks-the-session.md)), which has tests of its own.
- There is only one sleep. A second one in the same VM wakes at once, because the event of its clock that ended the first one stays set (seen on Dec 25: it slept 0.0 seconds). So every moment has to be in this one.
- The part takes about half a minute longer.

## In plain words

Imagine you type your password, get called away and close the laptop before you press Enter. Later somebody else opens it and presses Enter. That must not let them in. The same goes for every other moment of a login: while the password is checked, while you choose a session, while your desktop is just starting.

The big test now really puts its small computer to sleep in the middle of six logins at once, each at another moment, and wakes it. Every one of them has to say that the computer slept, and to want the name and the password anew.
