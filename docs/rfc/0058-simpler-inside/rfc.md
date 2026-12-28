# RFC 0058: Simpler inside

## Status

Accepted, and being built step by step. What goes and what stays is at the end under "Decisions".

It asks of each crate whether it is simple enough, and which technical debt can go without making Bach less safe. The rule is: the less code and the fewer edge cases, the better.

ADR 0650 to 0669 are set aside for it. Every number here was measured at `fd35496` or one commit before it, without blank lines, unless it says "estimate".

## Summary

1. **Most crates are fine.** The crates are cut along sensible lines, copied code is rare, and the lints are kept: outside `vendor/` there are three `allow`s for `clippy`.
2. **The debt sits in five places:** the notes for Claude, the tooling around the tests, three objects that know everything, facts that are written down several times, and a few features that cost more than they give.
3. **Security gets better, not worse.** One program that runs as root goes, one checked way of changing monitors replaces four, and a lock that comes by itself is always one that cannot open the session.
4. **The cuts are honest but not huge.** All of them together remove about 14,000 lines of roughly 340,000 (estimate). Bach stays large because it does a lot. The bigger gain is that a change touches fewer places.

## Problem statement

Bach grew to 157,000 lines of production code and 183,000 lines of tests in ten days. What that costs shows in the history since December 20, which has 256 commits:

- `CLAUDE.md` is in 228 of them, and the guide for trying things by hand in 111. No code file comes close: the first is `backend/tty.rs` with 78.
- Three pull requests were open while this was written, and all three change `CLAUDE.md`. Whoever merges second has to merge again and wait for a full run of CI, as pull requests 393 and 404 did on the night of this RFC.
- `backend/tty.rs`, `wayland.rs`, `wayland/wm.rs` and `bach-wm-model/src/lib.rs` are among the largest files and also the ones that change most often. So two threads that build different things meet in the same file.
- The check that plants bugs into Bach rarely gives an answer. Of the last 100 runs for the model, 19 passed, 29 failed and 49 were cancelled by a newer merge. Of the last 100 for the VM test, 3 passed, 16 failed and 79 were cancelled.

## Goals

- G1. A change of one thing touches one place, or a few that the compiler names.
- G2. What a person cannot notice, and nobody uses, is removed.
- G3. Every step leaves Bach at least as hard to attack as before.
- G4. Each step is a pull request that can be read in one sitting, and `main` works after each of them.

## Non-goals

- A rewrite, or another architecture. The pure model behind a seam, the starter, the guard and the window manager as a program of its own all proved themselves.
- Fewer lines as an aim of its own. A test that guards a rule stays.
- Speed. RFC 0058 changes nothing that a frame waits for.

## The evaluation, crate by crate

"Fine" means: nothing to do. The two numbers are production lines and test lines.

| Crate | Lines | Verdict |
|---|---|---|
| `bach-core` | 55,314 / 86,449 | **Too much in three objects.** The parts around them are small and clear. Steps 5, 6, 8 and 9 |
| `bach-model` | 13,070 / 21,507 | Good rules, well tested. The looks of a window are spread over eight tables. Step 7 |
| `bach-wm-model` | 9,919 / 14,111 | `Wm` has 48 fields and one block of methods of over 3,400 lines. Steps 7 and 9 |
| `bach-wm` | 7,065 / 7,497 | Fine, but it translates every setting from one type into an equal one. Step 7 |
| `bach-config` | 4,965 / 6,418 | Fine: pure and bounded, with one parser for all files. Step 7 gives its types to the window manager |
| `bachctl` | 8,053 / 7,629 | **Two thirds of it is the doctor**, which reads English sentences that Bach wrote. Steps 5 and 12 |
| `bach-guard` | 4,169 / 4,546 | Fine. Small files, each with one job. Leave alone |
| `bach-secret` | 98 / 83 | Fine. Leave alone |
| `bach-lock` with `bach-login` | 4,367 / 2,599 | Fine. Shares the plumbing of a window with two others. Step 8 |
| `bach-settings` | 5,315 / 3,263 | Fine. Step 8 |
| `bach-screenshot` | 2,941 / 582 | New. Step 8, once its open pull request is in |
| `bach-map` | 2,211 / 1,662 | Fine |
| `bach-signs` | 1,594 / 1,133 | Fine |
| `bach-look`, `bach-keys`, `bach-locale` | 1,141 / 673 | Fine. Small, and shared as they should be. `bach-settings` reads keys with code of its own instead of `bach-keys` |
| `bach-power` | 926 / 1,060 | Fine |
| `bach-crab` | 1,808 / 584 | Fine. A game, and nothing depends on it |
| `bach-version` | 96 / 69 | Fine |
| `bach-test` | 0 / 8,283 | Fine as code. The list of 889 planted bugs is too long. Step 3 |
| `bach-wlcs` | 0 / 592 | Fine |
| `xtask` | 24,212 / 13,672 | **Larger than any crate but `bach-core`.** A third of it is one file and its parts, and 7,400 lines are for a test that is switched off. Steps 2 and 4 |
| `vendor/` | 9,780 / 310 | Needed. Each copy says when it can go |
| `CLAUDE.md` | 23,545 words | **The most expensive file in the repository.** Step 1 |
| `docs/adr` | 366 records, 398,000 words | Useful as history, too many to be read. Step 1 |

