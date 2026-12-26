# 0681: Telling mako never starts one

Status: Accepted

## Context

After a change of the theme `bach-theme` told mako with `makoctl reload` (rule 4 of ADR 0648). That is a call on the session bus, and the bus starts a program for notifications when none has the name yet. At a login `bach-theme` can be quicker than the mako that `wm.kdl` starts. The bus then started a second one without our settings, which could take the name first, and the notifications had the wrong colours for the whole session.

## Decision

**`bach-theme` makes the same call with `busctl --user call --auto-start=no`.** When no mako runs, nothing happens: one that starts later reads the new colours by itself. This takes the place of `makoctl reload` in rule 4 of ADR 0648.

## Consequences

- `busctl` belongs to systemd. Where it is missing, a mako that runs keeps its colours until it is started again.
- A test looks at every word of the call.

## In plain words

After a login the notifications could have the wrong colours. That cannot happen any more.
