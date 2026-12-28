# 0586: A release stands on GitHub's release page, and the changelog is its text

Status: Accepted. Completes step 9 of RFC 0054 and adds to 0582.

## Context

Bach's packages can be built, tried and signed (ADR 0582). To open Bach to everybody, three things were missing: where `pacman` fetches the files, where a person reads what is new, and a rule for the number of the next version. RFC 0054 names GitHub's release pages as the place and says what the numbers mean, but not the address that people enter.

Whoever develops Bach also updates their own computer often, from commits between two versions.

## Decision

**The place is the repository `bach` of the organization `bachwm`.** A name of its own keeps the address right when others join.

**One address for every version.** People enter `https://github.com/bachwm/bach/releases/latest/download`. GitHub sends it on to the newest release, so nothing has to be changed for a new version. Each release holds the whole repository of `pacman`: the packages, the list and the signatures.

**A release starts as a draft.** `gh release create --draft` uploads everything, and the maintainer presses Publish. The address moves on to the new release only then, with all files there. This replaces the rule of RFC 0054 that packages go up before the list. A version is never marked as a pre-release, because the address would pass it by. That it is a public alpha is said by the number, `0.`.

**`CHANGELOG.md` is written along the way.** A pull request that people who use Bach notice adds one line to it. `release.sh` takes the part of the version from the commit of the tag and leaves it as `notes.md`, the text of the release page. Without such a part it signs nothing, and a test wants one for the version in `Cargo.toml`. No tool makes the changelog from the titles of pull requests, since those are for us.

**An own build has the date as its build number.** `packaging/arch/update.sh` builds the commit that is checked out as `0.1.0-202612261230` and installs those of our packages that are there already. For `pacman` it is newer than `0.1.0-1` and older than any later version.

## Consequences

- None of this works for others until `bachwm/bach` is public. It opens once it is ready to be seen.
- A person whose list is from the version before gets "not found" when they install without `-y`. `sudo pacman -Syu` puts it right.
- Someone who updates from a commit after `0.1.0` gets no `0.1.0-1`, and has it all already.
- A pull request can forget its line. No check asks for one, because only a person can tell whether others notice a change.

## In plain words

People enter one address, once. For a new version you upload everything as a draft, look at it and press Publish, and from then on their normal system update brings it.

What is new stands in one file, written as we go. The same text becomes the page of the release. For your own computer there is one command that builds the newest state and installs it.
