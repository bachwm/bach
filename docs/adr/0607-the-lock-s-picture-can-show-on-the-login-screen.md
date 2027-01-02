# 0607: The lock's picture can show on the login screen

Status: Accepted, partly superseded by 0645 (the file has three colours after the dots, and `bach-lock` gives a plain background when there is no wallpaper) and by 0684 (rule 6: without the line the three colours stay) and by 0660 (no `plain` program and no `fallback`)

## Context

The login screen looks like the lock, but behind it lies a plain gradient. It runs before anybody has logged in, as a user of its own, and cannot read anybody's files. RFC 0055 plans a way for a person to leave their background for it, and `login 1` has the word `picture` for it already ([ADR 0591](0591-the-guard-of-the-drawn-login-speaks-login-1.md), [ADR 0592](0592-bach-login-is-the-lock-screen-with-a-name-and-buttons.md)). Nobody left or handed over a picture yet.

Such a folder is the one place where any user of the computer can put something in front of the login. So the reading and the writing are the point here, not the drawing.

## Decision

1. **A person asks for it** with `show-on-login yes` in the `lock` block. It is off by default, because others can then see the picture. A `plain` lock program without `fallback yes` cannot give one, so there the line is a mistake.
2. **The lock program gives the picture when it has prepared:** one handle with `ready`, a sealed memory file of 122,880 bytes, 256 by 160 dots of plain colour. `bach-lock` gives the middle of the background it keeps, which is blurred and darkened. Only the program that would lock is heard: the one the settings name when it is guarded, otherwise Bach's own.
3. **What comes from the lock program counts as hostile.** Bach takes at most one handle, only with `ready`, and only from the program it started itself to prepare. A thread of its own looks at it: it must be a memory file that nobody can shrink or write to any more, of exactly that size. It is read once.
4. **The pictures lie in `/var/lib/bach-looks`,** one file for each person, named by the user number. The RFC had planned a folder inside `/var/lib/bach-login`. But that one is closed to everybody but the login, and stays so. The new one belongs to root, and everybody can put a file there but not list it (mode 1733, as in `/tmp` nobody can remove or replace another's file). `sudo bachctl login setup gui` makes it, also for a Bach that came as a package. It puts the rights of the folder right when they are not, and stops when something else lies there.
5. **Writing never opens what is there.** The person's Bach writes a new file under a random name and gives it its real name in one step. The thread does one job at a time. A newer one takes the place of one that waits, and one that is under way looks for a newer one before it gives the file its name, so a slow disk never brings a picture back. When Bach ends, it waits for the thread for at most a second.
6. **Without the line the picture goes,** at each start of Bach and each time it reads its settings. It also goes when the lock program gave none or a wrong one, or failed to prepare, or when Bach can start no program any more, so the login never shows an old picture. `bach-lock` gives only what it has just made. When the picture cannot be removed, `bachctl status` says so, also without a `lock` block. When a picture that is wanted could not be shared, Bach asks the lock program for it again the next time it reads its settings. It tells only of the newest job, and `bachctl lock check` waits until that is done.
7. **The login reads the picture of whoever logged in last.** Its guard says `last` and the user number. A thread opens the file without following links and without waiting, and asks the opened file whether it is a plain one, belongs to that person and has the right size. It copies it into a sealed memory file, and only that goes to the login program: before `start` when it was read by then, otherwise as soon as it is there.
8. **A login program that failed gets no picture the next time,** since the picture may be why. That is also so when it showed nothing in time or broke its contract with the guard. After a sleep the new one gets it again.
9. **Where the monitors stand is not in this step.** The RFC's second file, with places, scale and turn, comes later.

## Consequences

- With `show-last-name no` nothing is known about the last login, so there is no picture either.
- Whoever stands at the computer sees a very blurred version of the wallpaper. What another user copied before the line was taken out cannot be taken back.
- Another user can put a file or a folder under the person's number first. Then nothing is shared, and nothing of theirs is shown, because it does not belong to that person.
- `bachctl status` has a line for it, and `bachctl doctor` warns when the picture is missing.
- An encrypted home folder is no problem: nothing is read from it at the login.
- No new dependency and no `unsafe` code.
- Tests: links, pipes, folders, wrong sizes, files of others and changes during the reading; the ways through Bach on both sides; the real lock and login programs; and in the VM a person with a wallpaper, whose session leaves it and whose login screen shows it.

## In plain words

When you set a wallpaper for your lock screen, the login screen can now show it too. You ask for it with one line, `show-on-login yes`, in the `lock` part of Bach's settings.

The login screen is not allowed to look into your home folder, and it should not be. So your Bach leaves a small, blurred copy in a folder that is made for this. Anybody on the computer can put something into that folder, so the login takes only a file that is really yours, has exactly the right size, and is nothing but colours. Take the line out, and the copy is gone.
