# 0184: A pull request of documents alone runs no checks

Status: Accepted

## Context

Every pull request runs the quick gate, WLCS and the VM test, also one that only changes an ADR, a plan or a guide. A pull request of documents alone needs no CI. Two things stand in the way of simply leaving such pull requests out of the workflow:

- Some documents are read by tests. `docs/interfaces.md` is compared with what Bach offers (ADR 0400), and `docs/hardware/setup.md` and `docs/ci/runners.md` with the hardware scripts (ADR 0036). A change to one of them can break the quick gate.
- A pull request whose checks never start shows nothing. The threads that merge "when CI is green" need a result to read.

## Decision

- **A first job, "What changed", decides whether a pull request is documents alone.** `.github/ci-scope.sh BASE HEAD` lists the files the pull request changes. It is documents alone when every file ends in `.md`, none lies under `.claude/` (the agent guard's tests read the agents' files), and none is listed in `.github/documents-read-by-tests`. Anything else, an empty change, and every push to `main` or run by hand count as code.
- **The quick gate, WLCS and the VM test run only for code.** For documents alone they are skipped.
- **A last job, "CI result", always runs** and passes only when each of the three passed for code, or was skipped for documents alone (`.github/ci-result.sh`). It fails when "What changed" failed or gave no clear answer, and "What changed" fails when it cannot read the changes or the list. It is the one result to read.
- **A test keeps the list honest.** `xtask/tests/ci_scope.rs` finds every `.md` file under `docs/` that a quoted name in the Rust sources of `crates/` and `xtask/` points to, directly or through `include_str!`, and fails when one is not in the list.

## Consequences

- A pull request of documents alone takes two short jobs of a few seconds each on the `bach-local` runners, and no VM runner.
- Every other pull request waits a few seconds longer before its checks start, for "What changed".
- A test that reads a document in another way, such as a path built from parts, is not found by the test. Its document must be added to the list by hand.
- The planted bugs are not touched: they run on no pull request (ADR 0180).

## In plain words

A pull request that only changes documents no longer runs the tests: there is no code in it to test. A short first step looks at the changed files and decides. A few documents are checked by the tests themselves, such as the list of Bach's interfaces, so a change to one of those still runs everything. A last step always reports one clear "passed" or "failed", so it is easy to see when a pull request is ready.
