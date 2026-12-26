# 0600: The guard tries a login before it is used

Status: Accepted; since 0602 point 1 takes only two names for the service

## Context

`sudo bachctl login use gui` will change which login the computer shows ([RFC 0054](../rfc/0054-packaging-and-release/rfc.md), "The login"). When our login does not let somebody in who the old one did, they notice after the restart, with nobody logged in. An account from a company's directory can be such a case, or a rule that the administrator set for one service and not for the other. So the command has to know the answer before it changes anything, and the only one who can give it is PAM, with the person's real password.

`bachctl` has no code that holds a password, and none that speaks to PAM. The checker of the lock (`bach-guard --check`, [ADR 0387](0387-a-process-of-its-own-checks-each-password.md)) has both, but it answers another question. It leaves out the rules of the account on purpose: a lock must open for the person who is already logged in, also when their account ended an hour ago. It takes the password over a line from the guard, and it ends at every question but the first hidden one.

## Decision

1. **`bach-guard --try NAME [SERVICE]` is one try of our login, at the terminal.** It asks PAM's service `bach-login`, or a new one that is to take its place ([ADR 0601](0601-one-command-sets-our-login-up.md)), as greetd does, for the password and then for the account's own rules (`pam_acct_mgmt`), and ends. It opens no session and changes no password. `bachctl` starts it from its own folder with an empty environment and learns only how it ended.
2. **It asks what PAM asks,** each question in its order, up to 16. So a service that wants a second word, such as a code, can be tried too. An answer to a hidden question is not shown, and Enter alone is none: the question comes again, because neither of our logins hands greetd an empty password.
3. **It ends with 0 only when PAM would let the person in.** 1 means that PAM would not: a wrong password, an account that has ended or may not log in here, or a password that has to be changed first. Then it says which of them. 2 means that nobody knows: no terminal, not started by root, no such account, no service file that belongs to root alone and checks a password itself, trouble inside PAM, also in the rules of the account, or a person who gave up with Ctrl+C, whatever PAM makes of that. Whoever starts it takes only 0 for a yes.
4. **A password that has to be changed first is a no.** greetd asks for the new one from version 0.10 on, older ones do not. `passwd` settles it in either case.
5. **The terminal is quiet only while it asks.** Before each question it switches the echo off, and right after the answer it puts back exactly the settings that it found, also when the person gives up, when nobody answers for five minutes, or when the terminal goes away. While PAM works, the terminal is as usual, so Ctrl+C ends both programs then. The questions go to the standard output, or to the standard error when only that one is a terminal. When neither is, nobody is asked.
6. **The password stays in the guard.** It lies in the buffer that the lock uses too: wiped after use and kept out of the swap space. Other programs of the person cannot read this process's memory. What PAM wants to say is shown without control characters, at most eight lines.
7. **The new calls to PAM stand in `pam.rs`,** the file that has the others, with `unsafe` code. They have a conversation of their own. Nothing that the lock uses has changed, and a test holds that the lock still opens where the account's rules say no.

## Consequences

- A wrong password counts as a failed login with `pam_faillock`, as at the login itself. Three in a row lock the account for a while. The next right one clears the count.
- What is tried is the password and the account, not the session that comes after them. A module that fails when a session is opened shows itself only at the first login. The text login and another console are there for that.
- Tests: `pam.rs` runs real PAM modules with service files made for the test, `login/tried.rs` asks at a terminal of its own, and `tests/login.rs` starts the program without a terminal. The VM test tries a wrong password, the right one, and the right one of an account that has ended, with the service file that a package installs.
- `bachctl login setup` starts it (ADR 0601).

## In plain words

Before you switch to Bach's login screen, you want to know that it lets you in. So the command that switches will ask for your password first and try it, exactly as the login screen would. For example, on a company laptop the old login may know your account and ours may not. Then you hear that now, and nothing is changed, instead of standing in front of a closed door after the restart.

Your password goes only to the small program that also checks it at the lock. The command that does the switching never sees it.
