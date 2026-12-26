# 0001: Record decisions as ADRs

Status: Accepted

## Context

The roadmap asks for six RFCs before any code. The project needs to experiment and iterate quickly, and review time is the bottleneck, but architectural decisions must still not hide inside implementation PRs.

## Decision

Decisions are recorded as short ADRs in `docs/adr/`, added in the same PR as the change they govern. Throwaway spikes may run without an ADR on `spike/<topic>` branches and are never merged. A full RFC is written only when a subsystem is too large for an ADR.

## Consequences

- Code and decisions move together, one small PR at a time.
- The roadmap's RFC index stays as a list of topics, not a gate.
- `CLAUDE.md` carries the rule for agents.

## In plain words

We write down each decision in a page or less, right next to the code it shapes, instead of writing big design documents first.
