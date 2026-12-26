# 0051: The driver arranges the real screens and says when a set has settled

Status: Accepted

## Context

ADR 0050 decided where each screen sits on the desktop and that Bach remembers the arrangement of every set of monitors. That is pure code in `bach-model`: `layout::Layouts` knows no hardware, no clock and no places. ADR 0050 rule 8 left three things to `bach-core`: telling the arrangement which screens take part, choosing between its two ways to arrange while a monitor is held, and telling it when a set has settled and may be remembered.

ADR 0011 rules 2 and 3 already say when: a layout Bach chose is saved only once the set has stayed unchanged for the grace period, never with a monitor whose name may still come, and while a monitor is held nothing that is lit is moved to make a remembered layout.

Keeping the memory on disk is the next PR, with its own record. Until then Bach starts every run with an empty memory.

## Decision

1. **Who takes part.** The driver lists the screens that take part (ADR 0050 rule 3). A monitor joins when the output model shows a picture on it, with the size of its mode. The driver writes down the place and the size at the two moments that can make a place show a picture: when a command that lights a screen has succeeded, and when a look for monitors has been answered (a look can find another monitor in a socket that stays lit, which is a new place with a picture and no command). It does not wait until it next arranges: a switch to another VT or a sleep can come first and darken the screen, and a screen that has shown a picture takes part all the same. What is written down is kept until the place is given up (ADR 0028), which is when the screen leaves the list. Who the monitor is, the list takes from the place itself every time, never from what was written down, so a name that arrived later is not lost when the monitor goes away. So a monitor that blinks away, a sleep, a switch to another VT, or the display being taken away leaves the list as it is. When the list changed, the arrangement is asked again and the display hears the new spots.

2. **A burst is one change.** The list is looked at only after a turn of the event loop in which no command was carried out. A dock's screens are lit one command after the other, a turn each. Arranged one at a time, each would be a newcomer beside the others, and a layout Bach remembers for part of them could never take its place (ADR 0050 rule 4). The clock is no exception: when it gives a place up, the driver asks for a turn and arranges there, never from the timer itself, because the timer can fall between two screens of a dock.

3. **While a monitor is held, the memory waits** (ADR 0011 rule 3, ADR 0050 rule 6). A place is held while its monitor is away and the place is still kept for it. While any screen on the list is held, the driver arranges with `Layouts::arrange_around`. When the last hold ends, by a return or by the end of the grace period, it arranges the ordinary way once more, also when the list is the same as before.

4. **When a set is remembered** (ADR 0011 rule 2). The driver notes the time whenever it asks the arrangement. Once the grace period has passed since then, and no screen on the list is held, and none has a temporary identity, it calls `Layouts::remember` once. The display hears the memory when that changed it.

   Bach remembers only while it owes nothing: no turn of the event loop is owed, and no look for monitors is under way. Everything that can change the list asks for a turn: a notice from the kernel, the answer to a look, a command that was carried out, a place the clock gave up, a pause, a sleep, a wake-up, a card that went away or came. The turn that carries out no command arranges before it remembers. So what is remembered is always the list as it was arranged, with nothing known to be newer: never a name, or a lack of one, that a look has already replaced, never a set from before a notice that no look has followed up yet, and never the set from before the card went away until a look has shown what is there now. A screen that is dark for the moment keeps its spot and has the name its place has now.

   The timer looks at the clocks for a sleep nobody announced (ADR 0020) before it remembers. Such a sleep holds every place until the next look, so the set from before it is not remembered on the way out of it.

   A temporary identity is a place without a name whose name may still come (ADR 0038). `Place::temporary` in `bach-model` says so, and the places themselves use the same test to decide whether a late name is still adopted, so the two cannot drift apart: the monitor is there, and its time is not over, or the place was frozen with the name still awaited. A monitor that never tells its name is remembered by its socket once that time is over.

