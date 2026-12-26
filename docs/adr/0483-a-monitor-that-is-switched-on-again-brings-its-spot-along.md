# 0483: A monitor that is switched on again brings its spot along

Status: Accepted; replaces the second consequence of 0480

## Context

The settings window gives every lit monitor a position when it moves one, because Bach obeys positions only when they fit together (ADR 0086). When it switched a monitor off, it closed the gap and gave the others new positions, but the dark one kept its old one. When it switched the monitor on again, it asked for nothing but that. ADR 0480 took that as it was: Bach then arranges all monitors itself.

`bachctl status` on a laptop with two monitors showed what that leaves behind. Two monitors were kept at `x=0 y=0` and the laptop's panel at `x=1920`, while the panel stood at the left on the desk, from Bach's memory. Nothing overlapped, since Bach obeys none of such positions. But the kept positions and the desk said different things. With the one monitor unplugged the other two fit together again, Bach obeys them, and the panel jumps from the left to the right.

## Decision

1. **Whatever switches a monitor on gives it a spot, when positions are in force.** So does a monitor that stops copying another. The change names the positions of all, as every other change does.
2. **A monitor that goes dark or begins to copy keeps its spot in the same change.** Its position is named along with those of the others. The others move only as far as they must to touch, and are no longer counted from the corner of what is left. So when the dark one stood at an end, its old spot is still free.
3. **It comes back to that spot when the spot is free.** When the others closed the gap, it goes between them again, in the row or the column in which they stand. When they stand otherwise, it takes the nearest free spot.
4. **Its size may not be known.** Bach tells the scale it guessed only of a monitor that is lit. Then the window takes the old spot if some scale fits there, and otherwise the right end, where every size fits. If it was wrong about the scale, Bach arranges the monitors itself, as before.
5. **Every position is counted from where the settings count.** Bach looks only at distances. So a change of one monitor does not make the spot of a dark one wrong.
6. **A monitor that will copy another takes no spot.** One that was dark keeps its setting to copy. When the monitor it names is on the desk, switching it on asks for nothing else, so no gap opens for it. And when the monitor comes on that a lit one waits to copy, that one leaves the desk in the same change, unless the one that comes on asks to copy a monitor itself, since Bach copies no such monitor (ADR 0083).

## Consequences

- Nothing in Bach changes.
- Positions that clash from before stay as they are until the next change that names positions: moving a monitor and keeping that repairs them.
- Tests: three monitors in a row and in two rows, each switched off and on again, with a stand-in that obeys positions as Bach does and refuses those that do not fit; the positions from that laptop; a copy that shows its own picture again.

## In plain words

When you switched a monitor off and on again in the settings window, the window forgot to say where it belongs. Bach then put the monitors where it remembered them, and an old position stayed behind in the settings. Later, with a monitor unplugged, the others could change sides. Now a monitor comes back to where it stood.
