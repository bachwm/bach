# 0461: Without a `lock` block Bach locks where the password can open it

Status: Accepted. Builds another part of step 5 of RFC 0054. Changes rule 1 of 0383 and the words of RFC 0055 about a file without a `lock` block.

## Context

Bach locked by itself only with a `lock` block in `config.kdl`. Someone who installs Bach and writes no settings had no lock at all: no key, none after some minutes, none before a sleep. Most people never find out about such a gap.

So Bach locks after 5 minutes by itself. But a lock that nobody asked for must not shut a person out. Our PAM file checks the passwords of accounts of this computer. An account that comes from a company's directory or from `systemd-homed`, or one without a password, could never open that lock.

## Options considered

- **Lock everybody.** Shuts out exactly the people who did not know that there is a lock. Rejected.
- **Try the password at the login and remember that it was right.** Bach does not see it with any other login screen, and it should not. Rejected.
- **Ask PAM with an empty password.** It counts as a wrong try, and after three of those `pam_faillock` closes the account. Rejected.
- **Have the guard look where the account's password is kept.** Chosen. The guard is asked beforehand anyway (ADR 0451).

## Decision

1. **Without a `lock` line Bach behaves as if `lock { }` stood there, when it knows three things:** the guard can check a password and found no trouble (ADR 0451), Bach's own lock is ready (ADR 0392), and the account is one of this computer with a password. Then everything of the lock works: the key, `bachctl lock`, 5 minutes without use, dark screens, sleep, and logind's word.
2. **The guard finds out about the account.** Its look reads `/etc/passwd` for a line with the person's name and number, and then asks `/usr/bin/passwd -S`, which says of one's own account whether a password is set, switched off or missing. It gives that program 3 seconds. The answer goes to Bach as a word of its own: `password`, `no-password` with the reason, or `password-unknown` with the reason, for example when `passwd` is silent or says something else. Bach locks only after `password`. A trouble or a "cannot check" is told and counts whether or not anything is known about the account.
3. **Bach decides again after every look:** at its start, when the settings file is saved, after each opening and at `bachctl lock check`. Until a new look is done, the last answer counts. Nothing is decided while the session is locked. Before the first answer Bach locks nothing by itself. That takes a moment after the start, and some seconds when Bach's own lock makes the wallpaper ready for the first time. **A sleep in that time is made up for:** when the machine sleeps while Bach has no answer yet, or after a look that found nothing out, Bach locks as soon as it learns that the password opens its lock. So it does after a sleep right after the login (ADR 0606). A sure no, the last look that finds nothing out, or another lock program that locks meanwhile, ends that.
4. **A look that finds nothing out changes nothing.** Right after a login or a wake-up the computer is busy, and then the guard, `passwd` or Bach's own lock can be too slow. An update can take a file away for a moment. So only two answers count at once: yes, and a sure no, which is an account without a password here or a Bach that can start no programs. After anything else Bach stays with what it decided last and looks again a minute later, at most five times in a row. When the last of these looks finds nothing out either, Bach locks no more. Before the first decision it says at once why it does not lock. After a yes, `bachctl status` says that the password could open the lock when Bach last found that out, and `bachctl lock check` looks for itself. This is one rule for every reason, because each exception would be one more thing that can go wrong.
5. **When Bach does not lock, it says so and why,** in `bachctl status`, `bachctl lock`, `bachctl lock check` and the doctor: "Bach does not lock by itself: this account has no password on this computer; a `lock` block in config.kdl locks all the same". The line `settings for the lock:` of `bachctl status` then has the words `no line`. A Bach from before this change says `none` there, which the new doctor does not know, and it says so, until the next login starts the new Bach.
6. **Other lock programs may still take the lock** while the session is open. Nobody has chosen Bach's lock here, and somebody may run `swaylock` from a key or from `swayidle`. While such a program holds the lock, Bach leaves it alone, as before. With a `lock` block only its program may lock, as before.
7. **`lock none`, without quotes, switches this off,** like `window-manager none` (ADR 0555). Then nothing is asked beforehand, Bach locks nothing, and any lock program may.
8. **Safe mode, the login screen and Bach in a window never lock by themselves.** Safe mode reads no settings, so it cannot know whether the person wrote `lock none`.
9. **A file with a mistake and no kept copy counts as a file without a `lock` line.** So a person whose block was lost to a typing mistake at the first start is still locked.

## Consequences

- An update changes what Bach does for whoever wrote no `lock` line. Bach has not been released yet.
- Who changed `/etc/pam.d/bach-lock` so that it asks for something besides the password is locked too. They set up the lock themselves and have what it asks for.
- A password that is taken away while Bach runs is noticed at the next look, not at once. When something breaks while Bach runs, such as PAM or Bach's own lock, a lock in the next five minutes may refuse every password or show only the padlock, as it would with `lock { }`.
- PAM can still block an account after many wrong tries. The lock then stays shut until that is lifted, as every login of that account.
- On a system where `passwd -S` refuses to answer an ordinary person, Bach does not lock by itself and says that it is not known.
- A Bach from before this change refuses `lock none`.

## In plain words

Bach now locks your screen after 5 minutes without use, also when you never wrote any settings. Before it does that, it makes sure that your password can open the lock again. If it is not sure, for example because you log in through your company, it does not lock and tells you why. You can switch it off with `lock none`, or have it lock in any case with `lock { }`.
