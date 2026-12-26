# 0004: Crate layout and dependency boundaries

Status: Accepted

## Context

ADR 0002 depends on `bach-model` never depending on Smithay or hardware. A rule nobody checks erodes. The roadmap also warns against a crate per manager.

## Decision

Start with three crates: `bach-core` (binary and Smithay adapter), `bach-model` (pure model and backend contract) and `bach-test` (fake backend and harness), plus `xtask` for tooling. Split further only when the split gives real isolation.

`architecture/dependencies.toml` lists the direct dependencies each crate may have. `cargo xtask check-deps` fails on any unlisted crate or dependency and runs in CI. A dependency on one of our own crates must resolve to that crate in this workspace, not to a same-named package elsewhere. Fixture workspaces prove the check rejects both cases: `bach-model` depending on `smithay`, and `bach-core` depending on an outside `bach-model`.

## Consequences

- Adding a dependency is a visible, reviewed change to one file.
- Only direct dependencies are listed; what they pull in is covered by `cargo deny`.

## In plain words

We keep a short list of who may depend on what, and CI refuses any change that breaks it, so the testable core stays free of hardware code.
