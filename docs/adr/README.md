# Architecture decision records

An ADR records one decision: the situation, what was decided, and what follows from it. Larger designs get an RFC (`docs/rfc`).

- One file per decision: `NNNN-short-title.md`, numbered in order.
- An ADR is added in the same PR as the change it governs.
- An ADR is written with `Status: Accepted`. While its PR is open the PR itself is the proposal; merging it is the acceptance. So every ADR on `main` is accepted unless it says `Superseded by NNNN`.
- An ADR states technical reasons. It does not say who asked for what.
- An accepted ADR is not rewritten. A new ADR supersedes it, and the old one's status says `Superseded by NNNN`.
- 0016, 0031, 0033 to 0036, 0620 and 0621 are not here. They described the machines on which Bach was tested and reviewed before this repository was public, and nothing of them is in use.

## Template

```markdown
# NNNN: Title

Status: Accepted

## Context

## Decision

## Consequences

## In plain words
```
