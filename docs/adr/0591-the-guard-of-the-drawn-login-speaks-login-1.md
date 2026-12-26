# 0591: The guard of the drawn login speaks `login 1`

Status: Accepted

## Context

Bach's drawn login will be three programs: `bach-core --login`, which shows the screens and hears the keys, a login program, which draws and is not trusted, and the guard, which alone talks to `greetd` (RFC 0055). [ADR 0590](0590-the-text-login-is-the-guard-with-a-front-of-text.md) built the rules of a login and gave them a front of text. This record gives them their second front: the words of the contract `login 1`, which stand in `contracts.md` for people who write login programs.

Open were the words between Bach and this guard, which nobody else uses, what the guard does with a sleep that it notices before Bach does, and where it keeps who logged in last.

## Decision

1. **`bach-guard --login` is the guard of the drawn login.** Its standard input is its line to Bach, as with `--lock`, and it finds greetd by `GREETD_SOCK`. The code is `login/drawn.rs`, over the same `login/rules.rs` as the text login. The words are read and written in `login/words.rs`.
2. **What both guards do with a line is one part, `lines.rs`:** a message with or without a handle from Bach, and a program's messages with their limits of 1,024 bytes and 100 in a second. It was taken out of the guard of the lock, which behaves as before.
3. **Bach says two things:** `login remembers PATH` or `login forgets PATH`, once, and `program N` with the line of a new login program. PATH is where `bach-guard` lies on the disk. The guard itself runs from a sealed copy, which greetd could not start as `--begin`. `forgets` is what `show-last-name no` in `/etc/bach/login.kdl` becomes.
4. **The guard says to Bach:** `here` at its start, `well` every 5 seconds, `broken N WHY` for a program that broke the contract, `slept N` for one that it let go because the computer slept, `unable WHY` when nobody can log in here, `failed WHY` when greetd is gone or silent, and `started` when greetd starts the session. After `started` and `failed` it ends.
5. **greetd is told to cancel at the guard's start, whenever a login program comes, goes, breaks the contract or is let go, and in the cases of ADR 0590.** The one at the start is sent also when the list of sessions cannot be read. Without a program nobody is asked anything. When a program is let go because it does not read, or turns out to be gone, before the answer that it gave last is passed on, that answer is thrown away and the login is cancelled.
6. **A sleep ends the login program's turn.** When the guard's note no longer fits, it closes that program's line, forgets the login and waits for the next program, whether or not Bach has noticed the sleep. The note is compared as in the text login, also right before each word to greetd.
7. **An answer counts only with the number of the question that is open.** One with another number is thrown away unread, except that its form is checked. An answer to the open question with the wrong word, such as a name where a password was asked for, breaks the contract. So does a session that is not on the list. What was sent is never repeated in a message to Bach.
8. **Who logged in last is one small file, `/var/lib/bach-login/last`:** the name, the number of the user and the identifier of the session. It is written when greetd has said yes to the session, as a new file that then takes the name. The guard opens the folder first and does everything inside what it opened. When the folder is a link, belongs to somebody else or can be changed by others, nothing is read, written or removed there. In a folder that passes, the file is read only when it is a plain file of the login's user that nobody else can change. Writing and `forgets` do not look at what stands there under that name: they replace or remove it, a link too, and never follow it. The name that somebody types stays in a wiped buffer until then, because people type their password there by mistake. With `forgets` the file is removed. Asking for the number of the user and writing happen in a thread of their own, for which the guard waits at most 1 second before it says `started`. A slow disk or a slow directory of users then costs the name on the next login screen, and never the session.
9. **The number of the user is asked of the system with `getpwnam_r`,** and the checker's question for a name now uses `getpwuid_r`. Both write into memory of the caller, so two threads that ask at once cannot mix up the answers. They stand in `pam.rs`, the file that has `unsafe` calls already (ADR 0387).

## Consequences

- Nothing starts this guard yet. `bach-core --login` comes in a later step, and so do the login program and the settings file.
- The folder `/var/lib/bach-login` has to be made by the package, for the user of the login. Without it logins work and nobody is remembered.
- When greetd says yes and the computer sleeps before the session begins, the session does not begin (ADR 0590), but its person stands in the file as the last one.
- No new dependency.
- Tests: the login of `contracts.md` from start to end against a stand-in greetd; a late password; every wrong form; a program that goes away; a sleep that is noticed at an answer and one in the moment before the answer is sent; a session that greetd starts although the program is gone; a program that reads nothing and still answers, and one that answers and is gone; a list that cannot be read; a system that does not say who a user is; a greetd that goes away; the file and its folder with links, other people's rights and broken text. The run with a second login program and the real greetd in the VM comes later (L.17 to L.22 and L.58 of the RFC).

## In plain words

The login screen that you will see is only a picture with a field. It cannot let anybody in. Behind it stands a second program, the guard. It takes what you typed, asks the system whether it is right, and starts your desktop.

This change is that guard. If the picture crashes, a half-finished login is thrown away. If you type a password and close the lid before Enter, the guard drops it. And it remembers who logged in last, so that the screen can greet you with your name. It writes that down only after a login that worked, never what somebody typed into the field by mistake.
