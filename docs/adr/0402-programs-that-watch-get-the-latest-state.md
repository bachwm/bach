# 0402: Programs that watch get the latest state

Status: Accepted

## Context

With ADR 0401 a program can ask Bach for its state. To show changes it would have to ask again and again. This is step 3 of RFC 0056: `watch` and `next` in `bach-control`, and `bachctl watch`. The RFC set the rules; `bach-wm msg watch` (ADR 0274) works much the same way.

## Decision

1. **The program asks for each state.** `watch` is answered at once. After it the connection takes only `next`, which Bach answers as soon as the state differs from the last one it sent on that connection. So a slow program costs one line and never a queue, and it always gets the latest.
2. **Bach finds changes by comparing** the whole state as text, leaving out the time left of a trial. No part of Bach has to report its changes, so none can be forgotten. For each connection it keeps the line it sent last, and all who were sent the same line share one copy: with 16 that watch, Bach keeps at most 17.
3. **A state is made only while someone waits for one,** at most every 50 milliseconds, for all of them together. A program that watches nearly always waits, so while one does, Bach makes about 20 states a second.
4. **16 may watch beside the 8 that ask.** A connection moves from one group to the other with `watch`. When 16 watch already, it is refused with `busy`.
5. **No time limit for those who watch.** Bach looks at each of their connections every 16 milliseconds, so one that is closed frees its place at once, also while it waits for a change, has not read its line or has just asked for the next.
6. **`bachctl watch`** waits for two things together: the next state and the end of whoever reads its output. So `bachctl watch | head -n 1` ends right after the line, not at the next change, and also when Bach has sent only a part of the next line. When Bach goes away it ends with a failure.

## Consequences

- A settings window or a bar can follow the monitors without asking again and again.
- What changes and changes back between two `next` is never told. Who needs each step has to look in the black box.
- While a program watches, Bach works a little even when nothing changes. The state is small: a few monitors are a few thousand bytes.

## In plain words

A program can now say "tell me when something changes". Bach sends the state once, and again after each change, for example when a monitor is plugged in or the screen is locked. A program that is slow, or was stopped, does not hold Bach up: it simply gets the newest state when it asks for the next one. In a terminal, `bachctl watch` shows the same.
