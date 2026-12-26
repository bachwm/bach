# 0649: A part can stay dark or light

Status: Accepted

## Context

One part of the desktop may be held dark or light by a line, for example a dark terminal on a light desktop, but never in another theme than the rest.

## Decision

1. **`theme.kdl` takes `always-dark` and `always-light`,** each with the names of one or more parts: `always-dark "terminal" "bar"`. Such a part keeps its shade when the mode in the file changes, and also when it is changed by hand (ADR 0646).
2. **The parts are what a person sees as one thing:** `apps` (other people's), `bar`, `launcher`, `notifications`, `settings`, `terminal`, and `windows` for the borders and the overview together. The lock and the login are none, because they are always dark (ADR 0645). The screenshot tool joins them when it follows the theme.
3. **A name that stands twice is a mistake,** as is one that nobody knows, and the message lists them all.

## Consequences

- Waybar's tooltips are the bar's. Its menus are GTK's and follow `apps`.
- Tests: a held part beside others that follow, before and after a change by hand; the files for the bar and the terminal; each way to write the lines wrongly.

## In plain words

One line, such as `always-dark "terminal"`, keeps your terminal dark while everything else turns light.
