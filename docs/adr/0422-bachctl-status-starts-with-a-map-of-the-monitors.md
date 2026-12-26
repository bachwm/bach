# 0422: bachctl status starts with a map of the monitors

Status: Accepted

## Context

`bachctl status` names each monitor by the number of its connector, so nobody can see from it which one is meant or where it stands. A small map of the desk on top of `bachctl status` says that at a glance. ADR 0421 set the rules for drawing in a terminal and left the other commands open.

## Decision

1. **In a terminal `bachctl status` starts with a map.** Each monitor with a part of the desktop of its own is a box, at its place and in its size on the desktop, so a monitor with a scale of 2 is half as wide as its pixels. In the box stand its place number, its name, its mode and what is unusual about it: scale, turn, flip, a trial.
2. **The map is as small as its words allow,** never wider than the terminal and at most 20 lines high.
3. **What the map cannot show stands below it in words:** a monitor that is dark and why, one that mirrors another, and one whose words find no room in its box. When boxes would be too small or would cover each other, there is no map and every monitor is told in words.
4. **The lines of the status follow** as Bach sends them, without the first one. A line that says `degraded` is yellow.
5. **When to draw, and the colours, follow ADR 0421.** Everywhere else, and when the state cannot be read, for example from an older Bach, the text stays exactly as it was.
6. **The map comes from the state of `bach-control 1`** (ADR 0401), which any program can ask for. Bach itself does not change. The two answers are asked for one after the other, so a change between them can show in one and not yet in the other.

## Consequences

- `crates/bachctl/src/map.rs` draws the map and touches nothing else. What it shares with the doctor is in `look.rs`.
- The VM test and scripts read the text as before.
- A name in letters whose width a terminal may show differently, such as Hebrew or Chinese, stands below the map, so that it cannot break a box.

## In plain words

`bachctl status` now shows a small picture of your desk: each monitor as a box, where it stands and how big it is, with its number and name. A monitor that is dark is named below it, with the reason. The numbers follow as before.
