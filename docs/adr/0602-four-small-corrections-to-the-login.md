# 0602: Four small corrections to the login's start and setup

Status: Accepted

## Context

The login is on `main` in all its parts. The review of [ADR 0601](0601-one-command-sets-our-login-up.md) and the first runs with a computer that really sleeps ([ADR 0605](0605-a-login-is-tried-with-a-sleep-in-every-moment.md)) showed four places where a decision was looser than it should be. None of them let anybody in.

## Decision

1. **A program of its own waits for the Enter of `bach-login-start`** ([ADR 0593](0593-a-script-stands-between-greetd-and-the-logins.md), point 2). A shell that waits for a line itself can overlook a word to end that comes right before: 9 of 2,000 runs under load did. The script starts `sh -c 'read -r _'` as it starts the logins, and waits for that as it waits for them. In 2,000 runs none overlooked it.
2. **`bach-guard --try` takes two names for PAM's service and no other:** `bach-login`, and `bach-login.new`, which is to take its place ([ADR 0600](0600-the-guard-tries-a-login-before-it-is-used.md), point 1). Any other name is refused before PAM is asked.
3. **Until the password was right, `bachctl login setup` only puts new files beside the old ones.** It opens its folder to everybody only after that; it did so before. When a step fails after that, it says which one, and also that the new programs may be in place already. Running it again does all steps again.
4. **Bach says why a login begins anew after a sleep, whoever noticed the sleep first.** Until now it said so only when its guard noticed. A login program that is there when Bach itself finds the sleep goes for the same reason, and the same line stands in the log and the black box, once.

## Consequences

- ADR 0593, 0600 and 0601 stand otherwise as they are.
- The VM test can tell a login program that went because of the sleep from one that crashed at the wake-up.

## In plain words

Four small things around the login screen are now exact. The start script no longer misses the word that it should end. The try of your password can only ever ask for our own login. The setup command opens its folder to others only once your password was right, and when something fails afterwards it says how far it came. And after a sleep the log always says that the sleep is why the login began again.
