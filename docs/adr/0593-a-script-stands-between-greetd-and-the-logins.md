# 0593: A script stands between greetd and the two logins

Status: Accepted; since 0602 a program of its own waits for the Enter of point 2

## Context

The drawn login has its guard ([ADR 0591](0591-the-guard-of-the-drawn-login-speaks-login-1.md)) and its program ([ADR 0592](0592-bach-login-is-the-lock-screen-with-a-name-and-buttons.md)), and there is a text login ([ADR 0590](0590-the-text-login-is-the-guard-with-a-front-of-text.md)). Something has to choose between the drawn one and the text one. It cannot be Bach, since it is needed most when Bach does not run. It cannot be greetd either: greetd ends when its login program ends without a session, systemd starts it again at most five times in 30 seconds, and after that there is no login at all.

RFC 0055 therefore asks for a small script that stays until somebody has logged in. It leaves open how the script knows that Bach gave up, who puts the console back into text mode, and what the PAM service of the login says on each distribution.

## Decision

1. **`bach-login-start` is a script for `sh`** and is installed beside `bach-core` and `bach-guard`. It runs the two from its own folder, so nothing in `PATH` can take their place. It uses nothing but `sh`, `stty`, `sleep` and `logger`, and it works without `logger`.
2. **It does what the RFC lists.** It runs `bach-core --login`, three times when that fails. Then it runs `bach-guard --login --text`, five times with pauses of 1, 2, 4 and 8 seconds. Then it writes that the login does not work, and waits for Enter. Enter begins again with Bach. When one of the two ends with 0, somebody has logged in, and the script ends with 0.
3. **Bach says with the exit code 10 that it gave up.** That is a failure that another try cannot repair, such as five failed login programs. The text login then comes at once. Any other failure, also a crash, counts as one of the three.
4. **The text login itself puts the console into text mode,** not the script. A shell has no way to ask for that but `kbd_mode` and `setfont`, which are not installed everywhere. A Bach that was killed can leave the console in a state in which it draws no letters and passes no keys. So `bach-guard --login --text` asks the kernel for keys as letters and for a console that shows text, before it does anything else that could fail. The lines of the script that come after a failed text login can then be read, and Enter is heard. Where the terminal is no console of the machine, it goes on without that.
5. **That is one more file with `unsafe` code,** `crates/bach-guard/src/login/letters.rs`. The two requests are numbers that go to the kernel by value: no memory is shared with it. The kernel refuses them for anything that is no console.
6. **Nobody at the keyboard can end the script.** From its first line on it ignores Ctrl+C, Ctrl+\ and Ctrl+Z, for itself and for what it starts, and the console shows no key while it runs. When greetd or the system tells the script to end, it passes that on to the login that runs, starts nothing after it, waits for it, and ends it by force when it is told a fourth time.
7. **The logins get the console and nothing else that is open.** The script writes each failure into the system's log, with the name of the program and its exit code and no name of a person. No login waits for that. While the log takes nothing, the one note that hangs is kept and later ones are left out, and it is ended with the script.
8. **There is one PAM service for each family of distributions,** `share/pam.d/arch/bach-login` and `share/pam.d/debian/bach-login`. A password is checked with the same lines as at the lock, so wrong ones at the login and at the lock count together. The lock asks PAM only once a password is there. The login asks first, so a question can be given up: with Esc, after 2 minutes, or because the login program ended. That is no wrong password, and the lines of the login end there (`authtok_err=die`), before `pam_faillock` counts one. Before that comes `pam_nologin`, which lets nobody but root in while the system goes down. The rest, the account and the session, is the system's own: `system-local-login` on Arch, and the `common-` files on Debian and Ubuntu with what their own `login` adds. The keyrings of GNOME and KDE open with the password when they are installed.
9. **greetd's settings are not in this step.** The console and the user differ between distributions (`greeter` on Arch, `_greetd` on Debian), and somebody's settings are there already. They come with `bachctl login check` and `undo`, which know what is there and can put it back.

## Consequences

- `bach-core --login` does not exist yet. Until then the script finds a Bach that fails, and the text login comes after about 2 seconds.
- Fedora, openSUSE, NixOS and Alpine need a PAM service of their own. Packages for them can bring it.
- A text login that somebody leaves waiting does not count as a failure. It asks for the name again by itself.
- After five failed text logins the script waits without a limit. A computer without a keyboard then has no login until it is started anew. It is still reachable in the ways that do not need this login.
- No new dependency. For tests only, `xtask` uses the false terminals of `rustix`.
- Tests: `xtask/tests/login_start.rs` runs the script on a false terminal, with `sh` and with `bash`, over stand-ins for the two programs: what follows what, the pauses, that no key ends it, that a word to end reaches the login that runs, the force at the fourth time, a word to end between two logins, a key pressed right at the start, a log that takes nothing, what each login is handed, and that both PAM services check a password as the lock's does. By hand, with the real greetd 0.9 in a container: a missing Bach, then the text login, a wrong and a right password, a shell, and the login again afterwards. That a console comes back from a killed Bach is not tried yet; it comes with the run in the VM (L.19 of the RFC).

## In plain words

When the computer starts, somebody has to decide which login you see. That is now a very small script. It starts Bach's drawn login. If that breaks three times, you get the plain text login instead. If that breaks too, a line on the screen tells you what to do, and pressing Enter tries everything again.

For example, after a bad update Bach may not start at all. You then see a black screen for about two seconds, and after that a line that says that the login screen does not work and another that asks for your name. You can log in and repair things.

Nothing of this is switched on by itself. Your present login stays until you switch over.