## Proposed design

### Part A: nothing that a person can notice

**Step 1. One place for each fact (ADR 0650).** `CLAUDE.md` is loaded into every session of every thread, and a new feature is described there, in an ADR, in `docs/interfaces.md`, in the guide for trying it by hand and in its settings template.

- `CLAUDE.md` becomes a map: what each crate is for in two or three sentences, the rules for every session, and the commands. The target is under 2,500 words, a tenth of today.
- What it says about the VM test moves into `docs/ci/vm-test.md`, which only who works on that test reads.
- A feature is described once: for people in the settings template, for programs in `docs/interfaces.md`. The ADR says why.
- An ADR is written for a decision that others rely on or that is hard to take back. A repair, or a detail inside one file, gets none.
- `scripts/hands-on.md` (1,511 lines) keeps only what no test can see, such as how a movement feels.

*Lost:* somebody who wants every detail at once has to open the file for it. Before a rule of `CLAUDE.md` goes, the pull request shows where it stands now, so none gets lost.

**Step 2. The hardware test `cargo xtask hw-test` goes (ADR 0651).** It has two forms. The unattended one should have run every night on the CI machine's real screen. That was never set up, and its workflow is switched off. The one by hand is recorded once, on a laptop. The later runs on record there started `bach-core --tty` directly. It is about 7,400 lines of Rust with scripts, a workflow and pages around them, and its own tests have failed in CI twice without anybody finding out why.

- What goes: `cargo xtask hw-test`, `xtask/src/hw*.rs`, the root helper `bach-hw-helper`, `xtask/tests/hardware_night.rs`, `.github/hardware-*`, the workflow `Hardware night` and the pages about them.

*Lost:* the run by hand too. It gives Bach a session and a time limit of its own, brings the console back when Bach hangs, and says `passed` or `failed`. `scripts/hotplug.sh` stays and gives a verdict on a run with monitors plugged in and out, and `bach --tty --for SECONDS` ends by itself. Neither brings the console back after a hang. If a nightly test on real hardware is wanted again, it is built anew and smaller, or brought back from the history.

*Security:* a program that may act as root through `sudo` disappears.

**Step 3. Planted bugs once a night, and a shorter list (ADR 0652).** This check breaks Bach on purpose, to see whether a test notices. It is worth keeping, as it is the only proof that the tests can fail.

- It runs at night and by hand, no longer after each merge, where a newer merge cancels it more often than not.
- One entry for each rule instead of several variants. The targets are about 300 of 889 for the model and about 80 of 205 for the VM test (estimates; the pull request lists what goes).
- **Every entry that is about the lock, the guard, the login, a sleep, a sandbox or an app that floods Bach stays.**
- A red run says which kind of failure it is: the machine did not finish, or a planted bug was not noticed. The second kind stays open until somebody knows why. An entry goes only when the pull request names the entry that covers the same rule, or says that the behaviour itself is gone. It never goes because it is red. The nightly VM run failed on four of the last five nights on which it ended.

