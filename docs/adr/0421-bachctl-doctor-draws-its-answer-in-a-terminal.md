# 0421: bachctl doctor draws its answer in a terminal

Status: Accepted, partly superseded by 0659 (point 8 for a `gsettings` inside a shell command, and point 9)

## Context

`bachctl doctor` (ADR 0420) prints about 25 lines of the same weight. Its first run on a laptop in daily use asked for something more visual. The two warnings stood among 20 lines that said `ok`, and the counts stood at the end.

That run also showed three things that the doctor told badly. It did not see the apps of a second user, who works in the same session. It said that no Electron app runs although Bitwarden did, because Bitwarden hides its processes. And its fix for a missing GTK theme would have lasted only until the next start, because that computer's `wm.kdl` sets that theme anew each time.

## Decision

1. **In a terminal the doctor draws.** On top stand the counts and one small square for each check, in the order of the groups. A group where all is well is one line: a mark, its name and what was looked at in a few words. The other groups say in full what is not well, with the fix. `--all` shows every check in full.
2. **Everywhere else it prints the text of ADR 0420,** always with every check: into a file or a pipe, on the kernel's own console (`TERM=linux`), whose letters may lack the marks, on a terminal called `dumb` and where the language settings do not say UTF-8.
3. **Colour never carries a meaning alone.** Each verdict has a mark of its own: `✓`, `?`, `!`, `✗`. With `NO_COLOR` set the marks stay, and the squares, which differ only in colour, go.
4. **It uses only the terminal's own basic colours,** so they fit the theme of the terminal.
5. **Sentences are broken between words** at the width of the terminal, at least 40 and at most 100 letters. A fix is never broken by the doctor, so that a command can be copied whole.
6. **Bach draws this itself,** without a library. The width comes from `rustix`, which `bachctl` uses already.
7. **Apps of other users are named, with `(another user)`.** An app of the person's own that hides its processes is `not checked`, by its name.
8. **A fix with `gsettings` says so when `wm.kdl` sets the same key at each start.**
9. **The proposed `lock` block names `hyprlock` with its settings file** when that is what the person locks with and Bach would find that program, and says that the idle tool then has to run `bachctl lock`. When several are started, it proposes no block.

Other commands of `bachctl` that people read, such as `status`, may draw by the same rules later. That is not decided here.

## Consequences

- `crates/bachctl/src/doctor/drawn.rs` holds the drawing. It gets the finished report and touches nothing else. The checks know nothing of it, except for the few words that a good finding may bring.
- The VM test and scripts see the text as before.
- With `/proc` mounted so that users do not see each other's processes, apps of other users stay unseen.

## In plain words

`bachctl doctor` now shows at a glance whether all is well: green marks for the groups that are fine, one line each, and more words only where something needs you. `bachctl doctor --all` shows everything. When a script reads it, it is plain text as before.