5. **The last line Bach prints tells the desktop.** `desktop: 2 at 0,0 1920x1080, 1 at 1920,0 1280x720`, from left to right, or `desktop: empty`; at most as many places as the line names elsewhere. When Bach stops, the driver arranges one last time, so a screen that was lit just before the stop is in that line. It remembers nothing at that moment: the stop can be the first thing Bach hears after a sleep nobody announced, and rule 4's conditions are only looked at by a turn and by the timer, which both read the clocks first. Nothing else shows the spots yet: the picture on each screen is the same as before.

6. **When a monitor is lit does not change.** ADR 0011 rule 3 also says that new monitors are collected for a moment before the desktop changes, and that one arriving during a hold waits for that hold. Neither is built yet: Bach still lights a monitor as soon as it sees it. What this record adds is where such a monitor stands: lit while a hold runs, it goes to the right and moves nobody, and the remembered layout comes when the last hold has ended.

7. **`bach-core` does nothing else with the spots and the memory yet.** The display is told both, and the real one ignores both for now. The next PR writes the memory to a file and reads it at the start. Windows, the pointer and the outputs that applications see use the spots in later milestones.

## Consequences

- A monitor that comes back after its place was given up gets its old spot within one run, because the set is one Bach remembers. Before this, "new screens go to the right" would have put it last.
- The grace period now also decides when an arrangement is remembered.
- The output model's own `Published.x`, M1's stand-in that puts lit screens in a row by connector, is no longer what `bach-core` goes by. It stays until the model's tests that use it are moved to the arrangement; that is a later, separate change.
- The VM test's third run plugs a second screen in after the first has its place, and checks in the last line that the second sits to the right of the first: the first at the corner, the second's left edge at the first one's right edge, tops in line. Arranged afresh, the two would stand in the order of their connectors, which is the other way round.
- `vm/planted-bugs.toml` gains "a screen that is plugged in later is arranged afresh with the one that stood".
- Tests in `bach-core`: every screen that shows a picture gets a spot; a blip leaves the spot empty and moves nobody; a place given up closes the gap; the display taken away changes nothing; a monitor without a picture has no spot; a monitor that comes back after its place was given up gets its old spot; a set from an earlier run comes back as it was; a set is remembered once it stood still for the grace period, a change starts the wait again, not while a monitor of it is away, not while a name may still come, by its sockets when no name comes, and not while the display is taken away; while a monitor is away, a dock Bach remembers moves nothing that stands, and takes its remembered layout when the monitor is back or given up; a place given up while another monitor is still away closes the gap only, and the remembered layout of what is left comes when that one is back; with nobody away the remembered layout places newcomers at once; a set used again counts as used last; a screen lit just before the stop has its spot in the end; a name that arrives by a scan is not remembered as no name when the timer runs before the next turn; a screen that is dark when its name arrives is remembered by that name; a place given up between the two screens of a dock does not split a pair Bach remembers; a screen lit just before the display is taken away keeps its spot while its place is held; a set is not remembered between the loss of the card and the next look; a sleep nobody announced is noticed before a set is remembered; a monitor swapped in a lit socket just before the display is taken away keeps its spot; a dark screen that is unplugged keeps the name its place has; a set is not remembered at the stop.
- Tests in `bach-model`: a place is temporary only while its name may still come, and not while its monitor is away. `crates/bach-test/planted-bugs.toml` gains three bugs for it.
- Not covered in the VM: holds and remembering. The imaginary screens have no names, and nothing of the memory can be seen from outside until the next PR writes it to a file.

## In plain words

The last PR worked out where each screen sits on the desktop. This one connects that to the real screens.

Say your laptop is on the left and a monitor on the right.

- A monitor that blinks away moves nobody. While its place is held, its spot stays empty. The same goes for sleep and for a switch to another text console.
- A monitor that comes back later gets its old spot, not the far right.
- A dock with two monitors is one change, not two. Bach waits until both are lit and then places them together.
- Bach takes an arrangement into its memory only when the group has stood still for the grace period (3 seconds unless your settings say otherwise), and never while a monitor is away or has not told its name yet.

The memory does not survive a restart yet. That is the next PR.

You cannot see the positions on the screens themselves, because nothing spans two screens yet. Bach prints them in its last line, for example `desktop: 2 at 0,0 1920x1080, 1 at 1920,0 1280x720`, and the VM test checks them there.