*Lost:* a test that lost its teeth is noticed the next morning. On paper that was after the merge; in truth it already was the night.

**Step 4. Moves only.** `xtask/src/guest.rs` (6,900 lines with its tests) is split by subject like its parts already are. The tests that stand inside `adapter/driver.rs` (7,600 lines) and `control.rs` (2,300) move into files beside them. The test programs of `xtask` that are Wayland clients share one small base. No ADR.

*Lost:* nothing.

### Part B: the same behaviour, fewer places

**Step 5. Bach says its state once, as data (ADR 0653).** Bach has two languages on its socket. `bach-control 1` answers in JSON. `bachctl status` gets finished English sentences, and `bachctl doctor` then takes these apart again by looking for words such as "would fail" or "did not fit". So a better wording in `bach-core` can silently break a check of the lock in another program.

- `bach-core` fills one structure, and the JSON of `bach-control` is the only form in which it leaves. All sentences are made in `bachctl`, where they can also be translated like those of the other programs.
- The doctor and `bachctl lock check` read fields.
- The numbers that change with every frame, such as how many frames a screen drew, come only in the answer to a status request of its own. They stay out of the state that `bachctl watch` follows, which would otherwise wake at each frame. A test lets only those numbers grow and wants the watcher to hear nothing.
- `bach-core` and `bachctl` use `serde_json`, which other crates here use already, in place of a hand-written writer and a hand-written reader. Whether the writer in `bach-core` changes too is decided in the ADR, because that would be a new dependency of the compositor.
- Whatever else reads the sentences today reads the data first: the VM test, and scripts such as `scripts/hotplug.sh`, whose verdict looks for English headings and counts of frames. A run of that verdict in another language is part of the check.
- After an update, a new `bachctl` can meet an old Bach that still runs. What that one does not say is shown as "not known", with the advice to log in again. It is never shown as fine.

*Lost:* nothing for people. The text of the status was never an interface.

**Step 6. One way to change monitors (ADR 0654).** `bachctl output`, screen tools such as `wlr-randr`, programs on `bach-control`, and profiles each check and record a change in code of their own. The check for two monitors with the same name stands there three times, with three texts.

- All of them become one list of wishes that one function checks, tries and records. Each way in only translates its words.

*Lost:* nothing. *Security:* one check to review instead of four.

**Step 7. A setting has one type, and the looks of a window are one thing (ADR 0655).** To add one look today, such as round corners, one edits the file reader, the translation in `bach-wm`, the window manager's rules, the protocol, the rounds, the window tables and the drawing.

- `bach-wm-model` uses the types of `bach-config` directly. Both are pure, and `bach-config` depends on nothing. Most of the 465 lines in `bach-wm/src/config.rs` that turn one type into an equal one go, and so do the double types, among them the list of all key actions. What is more than a copy stays: a binding keeps beside its action whether it works while the session is locked. A test presses a key with the same command, once with `while-locked=yes` and once without it, in a locked session.
- In `bach-model` a window has one record `Looks` in place of eight tables. The rounds, safe mode and the drawing pass that record on whole.

*Lost:* nothing. The settings files and the protocol stay as they are.

**Step 8. Two small shared parts (ADR 0656).**

- *A window's plumbing*: the lock and login screen, the settings window and the screenshot tool each have their own list of picture buffers, their own loop around the Wayland connection and their own handling of the scale. One small crate holds these. **Keys and passwords are not in it.** They stay in `bach-keys`, `bach-secret` and `bach-lock`.
- *Watching a settings file*: Bach, `bach-wm`, `bach-wm-autoname` and `bach-power` each notice a saved file in a way of their own, and the theme would become the fifth. One module does it for all.

*Lost:* nothing. This waits for the screenshot tool and the theme, which are being built there now.

**Step 9. The three objects that know everything (no ADR).** `State` in `backend/tty.rs` has 60 fields, `Server` in `wayland.rs` 53 and `Wm` in `bach-wm-model` 48. Every part of the code can reach every field, so no reader can tell what a change can break.

- Each subject gets a type that owns its fields, and the large object only holds those types and passes events on. For example, all fields and methods of the recording of screens move into one type, and only that type can change them.
- One subject for each pull request, in the order in which the next features need them. The behaviour stays the same and no test of behaviour changes.
- The drawing of a frame has one path for the graphics card and one for the processor that repeat each other. The common part becomes one.

