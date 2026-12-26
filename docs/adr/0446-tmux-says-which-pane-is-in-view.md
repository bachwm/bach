# 0446: tmux says which pane is in view

Status: Accepted

## Context

The icon of a terminal is the program in front in it, which Bach's bar plug-in and `bach-wm` read from `/proc` (ADR 0437, 0442). With `tmux` that is always `tmux`: the programs in its panes are children of the `tmux` server and not of the terminal. ADR 0437 left this to the title. But the title of a `tmux` that nobody set up for this does not name the program, so vim in `tmux` had the icon of a terminal. Daily use showed that, with kitty windows that run `tmux`.

## Options considered

- **The title only,** as before. It works only with a `tmux.conf` that puts the program there. Kept for when `tmux` does not answer.
- **Finding the server in `/proc`.** It holds the panes of all sessions, and nothing in `/proc` says which one a window shows. Rejected.
- **Asking `tmux` for the name of the program,** its `pane_current_command`. It gives one short name, so a program that runs in `node` or `python` would be `node` or `python` again. Rejected.
- **Asking `tmux` which pane each of its windows shows,** and then reading `/proc` for that pane as for any terminal. Chosen.

## Decision

1. **When the program in front in a terminal is `tmux`, that `tmux` is asked** with `tmux list-clients` for the process of each client and of the pane it shows. What is in front in that pane is known by the rules of ADR 0437: script, own name, `sudo` and the rest, and a shell that waits has the terminal's icon.
2. **The right server is asked:** the options `-L` and `-S` and the variable `TMUX_TMPDIR` are taken from the process in front in the window. Two ways to name the same server count as one.
3. **A `tmux` that hangs holds up nobody who has more to do.** A question ends by force after half a second. In the bar a thread of its own asks, one question for each server at a time and only for the latest state, and the bar goes on with the answer from before; it looks again 0.3 seconds later. `bach-wm` waits for the answers, since its thread draws only labels: at most half a second for all servers together.
4. **Only a whole answer counts:** each line complete, at most 64 KiB, and a `tmux` that ended well.
5. **Without an answer the title decides,** as before. So it does for `ssh`, `mosh`, `screen` and `zellij`, and for a `tmux` inside `tmux`.

## Consequences

- `tmux` must be in the `PATH` of the bar and of `bach-wm`.
- While a terminal with `tmux` is open, the bar starts one short `tmux` command for each server every two seconds. It took 3 to 6 milliseconds in a try with one session.
- A window of `tmux` that has just opened has the terminal's icon in the bar for 0.3 seconds.
- When a `tmux` server hangs, its windows have the icon that the title gives, and the labels of the overview come up to half a second later.

## In plain words

If you work in `tmux`, the bar could not see past it: every such window looked like a plain terminal, also with vim in it. Now the bar asks `tmux` which program is in view, so vim, Claude, python and the others get their icons there too, and the icon changes when you go to another pane or window of `tmux`. There is nothing to set up.
