# 0650: Each fact has one place

Status: Accepted

## Context

`CLAUDE.md` is loaded into every session of every thread. It had grown to 23,600 words, because each new feature was described there as well as in its ADR, in `docs/interfaces.md` and in the template of its setting. One line described `bach-core` in nearly 7,000 words. 228 of the 256 commits since December 20 changed the file, so two open ones nearly always collided there, and whoever merged second merged again and waited for a full run of CI. Rules stood in the middle of descriptions, where nobody finds them. RFC 0058 has the measurements.

## Decision

1. **`CLAUDE.md` is a map, the rules and the commands, and stays under 2,500 words.** It says in one to three sentences what each crate is for. It changes when a crate comes, goes or gets another purpose, when a rule changes, or when a command does.
2. **A feature is described once.** What a setting does stands in its template, what another program can rely on in `docs/interfaces.md`, and why it is so in the ADR. The table at the top of `CLAUDE.md` names the place of each kind of fact.
3. **What the VM test tries stands in `docs/ci/vm-test.md`,** one line for each thing it wants, so that two changes to it seldom touch the same line.
4. **Why a library is copied, and when the copy can go, stands in `vendor/README.md`.**
5. **A rule stands in the rules,** never inside a description.

## Considered

- **A test that fails above 2,500 words.** It would stop a pull request for a number, and a pull request of documents runs no tests (ADR 0184). A review sees a long paragraph as well.
- **A `CLAUDE.md` in each crate.** It is read only by who works there, but it invites the same growth in more places, and the ADRs already say it.
- **Moving the description of `bach-core` into a document of its own.** Each clause of it named the ADR it came from and repeated it. A second copy goes out of date without anybody noticing.

## Consequences

- An ordinary pull request no longer changes `CLAUDE.md`.
- Which file does what is found by its name, by `git grep`, or through the ADRs that `git log` names for a file. The long list of files is gone.
- The guide for trying Bach by hand is cut in a pull request of its own.

## In plain words

Every Claude session reads one file first, and that file had become as long as a small book, because every feature was described in it again. It is now a few pages: what the parts are, the rules, and the commands. Everything else is written in one place only, and the file says where.
