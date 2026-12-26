# 0270: bach-wm reads its settings again when they are saved

Status: Accepted, partly superseded by 0656 (rule 1: the file is noticed by its bytes, with the code that Bach uses)

## Context

`bach-wm` reads `wm.kdl` once, when it starts (ADR 0233 rule 6), so trying a key or a gap means a restart with `bachctl wm restart`. The design of `bach-wm` (Dec 17 to 20, 2026) decided that a saved file counts at once and that a broken save keeps the old settings, as Bach does with `config.kdl` (ADR 0088).

`bach-wm`'s main loop waits only for Bach and answers each round at once (ADR 0230). It has nothing that watches files, and it does not depend on a library for that.

## Options considered

- **Ask the kernel to tell of changes (inotify), as Bach does.** It needs a new dependency, `rustix`, and code that follows folders as they come and go. It does not see a save when `wm.kdl` is a link to a file in another folder, as in many dotfiles setups, so Bach looks at its file every 5 seconds as well. Rejected.
- **Look at the file twice a second.** One question to the kernel each time, no dependency, and it sees every way to save: written in place, replaced, or changed behind a link. Chosen.

## Decision

1. **A thread of its own looks at the file** every 500 milliseconds: which file it is, its size, and when it was written and changed. It reads the file again once two looks in a row agree on something other than what was last read, and takes what it read only when a look after reading agrees too. So a file in the middle of being saved does not count, and a save counts within about a second. The first look is taken before `bach-wm` reads the file at its start, so a save in between is not lost.
2. **A file with any mistake changes nothing.** `bach-wm` says each mistake with its line, as at the start, and goes on with the settings it has. The same holds for a file that cannot be read or is gone, and for something in its place that is not a file, such as a pipe, which could make the reader wait without end. `bach-wm check` and the start refuse that too. A file that appears later is read. After a broken save the next good one counts.
3. **The settings change at the start of a manage round.** The thread leaves them for the main loop, where a newer save replaces one that still waits, and asks Bach for a manage round with `manage_dirty`, which wakes the main loop. A round never waits for the disk.
4. **Everything in the file counts at once**, for the windows that are open too: gaps, border, how focus follows, the layout, the ties of workspaces to monitors, `back-and-forth` and the keys. A workspace whose layout was chosen with a key keeps it. A tie moves its workspace unless that was moved by hand (ADR 0247 rule 4). A tie that is gone leaves its workspace where it is.
5. **Only the keys that changed are bound anew.** A key that does the same in the same mode in both files keeps its binding with Bach. For the others new bindings are made and the old ones switched off in the same round, so all of it counts at one moment, when Bach hears the round's end. Until then a pressed key does what it did in the old file, also when Bach tells of it only after the round. So a key that both files bind never reaches an app in between. The old bindings are taken away at the start of the next manage round, when nothing can come from them any more. A key that is held while its action changes does nothing more until it is pressed again. For that time Bach holds the bindings of both files, and it allows 1,024. The file may therefore have at most 400 `bind` and `unbind` lines, not 512 (ADR 0233 rule 3). The mode stays, unless the new file does not have it; then `bach-wm` goes back to the default mode and says so.

## Consequences

- `crates/bach-wm/src/reload.rs`; `Wm::settings_changed` in `bach-wm-model`; `Shell::take_settings` in `bach-wm`. The random test changes the settings in the middle of its runs.
- `bach-wm` wakes up twice a second for this. It already wakes once a second to reap the programs it started (ADR 0232).
- When `bach-wm` starts with a broken file it still uses its built-in settings, not the last ones that worked. Keeping a copy of those, as Bach does (ADR 0044), can come later if it is missed.
- What `bach-wm` says goes where Bach's own lines go, which nobody sees while the desktop covers them. `bach-wm check` tells the mistakes; asking the running `bach-wm` comes with its commands, later in W3. With no file at all, `bach-wm check` says that a start uses the built-in settings and that a running `bach-wm` keeps those it has.

## In plain words

Change something in `~/.config/bach/wm.kdl` and save it, and it counts within about a second: new keys work, gaps and borders change on the windows that are open. If the file has a mistake, nothing changes, and `bach-wm check` tells you the line.
