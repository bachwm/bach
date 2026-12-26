# 0180: Planted bugs run after a merge and every night, not on pull requests

Status: Accepted, partly superseded by 0652 (both run at night and by hand only, no longer after a merge)

## Context

The checks of an ordinary pull request should take less than three minutes. The quick gate, WLCS and the VM test each take one to three minutes on the CI machine and run side by side. The two planted-bug checks do not fit:

- "Planted bugs" (ADR 0017) took 42 to 48 minutes on the CI machine for 341 bugs and held one `bach-local` runner all that time.
- "Planted VM bugs" (ADR 0103, 0112, 0113) ran four parts of 8 to 30 minutes each and held all four `bach-vm` runners, so the VM test of another pull request often waited 5 to 35 minutes for a runner.

Both check the tests, not Bach: they tell whether a test would still notice a break. A miss they find is a test to strengthen, not a fault that reaches anyone.

Most of the 45 minutes was waiting. ADR 0017 runs the random test first for every bug. 267 of the 341 bugs are listed as caught by the scenarios. For 252 of them the random test ran to its end, about 8 seconds, and passed, which the list allows, before the scenarios caught the bug in about a second.

Both checks leave pull requests and run after each merge and every night, and can still be started by hand from Actions.

## Decision

- **No planted-bug check runs on a pull request.** Neither workflow has a `pull_request` trigger any more.
- **Both run after a merge.** A push to `main` that touches the files that start them today starts them, with the same `paths` lists as before.
- **"Planted VM bugs" chooses its bugs from what the merge changed.** The rules of ADR 0112 stay, with the push's `before` commit in place of the pull request's base: the bugs of the changed files, the bugs the merge adds or changes in the list, and every bug when the planting or the build changes. A push whose `before` commit is not an ancestor of the new head, because it cannot be found or because the push rewrote history, plants every bug.
- **Both run every night on `main` with the whole list.** "Planted VM bugs" keeps its 01:30 UTC run; "Planted bugs" gets one at 01:00 UTC.
- **Both keep their "Run workflow" button.** A run started by hand plants every bug, on whichever branch is chosen, a pull request's branch too.
- **One run at a time per branch and kind of start.** Each workflow has one concurrency group per branch and event (a push, the night, a start by hand) and never cancels a run that has started. A push therefore never replaces a waiting nightly run. When merges land while a push's run goes on, GitHub keeps only the newest waiting push run; the bugs of a merge whose run was dropped that way are planted at the latest by the night's run.
- **The suite the list names runs first.** For a bug listed `caught_by = "scenarios"`, `cargo xtask plant-bugs` runs the scenarios and unit tests first and the random test only when they miss it. A bug listed `random` runs the random test first, as before. The verdicts and what they demand stay as ADR 0017 says.

## Consequences

- A pull request's checks are the quick gate, WLCS and the VM test. Those are the only checks that hold its merge.
- A test that loses its teeth is found after the merge, as a red mark on `main` from one of the two workflows, and the fix is a new pull request. Until the night's run at the latest, nobody is told by a pull request.
- The thread that merged must watch the runs its merge starts on `main`.
- "Planted bugs" is expected to take about 7 minutes instead of 45: 74 bugs at under a second and 267 at about a second and a half. In the cloud container the whole list ran with every bug caught where the list says. This is measured on the CI machine's first run after the merge.
- A bug listed `scenarios` that the random test would also catch is no longer noticed as such. Nothing depended on that.

## In plain words

The two checks that break Bach on purpose, to see if our tests still notice, took 45 minutes and kept other pull requests waiting for a free machine. They check our tests, not Bach, so they don't need to block a pull request. Now they run after each merge and every night, and you can still start them yourself from Actions. The model check also gets faster: it used to wait for a slow test it knew would pass before running the quick one that catches the bug. Now it runs the quick one first.
