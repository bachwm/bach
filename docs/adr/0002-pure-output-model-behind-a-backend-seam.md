# 0002: A pure output model behind a backend seam

Status: Accepted

## Context

Hotplug bugs come from lifecycle logic meeting unreliable hardware events. That logic must be testable at scale without hardware, and the simulated backend must exercise production code, not a copy of it (roadmap AD-10, AD-11).

## Decision

The output lifecycle lives in `bach-model` as a pure state machine. Its inputs are events (observations of hardware and completions of earlier commands); its outputs are commands. It has no Smithay, hardware or I/O dependency.

The Smithay adapter in `bach-core` only carries out commands and reports results back as events. The fake backend in `bach-test` does the same with scripted behaviour.

## Consequences

- Randomized tests and recorded replays run the real lifecycle logic.
- The adapter must stay thin: any decision made there is untested by simulation.
- Every asynchronous completion must say which command, and which output instance, it belongs to, so that stale results can be recognised.

## In plain words

The brain that decides what to do with monitors is kept separate from the code that touches the hardware, so we can test the brain against millions of made-up hardware situations.
