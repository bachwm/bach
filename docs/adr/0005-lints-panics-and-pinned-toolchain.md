# 0005: Lints, panics and a pinned toolchain

Status: Accepted

## Context

A compositor must not crash on bad input from hardware or clients, and builds must not change underneath us (roadmap AD-15).

## Decision

- Workspace lints deny `unsafe_code`, and Clippy denies `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!` and slice indexing outside tests.
- Release builds abort on panic: unwinding through half-updated hardware state is worse than a clean exit.
- The Rust toolchain is pinned in `rust-toolchain.toml` and `Cargo.lock` is committed. Both are bumped deliberately, in their own PRs.
- `cargo deny` checks licences, advisories and dependency sources.

## Consequences

- Errors are handled as values; code that genuinely cannot fail must show why without `unwrap`.
- Smithay will be pinned to a git revision when it is added, through the same deliberate-bump rule.

## In plain words

The compiler refuses the usual shortcuts that crash a program, and every build uses exactly the same compiler and library versions until we choose to update them.
