# 0003: Coalesced reconciliation on one event loop

Status: Accepted

## Context

Hardware notifications can arrive duplicated, late, out of order or not at all. Treating each one as an exact description of a change is how stale state builds up.

## Decision

The compositor runs one primary event loop. A hardware notification only marks the observed state as possibly out of date. Once per loop iteration, a single reconciliation pass rescans what it needs, compares desired and observed state, and issues commands. Reconfigurations never overlap.

Notifications are not the only trigger. A periodic timer on the same loop marks the hardware state as out of date at a bounded interval, whatever the compositor is doing, including with zero outputs and no clients. It feeds the same coalesced pass, so a timer tick and a notification in the same iteration cost one pass. The interval is decided in M2; the timer reads time through the injectable clock, so tests control it.

## Consequences

- Duplicate and burst notifications cost one pass, not one reaction each.
- A lost notification is repaired by the next periodic rescan at the latest, even when the compositor is otherwise idle.
- M2 must include a deterministic test: with zero outputs and no clients, a connect notification is dropped, and advancing the clock by one interval brings the output up.
- No locks between subsystems in the core; long work must not block the loop.

## In plain words

When the hardware says "something changed", we don't trust the details. We look again at what is really connected and fix things up in one calm pass. We also look again every so often on our own, so a message the hardware never sent cannot leave us stuck.
