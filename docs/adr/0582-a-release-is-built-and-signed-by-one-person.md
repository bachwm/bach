# 0582: A release is built and signed on one computer, and tried with a throwaway key first

Status: Accepted. Builds step 9 of RFC 0054, except for the public place. Changes the RFC in one point: the packages are built on the maintainer's own computer, not by CI. Adds to 0552.

## Context

RFC 0054 settled that Bach gets a signed repository for `pacman`, that the maintainer signs on their own computer, and that testers get the same files by hand until there is a public place.

The RFC also said that CI builds the packages when a version gets its tag. The builder starts an empty Arch in a container, and the CI machine's runners are containers themselves that may start none. A release comes once in some weeks, and the maintainer has to sign at their computer anyway.

Bach is under GPL 3. Whoever gets a program from us must be able to get the whole source it was built from. The archive of ADR 0552 has our own code, and names the libraries from crates.io without holding them.

## Decision

**One person does it all on one computer, with four commands.** `docs/release.md` has them in order: build and check, try in the virtual computer, try the signing, sign. This needs docker or podman, and QEMU for the second. It also takes the CI machine out of the list of what has to be trusted: nobody but the maintainer has the packages in their hands before they are signed.

**`release.sh FOLDER KEY` signs only what fits the tag.** It asks the program in the package and both archives of source for their commit. All must be the commit that the tag of this version names, and the packages must have the same build date, which one run of `makepkg` gives to all it makes. Otherwise it signs nothing. It catches a mistake, such as yesterday's build, not an attack.

**What comes out is a folder that is the repository.** It holds the packages, the source, a signature for each, the list for `pacman` with its own signature, and the public key. `pacman` can use this folder from a disk or from any address on the web. The list lies there as a real file. `repo-add` makes a link, which a release page on GitHub cannot hold.

**`cargo xtask source --libraries` makes a second archive with every library from crates.io.** It has 80 MB and is given out beside the packages. The recipe does not use it. So our duty about the source does not hang on another website that keeps every old version.

**The source that is given out leaves out what is only for working on Bach here:** `.claude`, `.github` and `docs/ci`. No program is built from them.

**`try-release.sh FOLDER` does the whole thing with a key that it makes for that and throws away.** Then it plays the person who installs Bach, in an empty Arch, and wants each of these refused: a key nobody trusts, a package with one byte changed, a package without a signature, a list with one byte changed, and a list without a signature. It does the same for files that somebody hands over (P.12).

**Going back one version is a case of the trial in the virtual computer** (P.14). Bach and `bach-wm` of the version before must start on settings files with a line they do not know, name the line, and leave the files as they are.

**The package keeps the name `bach`.** On December 25, 2026 no repository of Arch had a package of that name.

## Consequences

- Without a tag there is no release, and the tag has to be there before the build.
- When the repository of the code becomes public and CI moves to GitHub's machines, CI can build again. Signing stays where it is.
- Someone who holds the public place can serve an old list with its old signature. `pacman` does not notice that, as the RFC says.
- A lost key means that every person adds a new one by hand. So `docs/release.md` starts with the copy for the drawer.

## In plain words

You run four commands on your computer, and get one folder. Everything in it carries your signature. You can hand it to a tester on a stick, or later put it on the web as it is, and `pacman` updates Bach from there.

Before you sign for real, a trial signs with a key of its own, changes files one after the other, and checks that `pacman` refuses each of them.
