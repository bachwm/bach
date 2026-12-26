# 0670: Logging out asks every app first

Status: Accepted

## Context

A session of Bach could only be cut off, with Ctrl+Alt+Backspace or a signal. Apps then lose what was not saved. A logout has to let every app save, and has to stop and name the app when one stays open, because lost work is worse than a logout that needs a second try. Menus such as wlogout must be able to use it.

- **Bach waits for the apps itself.** It needs a clock, a state and a way to call it off, and a logout could end the session long after everybody forgot it. Rejected.
- **The program that asks does the waiting.** Bach only asks, tells what is open and ends. Chosen.

## Decision

1. `bach-control` gets `logout ask`, `logout open`, `logout end` and `logout end anyway`, as `docs/interfaces.md` describes them. When the asking program goes away, the logout is off.
2. `logout end` ends Bach only when no window is open. Bach looks and ends in one step, so a question that an app opens at the last moment is not cut off. Only `logout end anyway` ends whatever is open.
3. While the session is locked, all of them are refused. Otherwise a logout that waits for an app while the lock comes would end Bach behind the lock, and where Bach was started from a text console, an open shell would be left.
4. `bachctl logout` waits a minute for the apps. If one is still open then, it names it and fails. `--anyway` waits 10 seconds and then ends Bach.
5. In a terminal, `bachctl logout` goes on as a process of its own in the background. The terminal is asked to close too, and it would ask about the program running in it, or end it.

## Consequences

- An app that was asked and stays open is never killed by this, only cut off when Bach ends. `kill` (ADR 0541) stays the way to end one app.
- Apps that closed before a logout was called off stay closed.
- A program without a window is not asked. It ends with the session, as before.
- From a terminal, nobody is told which app stayed open. Its own question is on the screen.

## In plain words

`bachctl logout` asks every app to close, as if you closed each window yourself. If an editor wants to know whether to save, you answer it, and once the last window is gone you are logged out. If something stays open for a minute, you stay logged in and nothing is lost. `bachctl logout --anyway` does not wait for long.
