# 0701: One script knows what is installed, for the packages and for a build from source

Status: Accepted. Adds to 0552, 0557, 0559 and 0601.

## Context

Bach builds and runs on Ubuntu 26.04, Debian 13 and Fedora 45. Only Arch has packages, and only its recipe knew which file goes where. Somebody on another distribution had to copy that list by hand. Packages for more distributions come after the first release.

Trials in virtual computers found four differences: the PAM files, the account of `greetd`, the place of the program that asks for an administrator's password, and that Debian and Ubuntu start `waybar` and `mako` for every graphical session, so that two bars showed.

## Decision

**`packaging/install.sh` holds the only list.** `--into FOLDER SYSTEM PART...` puts the files of one or more parts into a folder. The recipe for Arch calls it for each of its three packages, and later recipes do the same. Without words the script builds Bach, collects all three parts in a new folder and copies them to `/`. It builds as the person and uses `sudo` only to copy.

**It installs into `/usr`, not `/usr/local`.** Bach's programs, its settings and the login screens look in fixed places there. A second place would need a setting in each of them.

**It writes down what it installed**, in `/usr/share/bach/from-source`. It overwrites no file that is not in this list, and names the ones in its way. While files are copied the list has the old and the new ones, so that a run that broke off can be repeated. The next run removes what is no longer in the list, and `--remove` removes all of it. `--remove` first asks the installed `bachctl may-go`, as `pacman` does: nothing goes while Bach runs or is the login of the computer. Where that program is missing, a run broke off, and the script wants to be run once more before it removes.

**A system is known by its PAM files:** `common-auth` means Debian and Ubuntu, `postlogin` means Fedora. On any other the script installs nothing. Where there is `pacman`, it refuses, because files it does not know are in the way of the packages.

**`bachctl login setup` knows Fedora** by the same sign, with a PAM file of its own and the account `greetd`. The file has the order of the other two for checking a password. Its session lines are those of Fedora's own `greetd`, because SELinux needs them.

**On Debian and Ubuntu `waybar.service` and `mako.service` do not start in Bach.** One condition in a drop-in looks at `XDG_CURRENT_DESKTOP`. Other sessions keep both.

**The script installs no packages of the distribution.** `docs/install.md` has one command for each. Names of packages change with each release, and a script that calls `apt` or `dnf` with `sudo` would have to be right about all of them.

## Consequences

- A new file of Bach is added in one place. The checks of the Arch packages still compare what they hold with their own lists, so a mistake in the script shows there.
- CI does not try the script on the other distributions. It was tried by hand.
- Left out: NixOS, whose passwords and paths need a module; Ubuntu 24.04, whose portal and bar are too old; and `foot`'s server, which Debian and Ubuntu start too, but which shows nothing.

## In plain words

On Ubuntu, Debian and Fedora you install some packages with one command and run one script. "Bach" is then in the list at your login screen. The same script can take it all away again.
