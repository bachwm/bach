# 0655: A setting has one type, and the looks of a window are one record

Status: Accepted. Supersedes in part 0230.

## Context

RFC 0058, step 7. `bach-config` read `wm.kdl` into types of its own. `bach-wm-model` had a second set, because it was to have no dependency (ADR 0230), and `bach-wm` turned the one into the other: every key action, layout, rule, colour and length stood in the code twice, with a translation between them. In `bach-model` the looks that the window manager gives a window stood in eight tables, each filled, cleaned and asked for by itself. A new look had to be added at all these places.

## Decision

1. **`bach-wm-model` uses the types of `bach-config`** and depends on it, on nothing else. Both stay pure: no I/O, no Wayland. `bach-config` still depends on nothing.
2. **`bach-wm` only fills in what a file leaves out,** such as the length of an animation, and turns the keys into the table that the window manager looks them up in. It copies no value into an equal one.
3. **That a program starts while the session is locked is part of the action:** `RunWhileLocked`, beside `Run`. Before, it was a mark beside every action, which only `run` could have. In `wm.kdl` it is still written `while-locked=yes`.
4. **A window has one record `Looks` in `bach-model`:** border, corners, shadow, glow, opacity, dimming and blur. The rounds fill it, the layout holds it, and the drawing reads it.

## Consequences

- A new key action is added where it is read and where it is done. A new look is one field, and the wish and the request that bring it.
- The settings files, their templates and the protocol stay as they are.
- A change of the types in `bach-config` can now touch the rules of the window manager. The compiler shows where.

## In plain words

What you write in `wm.kdl` was kept in the code twice, in two forms that meant the same, with code between them that copied one into the other. Now it is kept once. The same goes for how a window looks: what stood in eight lists is one record for each window.

For you nothing changes. Bach has about 500 lines less, and a new setting is added at fewer places.
