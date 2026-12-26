# 0480: The settings window is a program of its own, and its rules come first

Status: Accepted; rule 5 replaced by rule 6 of 0481, the consequence about a monitor that is switched on again by 0483

## Context

The look of a window for the monitors was chosen from mockups. RFC 0056 gave every program what such a window needs: the state of the monitors (ADR 0401), word of each change (ADR 0402), and changes that are tried for 15 seconds (ADR 0403). By ADR 0400 Bach's own window may use only that.

The window comes in steps: its rules, its drawing, the window itself, and a run against the real Bach in a VM. This record is about the first step.

`docs/interfaces.md` left two things open that such a window needs. It did not say how large a monitor is on the desktop, so a program could not work out where its neighbours have to stand after a change. And it did not say when Bach obeys positions.

## Decision

1. **The new crate `bach-settings` holds the settings window.** A crash in it touches no screen, and somebody else's program can take its place. It depends on no other crate of Bach that knows the compositor.
2. **Its rules are pure code, apart from the window and the connection.** `told` reads the state, `desk` arranges the monitors, `asked` turns one wish of the person into the lines of one change, `words` says things for people. `serde_json` reads the JSON, as in `bach-map`.
3. **A state that lacks something the interface promises is not used at all.** Names and values that a later Bach may add do no harm.
4. **A monitor can be dropped anywhere, and lands where Bach takes it.** Bach wants monitors that touch along a side and do not overlap (ADR 0050). So a dropped one goes to the nearest such spot beside the others. Near the edge or the middle of its neighbour it lines up with that. One that would only touch a corner shares at least a quarter of the side; one that shares less already may stay so. The others stay where they are, unless the one that was moved had joined them; then they close the gap.
5. **"Move left" and "Move right" swap a monitor with its neighbour.** They work while the monitors stand in a row. A row stays a row: only as much height changes as they need to touch. When some stand above others there is no single neighbour, and dragging is the way.
6. **Moving one monitor gives all of them a position.** Bach obeys positions only when they fit together, so the change names them all.
7. **A change of size brings new positions along only when positions are in force already.** Otherwise Bach arranges the monitors itself, as it did before, and the window does not take that over by the way.
8. **The window does not ask for what cannot be:** the last lit screen and a copied one stay on, and a monitor copies only one that shows its own picture. It asks for a resolution together with a refresh rate: the best mode of the monitor when that has the size, otherwise the fastest of that size, as Bach chooses too (ADR 0086).
9. **Whatever is on trial is named,** also a setting this program does not know, and also when another program tried it. `docs/interfaces.md` asks for that, because a person must not keep what they were never shown.
10. **`docs/interfaces.md` now says** how large a monitor is on the desktop, when positions are obeyed, and that a monitor's best mode comes first in its list. Nothing in Bach changes for it.

## Consequences

- There is nothing to see yet. The drawing comes next.
- When a monitor is switched on again and its old position no longer fits, Bach arranges all of them itself, as it does today.
- Monitors are called "Dell S3221QS" and not `DEL-S3221QS-ABC1`, for two dozen makers. The full name stands beside it. Two that would be called the same are told apart by their sockets.
- Tests: the example state of `docs/interfaces.md` is read; each wish in the words of the interface; what is refused; 4,000 random moves, after each of which the monitors stand as Bach wants them.

## In plain words

This is the brain of the settings window, without the window. It knows what Bach says about your monitors and how to ask for a change. When you drag a monitor somewhere, it finds the nearest place where Bach can really put it, and lines it up with its neighbour. When a monitor gets larger or smaller, the others move over. The next step draws the window.