*Lost:* nothing. This is the largest piece of work with the least to show, so it is spread out and never stops a feature.

### Part C: things that go

There is no step 10. It was the removal of `bach-wm-autoname`, which stays (see "Decisions"). The other steps keep their numbers.

**Step 11. Two small mechanisms get simpler (ADR 0658).**

- *When the graphics card cannot keep up*, Bach leaves effects out in four stages, tries each again and remembers how often that went wrong. It becomes two states: all effects, or none. *Lost:* a slow card shows no shadows when it might have managed those.
- *`bachctl config rollback`* goes. A file with a mistake never takes effect, and the copy of the last settings that worked stays. *Lost:* no command for the settings before the last good ones.

**Step 12. The doctor looks at Bach, and no longer into other people's programs (ADR 0659).** It takes apart the settings of five other login managers, the scripts of `hypridle`, `swayidle` and `hyprlock`, and shell lines. Its own share is 5,214 lines and 4,880 lines of tests. Estimate: 1,000 and 1,500 fewer.

- All checks of Bach's own settings, the lock, the guard, PAM, keyboards that every program may read, open consoles and a shell beneath Bach stay.
- For another login screen it says that it cannot tell whether that one lets somebody in without a password, and where to look.
- For an idle tool that locks in Bach's place, it warns that Bach did not check whether that lock works, and names the tool.

*Lost:* it no longer finds, for example, that SDDM is set to log you in by itself, or that `hyprlock` has `path = screenshot`, with which it can end before it locks and leave the desktop open. It says "not known", never "fine".

**Step 13. A lock that comes by itself is always a guarded one (ADR 0660).** Today `config.kdl` can name a lock program of two kinds. A *guarded* one shows the lock, and Bach's guard checks the password. A *plain* one, such as `hyprlock`, checks the password itself and tells Bach to open. With the second kind Bach is only as safe as that program. It also brings `fallback yes`, and rules about who may follow whom, at each failure, each sleep and each restart.

- The `lock` block can only name a guarded program. `contract "guarded 1"` stays as it is, so every file with such a program goes on working, and the line says which version the program speaks. `contract "plain"` and `fallback` go. Bach's own lock always stands in for a guarded program, as today, because the same guard asks for the same password.
- A file that still says `contract "plain"` is never turned into another lock silently. Its program may ask for more than a password, and Bach's own lock asks only for that. When the file is saved while Bach runs, it is refused and Bach goes on with the settings it has. At a start, Bach begins no session and says which line to change. This holds before Bach looks at the copy of the last settings that worked, and for that copy too.
- `bachctl lock take PROGRAM` still brings in a plain program by hand from another console, as the way out when nothing else works.
- The line in `docs/interfaces.md` that calls `plain` stable goes too. There is no release yet.

*Lost:* `hyprlock`, `swaylock` or `gtklock` on the lock key. Another lock program stays possible, if it speaks `guarded 1`.

*Security:* clearly better. When Bach has locked the session, no other program can open it, except one that the person starts by hand. A program that locks an open session through the common Wayland protocol, as `swaylock` does when somebody starts it in a terminal, still opens what it locked. That is not part of this step.

## What must not change

These look like places to save, and are not:

- The guard and its checker as processes of their own, the sealed copies of programs, and `bach-secret`.
- The padlock, and that the session stays locked when any program dies.
- The starter, its close-on-exec marks and the `unsafe` code that is reviewed today.
- The limits on what an app can make Bach hold, the bounded parser, and what a sandboxed app is not told.
- The repaired copies in `vendor/`.
- That neither the log nor the black box holds a password, and the black box no names.
- The random tests, the restless lock test, WLCS and the VM test.
- Drawing with the processor, and safe mode. They are what is left when something fails.
- The text login. It is 490 lines and the way in when the drawn login fails.

## Security considerations

