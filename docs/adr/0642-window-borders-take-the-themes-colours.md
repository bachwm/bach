# 0642: Window borders take the theme's colours

Status: Accepted

## Context

The borders of windows are what a person sees most of Bach's look. Until now their colours stand in `wm.kdl`, and without a line there they are i3's blue and grey. With a theme (ADR 0640, 0641) they have to change together with everything else, when a person switches from dark to light or names another accent. Everything we control takes its colours from the theme.

## Decision

1. **What `wm.kdl` leaves open comes from the theme.** The border of the window with the keyboard fades from `accent` to `accent-end`, the others have `chosen`, and a glow that is switched on without a colour has `glow`. So i3's blue and grey are gone as defaults.
2. **A colour in `wm.kdl` wins, also in a rule.** It then stays the same in dark and in light. A person who named only `focused` still gets the theme's colour for the other windows.
3. **`bach-wm` looks at the theme in the thread that already looks at `wm.kdl`,** twice a second, and takes new colours at the start of the next manage round, like new settings. Colours alone move no window. They change at the pace of `border-color`.
4. **The model keeps what the file says beside what is in force** (`Settings::looks`), and `Settings::wears` works the second out anew from the first. So a switch back and forth ends where it began.
5. **The default settings of `bach-desktop` name no border colours any more.** They were Glow's own.

## Consequences

- Whoever has a `wm.kdl` with colours of their own sees no change. Whoever has none gets Glow's fade in place of i3's blue.
- The map of the workspace in the bar takes its shades from the border colours that `bach-wm` tells, so it follows without a change of its own.
- A shadow stays black in light, as shadows are.
- Tests: what the file names and what it leaves open, for the border, the glow and a rule, in dark and in light and after a switch back; other colours reach every window in the next round and move none; a saved `theme.kdl` is told by the thread.

## In plain words

The frames around windows now take their colours from your theme, and change within a second when you save `theme.kdl`. If your `wm.kdl` names colours, those stay. Take them out of the `border` line to let the theme decide.
