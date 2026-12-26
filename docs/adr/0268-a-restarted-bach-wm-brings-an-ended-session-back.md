# 0268: A restarted bach-wm brings an ended session back

Status: Accepted

## Context

ADR 0265 has `bach-wm` tell systemd that Bach is a session, and start the service `bach-session.service` that lasts as long as Bach. A `bach-wm` that is started again, for example with `bachctl wm restart`, does all this again only when systemd names another display or the variable `BACH_TAKES_OVER` says that the one before did not finish (rule 2).

A review found a login that this misses. systemd keeps the name of the display after a logout. Say it was `wayland-1`, the new Bach gets `wayland-1` again, and the request that names Bach to systemd fails, because systemd is too busy to answer within 5 seconds. Then the variable was not set, the service was not started, and the old portals were stopped but nothing pulls in what waits for a session. A restart of `bach-wm` finds the right display and no variable, takes that for "all is well", and does nothing. The session stays half told until the next login.

## Decision

1. **A `bach-wm` that starts again and finds Bach named, without the variable, also asks systemd for the state of `bach-session.service`** (`systemctl --user show --property=ActiveState`). When the service is not there or has failed, it takes the services over again after the 5 seconds of ADR 0264 rule 2, and asks both questions once more before it does. This changes rule 2 of ADR 0265.
2. **The last thing it asks is always whose display systemd names.** The question for the state can take up to 5 seconds, and another session of the same person can begin meanwhile. So after an answer that calls for taking over, it reads the name again. Another session that runs keeps the services, as in ADR 0264.
3. **A service that is just ending is waited for**, before anything is touched. systemd starts no second service of that name while the first is still ending, so the portals would be stopped for nothing. `bach-wm` looks again every 5 seconds, at most 20 times, which is longer than the 90 seconds that systemd gives a service to end. After that it says so and leaves the session alone.
4. **Only a clear answer counts.** When systemd does not answer within 5 seconds or says anything else, `bach-wm` leaves the session alone. It says so when there was no answer. Taking over again stops the portals, and that would end a screen that is being shared.

## Consequences

- `bachctl wm restart` now also brings the session back when its service ended for another reason while Bach runs: a person stopped it, or Bach had to turn it away because 256 apps were connected (ADR 0265).
- One more question to systemd at each restart of `bach-wm`. It is asked from the thread that does the rest of this, never from the one that answers Bach.
- Tests: a login whose request to systemd fails, a restart that does everything, and one more that does nothing; a service that is not there or has failed; one that is ending, for a while or for ever; one that starts just now or is back at the second look; another session that begins while the state is asked for; and a systemd that does not say, at the first or the last question.

## In plain words

When you log in, Bach tells the system's service manager that a desktop is running. If that failed at the wrong moment, dark mode or file dialogs could be missing, and restarting the window manager did not help. Now it does.
