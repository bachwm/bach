# 0017: Planted bugs check the model's tests

Status: Accepted, partly superseded by 0180 (the list names which suite runs first) and by 0652 (it runs only every night and by hand, a rule that has an entry gets no second one, and a run without an answer no longer ends the check)

## Context

ADR 0008 checked that the spike's tests had teeth by breaking the model on purpose, one bug at a time, and seeing which test noticed. A script on the spike branch did the planting, and the list of bugs lived in that ADR. ADR 0008 also says M1 plants the bugs again whenever the model changes shape.

M1's model is now on `main`, with scenario tests and a random test (ADR 0008 rule 10). Three review rounds found bugs that every test had missed: a screen that could be starved by its neighbours, in three different ways. A test suite can go quiet like that without anyone noticing, and so can a planted bug: the model is edited, the text a bug replaced is gone, and the bug silently stops being planted.

## Decision

- **The list is a file in the repository.** `crates/bach-test/planted-bugs.toml` holds every planted bug: a name, the file, the exact text to find and the text to put in its place. The text must occur exactly once in the file. The file must be a plain relative path inside `crates/bach-model`; anything else is refused when the list is read.
- **Each bug names the weakest net that must catch it.** `caught_by = "random"` means the random test must catch it. `caught_by = "scenarios"` means a scenario or a unit test is enough, for bugs the random runs cannot be expected to build the situation for.
- **`cargo xtask plant-bugs` does the planting.** It copies the workspace's sources into a folder under the build folder and works only on that copy, so a run that is interrupted leaves the real sources untouched. Before it writes, it checks that the file it is about to change really lies inside the copy, links followed. It first checks that the tests pass with no bug planted. Then, for each bug, it plants the bug, runs the random test, runs the scenarios and unit tests if the random test passed, and puts the original text back. It fails if a bug is caught by nothing, if a `random` bug is caught only by the scenarios, or if a bug does not compile. Names given after the command plant only those bugs.
- **Only a test's own result counts.** For each bug the tool first builds the tests and then runs the test programs itself. A bug is caught only when a test program reports failed tests, and missed only when every test program reports that its tests passed. Anything else stops the run as an error of the tool and is never a verdict: a build that fails without a compile error, a test program that cannot start, is killed, or ends without a result. A test program that runs longer than ten minutes is stopped and counts as such an error, so a planted bug that makes a test loop forever cannot hang the run.
- **One run at a time per build folder.** The tool takes a lock on its work folder. A second run in the same build folder is refused until the first ends. A build folder that lies inside the copied sources is refused before anything is copied.
- **The tool's random runs are repeatable.** It runs the random test with a fixed seed, without cutting failures down, and without reading or writing saved failures. The same sources always give the same verdicts, and one bug's failing run cannot help catch the next. The ordinary `cargo test` run keeps its fresh seed every time.
- **A quick test guards the list.** An ordinary test in `xtask` checks that every bug's text still occurs exactly once in its file. It runs in the quick gate, so an edit to the model that orphans a planted bug fails at once.
- **CI plants the whole list when the model or its tests change.** A separate job, "Planted bugs", runs on pull requests that touch `crates/bach-model`, `crates/bach-test`, the tool or the job itself. It takes about two minutes.
- **A fix for a bug the tests missed adds a planted bug.** When a review or a real run finds a bug in the model, the fix comes with a test that catches it and with a planted bug that undoes the fix, so the list keeps growing with what went wrong. A model rule added later gets its planted bugs in the same PR.
- **A random-test failure is kept.** proptest saves a failing run next to the test as `random.proptest-regressions` and replays it first on later runs. That file is committed with the fix.

## Consequences

- The list has 45 bugs today. The random test catches 38 of them and the scenarios catch the other 7.
- A bug marked `random` can slip to "only the scenarios catch it" when the model or the random test changes. The job then fails, and the choice is to make the random test build that situation again or to mark the bug `scenarios` and say why in the PR.
- The seed is fixed, so the tool says nothing about how often a fresh seed catches a bug. A bug caught by the fixed seed could be missed by some other seed.
- The tool builds the model and its tests a second time, in its own folder inside the build folder, so its builds do not disturb the ordinary ones. On CI that folder counts toward each runner's build-folder limit.
- The list of planted bugs at the end of ADR 0008 stays as the record of the spike. The file is the living list.

## In plain words

To know that our tests are worth something, we break the display logic on purpose, one small bug at a time, and check that a test notices. The spike did this with a throwaway script. Now the list of bugs is a file in the repository and a command plants them all, on a copy, so the real code is never touched. CI runs it whenever the display logic or its tests change. If a bug stops being caught, or stops being planted because the code around it changed, the build fails.
