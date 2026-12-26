# 0550: The program is called `bach` and says its version

Status: Accepted, partly superseded by 0653 (a running Bach whose status `bachctl` cannot read is called one of another version, without naming it)

## Context

RFC 0054 turns Bach into packages. Two things have to come first. Tools that show the name of the running window manager, such as `fastfetch`, show `bach-core`, the name of the program's file, and people know the thing as Bach. And every crate was `0.0.0`, so no program and no bug report could say which Bach it was.

## Decision

**The name.** The compositor's program is called `bach`. The crate stays `bach-core`: the ADRs and the code speak of it everywhere, and nobody outside sees it. There is no second name for the program. Older ADRs that say `bach-core --tty` mean `bach --tty`; they are not rewritten.

**One version.** All crates take the version of the workspace, `0.1.0` now. A new crate `bach-version`, without any dependency, holds that number and the commit of the build. Each program asks it first: with `--version` as the only argument, the program prints its name and the version on the first line, the commit on the second, and ends. The first line is a stable interface.

**The commit.** The build script of `bach-version` takes it from the variable `BACH_COMMIT`, which a package's recipe sets. A value that is no commit, also an empty one, fails the build: a recipe that could not find its commit must not ship a program that names none. Without the variable a release build asks git, and only when the source is the root of its own repository, so that an archive unpacked inside another repository does not take that one's commit. A build for development names no commit, because otherwise every commit would build all programs anew. A build without a commit says so.

**Who tells it.** `bachctl status`, the log and the black box say the version of the Bach that runs, and the state of `bach-control 1` has it as `bach`, with `version` and `commit`. `bachctl doctor` compares it with its own, names both when they differ, and says to log in again.

## Consequences

- A release build is made anew after each commit, as far as the programs that say their version go.
- The commit is the one that was checked out. Changes on top of it that were not committed are not told. Packages are built from a clean source.
- After this update the Bach that still runs is a `bach-core`, whose answers name itself so. `bachctl` therefore recognises the answers of another version by their other words.
- Scripts and session entries of people that start `bach-core` have to start `bach`.

## In plain words

The program is now called what everyone calls it, `bach`. Each of our programs can say its version and the exact state of the source it was built from. When something goes wrong, a report can say which Bach it was. The setup check notices when the running Bach and the installed one are not the same.
