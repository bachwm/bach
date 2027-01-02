# 0742: The Print key starts `bach-shot`, which has a package of its own

Status: Accepted. Supersedes rule 10 of 0630. Adds to 0582 and 0701.

## Context

Bach has its own screenshot tool, `bach-screenshot` (ADR 0630). A copy of it that also runs on Hyprland, sway and niri became [`bach-shot`](https://github.com/bachwm/bach-shot), a program with its own repository. Since it takes its windows from `bach-kit` (ADR 0740) and its colours from `colours.json` (ADR 0741), both look and work the same. Each change had to be made in both.

`bach-shot` needs nothing of Bach that `docs/interfaces.md` does not list. So it can be to Bach what any other screenshot tool is, and the other tool can go. First the people who use Bach have to get it. There were two ways:

- **Inside the package `bach`,** built from a fixed commit, as `xwayland-satellite` is. Then a repair of it waits for the next Bach, and somebody on Hyprland who wants the tool gets a compositor too.
- **As a package of its own,** with its own version.

## Decision

1. **`bach-shot` has a package of its own, and `bach-desktop` needs it.** `bach` alone only suggests it, as it suggests a terminal. Whoever uses another desktop installs `bach-shot` from the same repository and nothing of Bach besides.
2. **Its recipe lies in its own repository.** `packaging/arch/bach-shot.sh` fetches the tag and runs the recipe there, so nothing about the package is written down twice.
3. **The package lies beside Bach's, in the same signed list.** `pacman` looks only into the newest release of Bach. A release of its own would need a second list and a second entry in each person's `pacman.conf`.
4. **`packaging/arch/bach-shot.version` names the version that belongs to this Bach.** `try.sh`, `update.sh` and `install.sh` read it. `bach-desktop` asks for no version, so a newer `bach-shot` can come without a new Bach. `docs/release.md` says how.
5. **On Ubuntu, Debian and Fedora `install.sh` builds it with cargo** from the same tag and installs it with the rest.
6. **Its source is given out with the package,** as one archive that holds its libraries too, for the reason that ADR 0582 gives for Bach's.
7. **`try.sh` tries it like the others:** what it needs, what it holds, and that nothing is left when it goes. The trial in the virtual computer presses Print and wants a file.

## Consequences

- Whoever signs a release signs one package and one archive more. Building a release takes about three minutes longer.
- A release of Bach needs a tag in another repository. Without it `try.sh` stops.
- `update.sh` builds `bach-shot` only when the one that is installed is older than the named one.
- The part `screenshot` of `always-dark` and `always-light` in `theme.kdl` does not reach `bach-shot`. It takes the shade of the part `apps`, as every program that is not Bach's own.
- `bach-screenshot` is still built and installed for now, because `bach-tablet` is made of the same parts. It goes in the next step.

## In plain words

The Print key now starts `bach-shot`. It is the screenshot tool you know, as a program of its own that also works on other desktops. It comes with Bach's desktop by itself, and can get repairs without waiting for a new Bach.
