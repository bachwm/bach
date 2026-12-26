# 0601: One command sets our login up

Status: Accepted; what the command says when a step fails is in 0602

## Context

Our login is built, but using it means to write greetd's settings by hand and to switch services. [RFC 0054](../rfc/0054-packaging-and-release/rfc.md) wants one command for it.

A first form of that command also had a way back, worked out the whole next start beforehand, and tried to understand logins that somebody had set up in unusual ways. It grew to 3,900 lines, and each review found one more arrangement that it did not understand. That was too much: this is a simple setup, and what a computer had before does not matter as long as it is no danger.

## Decision

1. **`sudo bachctl login setup gui|tui`** is the whole command. `gui` is the drawn login, `tui` the text login alone. There is no `undo` and no option.
2. **It looks at what it needs:** greetd is installed, its account exists, and our programs are there. Installed from a package, the script `bach-login-start` and the PAM file `bach-login` are there too, and it uses all of them where they lie.
3. **It refuses when somebody other than root could change one of our files,** its folder or greetd's settings. greetd starts them at every start of the computer and passwords go through them, so such a person could put a false login there. It also refuses programs that greetd's own account could not run. So greetd never starts anything from a home folder.
4. **Out of a build it installs the login itself.** When `bach-login-start` is not beside `bachctl`, this is a build. It then copies the login's programs to `/usr/local/lib/bach`, the script and the PAM file for Arch or Debian, which `bachctl` has built in, also to their places. A build may belong to root or to the person who called `sudo`, and is refused when anybody else can change it, a group too. A person who builds Bach runs the command again after each build that they want to log in with. The folder `/var/lib/bach-login`, where the login keeps who logged in last, is made in both cases when it is missing.
5. **It says what it will do and warns, asks, and only then acts.** The warning says three things: from the next start on a person logs in with their password and cannot without it, there is no undo, and unusual arrangements such as two logins at once are not looked for.
6. **After the yes it tries the password once,** with `bach-guard --try` ([ADR 0600](0600-the-guard-tries-a-login-before-it-is-used.md)), for the person who called `sudo`. Out of a build it tries the new guard with the new PAM file. Both lie under names of their own until then (`bach-guard.new`, `bach-login.new`) and take the places of the old ones only after a yes. So when our login would not let them in, nothing changes, also when an older build of ours is the login already. For root without `sudo` that step is not there.
7. **Then it changes the login.** It copies greetd's settings to `config.toml.before-bach` unless they are ours already, writes new ones with the console that the greetd of this system uses (1 on Arch, 7 on Debian), and has `systemctl` do the rest: `enable --force greetd.service`, then `disable` for the service that was `display-manager.service`, and `set-default graphical.target` when the computer stops at text. greetd is turned on before the old login is turned off, so there is a login at every moment.
8. **It does not look for logins that were started in any other way.** When one is left, two can come up at the next start, and the person turns that one off.

## Consequences

- To go back, a person turns another login on, for example with `sudo systemctl enable --force sddm`.
- Changes that somebody made to `/etc/pam.d/bach-login` are lost when the command runs out of a build.
- greetd before 0.10, as in Debian 12 and Ubuntu 24.04, does not know the setting for a PAM service. It checks the password by its own rules, `/etc/pam.d/greetd`, so the try says less there.
- The build brings the login alone, not a session to log in to. When the computer has none, the drawn login has nothing to offer and the text login comes.
- A login by itself in greetd's old settings ends, because the settings are written whole. So do lines that somebody added to ours, at the next `setup`.
- When a step fails, the command says which one and stops. Running it again does all steps again.
- The session that runs is not touched. The change shows at the next start.
- `bachctl login check`, which RFC 0055 had planned, is not built. Points 2, 3 and 6 take its place.
- Tests run the real `systemctl --root` on a folder that looks like a computer.

## In plain words

`sudo bachctl login setup gui` makes Bach's login screen the one you see when you start your computer. It first says what it will do, for example "write greetd's settings, turn on greetd, turn off SDDM", and what to be aware of, and asks. After your yes it tries your password once, so that you are not locked out later, and then does it. You see it at the next start. `tui` gives you the plain text login instead.

If you built Bach yourself, you run it from there, `sudo target/release/bachctl login setup gui`, and it also puts the login's programs where only the administrator can change them. After a new build you run it again.

It does not care which login you had before. If you want that one again, you turn it on as you would without Bach.
