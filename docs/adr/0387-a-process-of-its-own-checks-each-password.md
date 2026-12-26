# 0387: A process of its own checks each password

Status: Accepted

## Context

RFC 0055 splits the lock in three. The lock program draws and hears the keys. The guard, `bach-guard`, counts tries and tells Bach the result. The checker, which is `bach-guard` started anew for each try, asks PAM whether the password is right. PAM is the system's password service: a set of modules that the administrator picks in a file.

This record is about the checker alone. The guard's own loop and the contract `guarded 1` come after it, so nothing starts the checker yet.

PAM runs other people's code inside the process that asks. Such a module can crash, hang, write to the output, or say yes to everyone when its file is wrong. `attacks.md` has a case for each of these.

Bach has no code that speaks to PAM. PAM is a C library, so any way to it needs `unsafe` code. The ways that were looked at:

1. A crate such as `pam` or `pam-client`. They bring generated code for all of PAM and need its header files to build. `bach-guard` would have to trust far more code than it uses.
2. The system's helper `unix_chkpwd` without PAM. No `unsafe`, but no `pam_faillock`, no company accounts and none of the rules an administrator set.
3. The six functions of PAM that are needed, declared by hand.

## Decision

1. **The new crate `bach-guard` holds the checker. `bach-guard --check SERVICE` serves one try and ends.** It depends on `rustix` alone. The functions of PAM are declared by hand in `src/pam.rs`, with `calloc`, `free` and `getpwuid` of the C library beside them. The program names the library `libpam.so.0` itself, so building needs no header files of PAM.
2. **Two files have `unsafe` code:** `src/pam.rs`, and `src/secret.rs`, which keeps the password. The second needs it for two things: to keep the password's memory from being written to the swap space, and to wipe it in a way the compiler cannot leave out.
3. **It answers on its output:** at most eight lines `says TEXT` with what the modules had to say, each one line of at most 200 letters, then exactly one of
   - `yes`: PAM asked for the password and took it,
   - `no`: PAM refused,
   - `unable TEXT`: this computer cannot check passwords, and why.

   It ends with code 0 after each of them. For whoever starts it, everything but `yes` alone in the last line together with code 0 is a no.
4. **Before PAM can load a module, the checker closes its doors.** It keeps a copy of its output for itself that no program it starts can inherit. Then its input, output and errors go nowhere, so that a module that prints `yes` tells it to nobody. Other programs of the person cannot read its memory and it leaves no memory file after a crash. The kernel kills it when the guard dies. After 35 seconds it kills itself, 5 seconds after the guard should have done it.
5. **The password comes over the input until its end.** Nothing, more than 511 bytes or a zero byte is `unable`, and PAM is not asked. PAM gets the password once, for the first question whose answer is to stay hidden. Any other question ends the try.
6. **The name of the person comes from the user id of the process,** never from outside. The try does not ask PAM whether the account may still log in, as the RFC says. After a yes the checker has PAM renew the person's credentials, and does not care whether that worked.
7. **The service file must do the checking itself,** as the RFC says. The checker looks at the first file of that name in `/etc/pam.d` and `/usr/lib/pam.d`, in PAM's order. It must be a file of root that nobody else can change, at most 64 KiB, with a plain `auth` line that names a module. A line that only includes another file does not count, and neither does one that starts with `-auth`, which PAM passes over when the module is missing. Otherwise the answer is `unable`, and PAM is not asked: with no such line PAM would use its file `other`, which may let everyone in.
8. **A yes for which nobody asked the password is `unable`.** A service file with only `pam_permit` in it is a mistake and not a lock.
9. **`share/pam.d/bach-lock` is the service file we bring.** It asks `pam_faillock` whether the account is closed, then `pam_unix` for the password, without `nullok`, and then tells `pam_faillock` how it went. Only "success" of a module leads on. "Leave me out", "unknown user" and "try again" are a no, and the last line refuses whatever is left.

## Consequences

- A module that crashes, hangs or prints cannot open anything and harms only one try. An update of PAM is taken up with the next try.
- `pam_faillock` does not always count. It keeps its count in a file for each person below `/run/faillock` that only root can make. When nobody has yet typed a wrong password at a text login or for `sudo` since the machine started, there is no such file, and a wrong try at the lock is not written down (seen here with Linux-PAM 1.5.3). Once the file is there, tries at the lock count too, and three wrong ones close the account for 10 minutes, at the lock as well. So the counting and waiting of the guard is what slows guessing at the lock, and `pam_faillock` only adds to it.
- `pam_unix` checks the password through `unix_chkpwd`, which has rights of its own. The guard and the checker must therefore never set the kernel's `no_new_privs`, which takes such rights away. When that helper is missing, PAM says only that the password is wrong. `bachctl lock check` has to look for it.
- Our file names `pam_unix`. Company accounts and `systemd-homed` need another line, which a package or an administrator adds (RFC 0055, Linux distributions).
- A package of `bach-guard` needs PAM installed, which every distribution that Bach supports does.
- Copies that PAM and its modules make of the password are theirs to wipe. PAM does it for its own.
- Tests: PAM itself with test services in a folder of the test: a right and a wrong password through `pam_exec`, a module that lets everyone in, one that is missing, one that talks too much, and our own file with every module replaced by `pam_debug`, in all 625 mixes of five answers, of which only those open in which every needed module says "success" (L.12, L.13); the questions of PAM one by one; service files that are missing, unreadable, empty, too large, of somebody else, open to others, without a check, and with lines that go on in the next one; the password's limits; and with the real program: its answers, that it ends with the one that started it, that others cannot look into it, and that it ends by itself.
- Tried by hand in the container of this work, with a real account, our file in `/etc/pam.d` and nobody's rights but the person's: yes in 0.05 seconds, no after 2, "The account is locked due to 3 failed logins" after three, and `unable` with a module taken away. Not tried: another distribution than Ubuntu.

## In plain words

The first piece of the guard is there: a small program that takes one password, asks your system whether it is right, says yes or no, and ends. It is a separate process for each try, so a crash or a hang in the system's password code can never open the lock and never blocks the next try. It also refuses to work when the system's rules for it are missing or could be changed by others, instead of letting everyone in. Nothing uses it yet. Next comes the part that starts it, counts wrong tries, makes you wait after them and tells Bach to open.
