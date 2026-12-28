# 0403: Programs change monitors, all or nothing

Status: Accepted; rule 8 partly superseded by 0709 (the promise begins with the beta)

## Context

With ADR 0401 and 0402 a program can see the monitors and follow them. A settings window must also change them. Today that is possible with `bachctl output`, whose answers are text for people, and through `wlr-output-management`, which knows no mirror and no trial. This is step 4, the last of RFC 0056: `change`, `keep` and `revert` in `bach-control`. The RFC set the rules.

## Decision

1. **One change is several lines, from `change` to `apply`,** and may touch several monitors. Bach checks every line before it carries out one. One that is refused refuses them all, and the answer says which line it was.
2. **A program says what it saw.** `change` names the trial that the program knows of, or `none`; `keep` and `revert` name one too. When another one is on trial by now, the request is refused with `trial` and nothing changes. So nobody keeps or joins what they were never shown.
3. **Monitors are named by their number** (ADR 0401), never by place or name. A number of a monitor that was unplugged since is refused, also while Bach still holds its place, so a change can never land on another monitor. When two monitors share one name, Bach cannot keep their settings apart and refuses with `ambiguous`.
4. **It is the same trial as everywhere else:** 15 seconds, joined by later changes, put back unless it is kept (ADR 0143, 0144). `bachctl` and screen tools take part in the same one. The values of settings are read with the code that reads `config.kdl`.
5. **One change gives a monitor each setting at most once.** Twice is a mistake in the program and is refused.
6. **A wrong value does not end the connection,** so a settings window can say what is wrong and go on. It ends when Bach does not understand the request itself, or when a change is longer than 256 lines or not whole within a second.
7. **It works while the session is locked,** like `bachctl`. It helps with docks and with repairs over SSH.
8. **`bach-control 1` is stable from now on,** by the rules of `docs/interfaces.md`.
9. **A sample program shows that the page is enough.** `examples/bach-monitors.py` lists, watches and changes monitors with nothing but Python and what `docs/interfaces.md` says. A test runs it against a stand-in for Bach, and the VM test against the real Bach, where it flips a monitor and keeps that.

## Consequences

- Anybody can write a settings window for Bach. Bach's own will use the same interface and nothing else.
- Any program of the same user that is not in a sandbox can change the monitors, as with `bachctl` before. The trial limits the damage of a mistake, not of a hostile program.
- A program that wants to change what is on trial has to follow the state, or it is refused.

## In plain words

A program can now change your monitors: size, scale, turn, position, on, off and mirror. It sends all it wants at once, and Bach does either all of it or nothing. The change then runs for 15 seconds. If nobody says "keep", Bach puts everything back, so a wrong setting never leaves you with black screens. If two programs change things at the same time, neither can keep something that the other did without having seen it.
