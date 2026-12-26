# 0451: Bach asks its guard beforehand whether it can check a password

Status: Accepted; adds to 0387, 0389, 0392 and 0450

## Context

A lock that works in every other way is useless when the computer cannot check the password. That happens when the file is missing that tells PAM, the system's password service, how Bach checks a password; when somebody changed it; when an update took a module away that it names; or when PAM's own helper `unix_chkpwd` is gone. The person finds out when they come back and type the right password. KDE had exactly this after an update had removed two modules: [bug 495451](https://bugs.kde.org/show_bug.cgi?id=495451), where the screen was empty after a sleep.

Bach already asks the lock program and its own lock beforehand whether they would work (ADR 0392, 0450). It asks neither the guard, which has the password checked, nor PAM. ADR 0450 left that for later: without the service file Bach's own lock comes, says that this computer cannot check passwords, and does not open.

Nobody may be asked for a password while the session is open. So whatever looks has to do it without one, and cannot know whether a password would be right.

## Decision

1. **`bach-guard --look` says whether this computer can check a password.** It is the same program as the guard and its checker, started by Bach's starter from the same sealed copy (ADR 0389), with a message of its own, so that nobody can give it other arguments. It gets one line to Bach as its input, and nothing secret. It closes the same doors as the checker before PAM can load a module, and kills itself after the same 35 seconds.
2. **It looks at what the checker needs, in the same order and with the same code:**
   - The service file does the checking itself, by the rules of ADR 0387.
   - PAM takes the service. When it does not, that is what the checker would hear too.
   - PAM has loaded each module that the file names for a password. PAM says nothing when a module is missing, and each password is then wrong. So the look reads from the kernel which files are loaded in its own process. A module with a whole path counts only when that very file is loaded. One with a bare name counts when a file of that name is loaded from any folder, because PAM looks in more than one on some systems, and so does a path with `$ISA`, which PAM fills in by itself. A line that begins with `optional` may fail and is left out, and so is a module that only an included file names: the service file does the checking itself.
   - Where the person is not root, `pam_unix` checks a password through a helper with rights of its own, `unix_chkpwd`. Without it, PAM says only that the password is wrong. When one of those modules is `pam_unix`, the look takes the helper's path out of it, because distributions keep it in different places, and asks the kernel whether it may be started.
3. **It answers with the words of `guarded 1`, and one more:** `unable TEXT` when no password can be checked, or `ready`, after at most 8 lines `trouble TEXT`. A missing module or helper is a trouble and not `unable`. Somebody who writes a service file of their own can have a line that may fail in a way that this look does not understand, and a lock that would work must not be called one that does not.
4. **Bach asks the guard first, whenever it asks somebody (ADR 0392), wherever the guard is needed:** for Bach's own lock, for a program that speaks `guarded 1`, and for a `plain` program with `fallback yes`, for which Bach's own lock may stand in. It has 10 seconds from its start. A lock never waits for it.
5. **A guard that cannot check a password counts like one that cannot start.** Bach's own lock then stands in for nobody, since it could not open either, and the program of the settings gets all the restarts. `lock { }` still brings Bach's own lock, which tells the person what is wrong. What the look found holds until the next look or the next opening. A guard that starts at a lock says nothing about whether it can check a password, so that does not take the finding away.
6. **`bachctl status` has a line of its own for the guard,** open or locked: `lock: degraded: Bach's password guard ` and then why it could not start, cannot check a password or did not answer, or what troubles it. Until now the end of the first line said only that it could not start. A `plain` program does not need the guard. There the line says that Bach's own lock could not stand in, because it needs the guard, until Bach's own lock comes in its place: then the guard has its own line again. The log and the black box say when the guard is asked and whether it can check a password, and only the log says why not.
7. **`bachctl doctor` calls such a line a problem.** It says to repair that and to run `bachctl config reload`, after which Bach asks again.

## Consequences

- Bach hears at its start that the file for PAM is missing, and `bachctl status` says so before the first lock. Until now only the first lock showed it.
- A file or module that goes later is noticed at the next look: after the next opening, when the `lock` block changes, or with `bachctl config reload` when somebody did not fit or told a trouble. Until now a trouble was no reason to ask again (ADR 0392), so one that was repaired stayed in the status until the next opening. The step after this one, `bachctl lock check`, asks at any time.
- The look cannot say that a password would be right. An account that is locked, has no password or is kept somewhere else can still not open. The step after the next looks at the account. Nor does the look see that a service file lets everyone in without a password, which the checker refuses (ADR 0387): that shows only when PAM is asked.
- PAM loads the modules into a process that has no password and that ends right after. A module that crashes, hangs or prints while it is loaded harms only that look, and the status says that the guard closed its line or did not answer.
- After each opening one more process runs for a few hundredths of a second.
- Tests: the look with PAM itself and service files in a folder of the test: our own file, a module that is not there, one under another name, a whole path that is there or is not while another line loads a file of that name, and one with `$ISA`; the helper only where `pam_unix` checks the password, and its path in modules made for the test and in the real one; more troubles than 8 and longer ones (`look.rs`); the real program, which says on its line alone that there is no service file, and ends when nobody reads (`tests/look.rs`); the starter with the flag `--look` and a guard that is missing (`tests/guard.rs` of `bach-core`); in Bach the order, each answer with its words in the status, ten seconds of silence, a start that fails, a busy starter, a lock in the middle, the opening, saved settings after a misfit and after a trouble, and the words for a `plain` program, before Bach's own lock comes in its place and after (`wayland/preparing.rs`); in the rules three tests and the random one, which now also has looks. The VM test takes the service file away while the session is open and saves the settings: the status must say why no password can be checked, and must say nothing more of it once the file is back and the settings are saved again. The run without `bach-guard` must say so before the first lock and again after the opening.

## In plain words

Bach's lock can look perfect and still never let you in: when the small file is missing that tells your system how to check a password for it, or when an update removed a part that this file needs. Until now you found that out while you stood in front of the locked screen.

Now Bach looks at this in advance, while you are working. It does not ask for your password. It only makes sure that everything is there that a check needs. When something is missing, `bachctl status` and `bachctl doctor` tell you what it is, and you can repair it while the session is still open.
