# 0181: WLCS runs in sixteen shards side by side

Status: Accepted

## Context

The checks of an ordinary pull request should take less than three minutes. `cargo xtask wlcs` (ADR 0130) took about three minutes on the CI machine. The groups Bach must pass took 13 seconds. Most of the rest was spent in about sixteen known gaps that each wait for WLCS's own 10-second timeout before they fail, one after another.

## Decision

- **Each of the two WLCS runs is split into 16 shards that run at the same time.** gtest's own sharding does the split: every shard gets the same filter plus `GTEST_TOTAL_SHARDS` and `GTEST_SHARD_INDEX`, and runs its share of the matching tests. Each shard writes its own results file.
- **The results of the shards are joined before they are judged.** `judged` sees the same list of results as before, so the rules of ADR 0130 do not change: a failure outside the gaps fails the run, a gap that passes or is skipped fails the run, and a run with nothing passed fails.
- **A shard that ends abnormally fails the run**, with the same rules for one shard as ADR 0130 has for the whole run. Every shard is waited for, and every shard's problem is reported with the run and the shard's number.
- WLCS's own clients reach Bach through a socket pair that the plug-in makes (ADR 0130), so shards share no socket name, no file and no state.

## Consequences

- `cargo xtask wlcs` took 36 seconds in the 4-core cloud container, down from 3 minutes 38 seconds, with the same counts: 46 passed, 6 skipped, 114 known gaps still failing.
- Up to 16 WLCS processes run at once on one runner: the groups' 16 first, then the gaps' 16.
- A test that only fails when the machine is busy could start to fail now. None did in the runs so far.

## In plain words

The Wayland conformance check spent most of its three minutes waiting. About sixteen tests we know Bach still fails each wait ten seconds for an answer that never comes, one after another. Now the tests are split into sixteen groups that run at the same time, so the waits overlap. The check is the same and takes about half a minute.
