# 0552: One archive of the source, and a recipe for Arch

Status: Accepted. Builds the first part of step 3 of RFC 0054.

## Context

Bach was installed by a script that builds it in its source folder and puts links into the home folder. RFC 0054 wants a package, for Arch first, and other distributions later. A package needs a source that is whole: Bach takes `xwayland-satellite` from another repository and changes it, and its programs have more than 230 libraries of others built in, whose licences ask for their texts to go along.

## Decision

**`cargo xtask source FOLDER` makes one archive for every recipe.** It holds the last commit, and three things that a recipe cannot make up:

- the number of that commit, in the file `commit`. The recipe hands it over as `BACH_COMMIT` (ADR 0550);
- the source of `xwayland-satellite` at its pinned commit with Bach's fixes in it (ADR 0257);
- the licence texts of all that is built in, in the folder `licences`.

Two archives of one commit are the same, byte for byte, as long as the tools are.

**The licences are collected, and a missing one is an error.** The list of libraries comes from cargo, for the programs that are packaged and for `xwayland-satellite`. Each library's own files are taken; the same text is written once, with the names of all that brought it. Eight libraries bring no text. For those, `packaging/licences` keeps the text from their repository, or the standard one where that has none either. A text there that nothing needs any more is an error too. An ordinary test does this for Bach's own programs, so a new library without a text shows in the pull request that brings it. Rust's own library has a page of its own.

**Logos that are not settled stay out of the archive:** `fedora`, `vue`, `webpack`, and those that Simple Icons gave up (ADR 0540). The page with the licences of the others is installed.

**The recipe is `packaging/arch/PKGBUILD`.** It makes the package `bach`, with everything but `bach-login`, and next to it `bach-debug`.

- It builds with the Rust version of `rust-toolchain.toml`, through `rustup`, and not with Arch's own. That is the compiler all tests run with.
- All programs are built in one go, as the tests and `hands-on.sh` do it. So our Wayland clients load `libwayland-client`, which cargo switches on for all when one asks for it.
- Paths of the machine that builds are replaced by `/usr/src/debug/bach`.
- Libraries whose packages name the form they have, such as `libinput.so`, are named with it. `mesa`, `libxcb` and `xcb-util-cursor` name none; for those only the hook of the next part can stop an update.
- `pacman` keeps an administrator's changes to the two files under `/etc`.

**The session entry `bach.desktop`** runs `bach --tty`. It lies in `share/wayland-sessions`, and login screens show it as "Bach".

**`packaging/arch/try.sh FOLDER` builds and checks the package,** in one empty Arch, and installs and removes it in another, with docker or podman. It fails when

- `namcap` finds an error, a licence is missing, or a path of the building machine is left;
- the packages that are declared and those whose libraries the programs name are not the same;
- installing changes a file that was there, or brings anything else than `packaging/arch/bach.files`, the icons and the templates;
- a program does not answer `--version` with the package's version;
- anything is left after removing, or gone with it.

These are P.01 to P.04 and P.11 of the RFC. It is run by hand for now. It takes about 10 minutes and downloads a lot, so it is no part of the checks of a pull request.

**`bachctl doctor` advises to install the package again** when something of Bach's own is missing and Bach comes from the package. That is so when it runs from `/usr/bin` and `/usr/share/bach/templates` is there. Otherwise it names the file in the source folder, as before.

## Consequences

- The archive does not hold the libraries from crates.io. The build fetches them, and `Cargo.lock` pins them. Whether an archive for others has to hold them is settled with the step that gives packages out.
- The archive is not signed, and the recipe does not compare its sum: both come from the same place at the same moment. Signing is a later step as well.
- A new program of Bach's has to be added to the recipe and to `bach.files`, and its crate to `PROGRAMS` in `xtask/src/source.rs`.
- The package has not been tried on a real computer. That is step 4, after the hook.

## In plain words

Bach can now be made into a package for Arch, and a script proves that it installs cleanly and leaves nothing behind when it is removed. Everything others wrote and we build in is listed with its licence, and the build stops if one is missing.
