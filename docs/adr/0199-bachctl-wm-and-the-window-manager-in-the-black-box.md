# 0199: bachctl wm, and the window manager in the black box

Status: Accepted

## Context

ADR 0198 made Bach start, watch and restart the window manager the settings name, and gave a person two keys to end it or start it anew. A person who reaches Bach only over its control socket (ADR 0047), say from another machine over ssh, could not yet see how the window manager stands or start it anew, and the black box (ADR 0045) only held what Bach printed about it, program names and arguments included. The design of M7's step 5 recommended `bachctl wm`, `bachctl wm restart` and lifecycle lines in the black box.

## Decision

1. **`bachctl status` has a line for the window manager** whenever Bach runs its Wayland server, just before the black box line. It says one of:
   - `none named in the settings; safe mode`;
   - `starting, not in control yet`;
   - `in control for N s`, counted from the first round it finished, not from its start, which ADR 0198 rule 4 keeps for the 60 s rule;
   - `started again in N s after K failures in a row`;
   - `stopped by itself`, `degraded: given up after K failures in a row`, or `ended by the emergency key`, each followed by `safe mode until Ctrl+Alt+Shift+R or bachctl wm restart`;
   - `taken over by hand`, for `bachctl wm take`, which comes with M7 step 5c-2.
   When the starter is gone, the line adds `degraded: no starter, so none can be started`.
2. **`bachctl wm` shows that line**, then the program and its arguments, the process number of the running window manager when the starter told it, and the count of failures in a row. The program is the one that runs, as it was started; when the settings now name another, a `next start:` line shows that one, since a changed line applies only at the next start (ADR 0198). Each word that is empty or holds anything but letters, digits and `-_./=:,+@%` is shown quoted, with its control characters escaped, so that the words can be told apart and nothing they hold can break the answer's lines. A command longer than 2048 bytes is cut there and ends in ` …`, so that the answer always fits what `bachctl` reads. Bach answers at once, from what it holds; it asks nobody.
3. **`bachctl wm restart` does what Ctrl+Alt+Shift+R does** (ADR 0198 rule 7): it ends the running window manager and starts the configured one at once, with a fresh count of failures, also while the session is locked. Bach answers whether the running one was ended and a new one started, or that the settings name none. When the settings name one but none could be started, for example because the starter is gone or refused, Bach refuses with the reason, and says whether the running one was ended, so that `bachctl` ends with a failure.
4. **Other words after `wm` are refused** with the list of what Bach answers. Both requests are one line, like every control request (ADR 0105), and are refused when Bach runs no Wayland server.
5. **The black box records the window manager's life** under the kind `wm`: started, took control, stopped by itself, its connection closed, ended and how, why Bach let it go (no control within 10 s, a round not finished within 1 s, or which rule of the protocol it broke), always before the restart that follows, started again in N s, given up, the two keys, `bachctl wm restart`, and the emergency terminal opened or not. A record never holds a program's name, its arguments, a path or a reason that may name one, since arguments can carry tokens and paths can carry a person's name: the record says only that the window manager is starting, while the line Bach prints also names the program. Bach prints these lines; they are not counted as remarks.

## Consequences

- `bach-core`: `control::Request::Wm` and `WmRestart`, `control::WmStatus` and its line in `Status`; `Life::status`, `Life::restart_asked` and `Life::noted`, the lines without names. `bachctl`: `wm` and `wm restart`.
- Unit tests check the parsing on both sides, each state's line, the answer of `bachctl wm` with the running command, a changed line as the next start, quoting and the cut, the restart through the request and its refusal when nothing could start, that the reason for letting the window manager go is recorded before its restart, and that no black box line holds a program's name, its arguments or a path, also when every known terminal failed.
- Left for 5c-2: `bachctl wm take`, and how many rounds the window manager ran with their longest time, at most one black box line a second.

## In plain words

Two new commands. `bachctl wm` tells how the window manager is doing, for example:

```
window manager: in control for 300 s
program: bach-wm --config /home/me/wm.kdl
process: 4242
failures in a row: 0
```

`bachctl wm restart` starts it fresh, like Ctrl+Alt+Shift+R. `bachctl status` gets the first of those lines too. The black box now notes when the window manager starts, crashes, restarts or is given up on, but never writes its name or its arguments, which could hold something private.