| Step | What changes for an attacker | How it is checked |
|---|---|---|
| 2 | A root helper is gone | A person removes the installed one, if there is one; the steps are in the pull request |
| 3 | Nothing in Bach | The list of what stays, above |
| 5 | `bachctl` parses JSON from Bach's socket | The answer has a limit in size, as today. A missing field is "not known", and a test takes away each field in turn |
| 6 | One check instead of four | The tests of all four ways in stay as they are, and one table test runs each wish through all four |
| 8 | The lock shares code with other windows | The shared part never sees a key or a password. `architecture/dependencies.toml` keeps it from `bach-secret` and `bach-keys` |
| 9 | Nothing, moves of state only | The random test, the restless lock and the VM test |
| 13 | No program that Bach starts can open the session by itself | The attack tests of RFC 0055. Only the cases go in which the settings name a plain program. Those of a program brought in by hand and of one that locks by itself through the common protocol stay: taking over, a replacement that fails, a sleep, and opening. A test that uses a plain program from the settings only as a tool gets another one. New ones: a start and a save with `plain`, with and without `fallback yes`, also in the kept copy, and a start with a `guarded 1` file from before |

Steps 5, 8 and 13 touch the lock. They begin only once the strict look at the whole lock is over, and they are reviewed with the high setting, as everything about the lock is.

## Failure scenarios

| What can go wrong | What prevents it |
|---|---|
| A step changes behaviour without anybody noticing | A pull request either moves code or changes it, never both. In steps 4 and 9 no expected value of a test may change |
| A rule of `CLAUDE.md` gets lost | Step 1 lists each rule with its new place |
| Two threads meet in the same file | Steps 5, 6, 8 and 9 go one at a time |
| A cut feature is missed | Each cut of part C is one commit that can be taken back |
| It never ends | Part B stops after any step. Nothing in it is half done |

## Alternatives considered

- **Do nothing.** Every new feature then goes on paying the price above, and the lock keeps its many combinations.
- **Merge the small crates.** There are 21 crates, and two have under 100 lines. But the borders are what keeps the password code apart from drawing and the model apart from hardware. They cost little.
- **Split `bach-core` into several crates.** This would enforce step 9 through the compiler. It needs step 9 first, because today everything holds on to `State` and `Server`. It can be decided afterwards.
- **Remove visual effects.** Shadows, blurs, animations and the overview are about 9,800 lines with 14,800 lines of tests. That is the largest single saving there is. They are a part of what Bach is, so this RFC does not propose it.
- **Remove `bach-wm-autoname`.** It names workspaces after the apps on them, about 1,300 lines with its settings file and its interface. Our widget in the bar draws icons instead and ignores these names. But a bar without our widget has nothing else that says what is on a workspace. It stays.
- **Fewer tests.** Tests are more than half of the code. Apart from what step 2 and part C take along, only the planted bugs are proposed, because the others find real faults.

## Acceptance criteria

- `CLAUDE.md` has under 2,500 words, and an ordinary pull request does not change it.
- The nightly planted runs are green for five nights in a row.
- `bachctl` looks for no English word in what Bach says.
- One more look of a window needs no change in `bach-model/src/rounds.rs`.
- No type has more than 25 fields, and no function in production code more than 150 lines. Both are goals for step 9, not checks in CI.
- After step 13, a session that Bach locked opens only by the guard's yes or by a program that a person brought in with `bachctl lock take`.

## Implementation plan

These milestones record the original sequence. They do not establish which changes shipped in the public alpha.

| When | Steps | Why then |
|---|---|---|
| First | 1, 2, 3 | They help every other thread at once and touch no code of Bach |
| Before the public alpha | 11, 12, 13 | What was never shipped need not be supported. 13 after the strict look at the lock, and once Bach's own lock has proven itself on the laptop |
| Between features | 4, 5, 6, 7, 8 | One at a time. 8 after the screenshot tool and the theme |
| Later, spread out | 9 | The largest one, a subject at a time |

## Decisions

Decided:

1. The hardware test goes, by night and by hand (step 2).
2. `bachctl config rollback` and the stages of the effects go (step 11). `bach-wm-autoname` stays, because it matters when our widget is not in the bar.
3. The doctor stops reading the settings of other login managers and idle tools (step 12), and says "not known" in place of silence.
4. The `lock` block takes only guarded lock programs (step 13), once Bach's own lock has proven itself on the laptop.
5. The other steps are done as described.
