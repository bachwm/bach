# 0760: One command installs Bach on Arch

Status: Accepted. Adds to 0582 and 0586.

## Context

To install Bach on Arch, a person had to enter a fingerprint of 40 characters and edit `/etc/pacman.conf`. At a text console nothing can be pasted, and a clean Arch has only that. It also has no login screen, so the advice to choose Bach there led nowhere.

## Decision

1. **`curl -L https://bachwm.org/install | bash` installs Bach.** The script says what it will change and asks once. It lets `pacman` trust the key, runs `pacman -Syu bach-desktop` with the repository `[bach]`, and adds that repository to `/etc/pacman.conf` once Bach is installed. So a failed attempt leaves the computer's updates as they were. A repository that is there already stays as it is.
2. **The script names the fingerprint of the key.** When the download is another key, or more than that one, it stops before anything is changed. The signatures of packages are checked as before (ADR 0582).
3. **Without a login screen it runs `bachctl login setup gui`**, which explains itself and asks. Where a login screen is turned on, it stays.
4. **The script lies in the repository of the website and nowhere else.** A second copy here could differ from the one that people run.
5. **Only Arch, and EndeavourOS, which uses Arch's own packages.** Others with `pacman`, such as Manjaro, have packages of another age, and Bach's are built for the newest Arch. The rest have no packages of Bach. On all of these the script changes nothing and points to the README.
6. **The steps by hand stay** in `docs/install.md`.

## Consequences

- Whoever controls bachwm.org or its repository can run any command on the computer of a person who installs Bach. Before, they could do so only by showing false instructions.
- A new signing key means a change of the script too. `docs/release.md` says so.
- No test in this repository runs the script.

## In plain words

Installing Bach on Arch is now one line that you can type by hand. A script does the steps that people had to copy before. The price is that people trust our website with their computer, as with every program that installs this way. Who does not want that finds the steps written out.
