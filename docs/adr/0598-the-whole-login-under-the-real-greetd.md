# 0598: The whole login is tried under the real greetd

Status: Accepted

## Context

The login is made of six programs: greetd, the script it starts, `bach --login`, its guard, the login program, and the text login. Each was tested by itself, and together by hand. What a person needs is that they work together, also when one of them dies.

A mistake here keeps the person out of their computer. So it has to be found before a change is merged, on imaginary screens, and not on somebody's laptop.

## Decision

1. **The VM test gets a tenth part, `--login`.** It runs beside the others, with the same limits.
2. **greetd is the real one,** version 0.10.3, built from a pinned commit into the cache of the VM test, as WLCS and `xwayland-satellite` are (ADR 0130, 0257). The package of the machine that runs the test would be another version each time, or none.
3. **PAM is the real one too,** with the service file that a package will install, for the distribution that the VM runs from. The accounts are made for the test alone: `passwd`, `shadow`, `group` and `/etc/pam.d` are laid over those of the VM, for this one VM.
4. **Everything is done from outside.** Keys come from a keyboard that the kernel makes, and the test reads what anyone could read: the processes, the monitors that are lit, the text console, the black box and what the session says about itself. No program is told that it is being tested.
5. **The test waits until the login rests** before it presses the next key: until the guard and the login program have used nearly no processor time for half a second. A fixed pause would be too short on a slow machine and a waste on a fast one.
6. **A name that does not exist is asked for a password like any other.** The first run of this test found that it was not: our service file let `pam_faillock` refuse an unknown name at once. So a stranger could try names and see which ones exist here. The line now passes such a name on, and it is refused after the password, with the same words and after the same time. An account that is locked after too many wrong passwords is still told so at once, because its owner has to know.

## Consequences

- What the part does, in this order: a password typed as the name, a wrong password, and the right one; the login program and its guard killed while the password is asked for; a locked Bach session killed, after which only the login may be there and none of that session's programs, its lock and its guard included; the login killed three times, after which the text login lets the person in; the emergency key; a login that stands still because the seat's service is stopped, which must end by itself. At the end nothing of all this may be left: no program of ours, whoever started it, and no socket that a session listened on.
- Neither password may be found in the black box, in what greetd printed, or in what the login keeps, also after the text login let somebody in.
- The part needs `libpam` and its modules where the VM test runs. Both are on every Debian, Ubuntu and Arch.
- A second login program, made from the contract alone, is still missing here, as is a login with two questions and one that is interrupted by a sleep.

## In plain words

Until now I tried the whole login by hand in a small virtual computer. Now the tests do it with every change: they type a wrong password, then the right one, kill parts of the login at bad moments, freeze it, and check that somebody can still log in each time.

It paid off at once. If you typed a name that does not exist, the login said no before it asked for a password. That told a stranger which names exist on your computer. Now it always asks for a password first.
