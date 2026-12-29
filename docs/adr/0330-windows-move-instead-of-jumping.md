# 0330: Windows move instead of jumping

Status: Accepted; a spring keeps its speed (rule 4) only while it goes on at the same pace, and the limit of rule 7 holds in each frame (0331); partly superseded by 0337 (a resized window's picture is not stretched any more); animations go and come back with the other effects (0658) only when the settings say so (0711)

## Context

W6 of `docs/bach-wm-roadmap.md` brings motion: `bach-wm` says how each kind of change moves, Bach draws it on its own frames, the committed layout is always the destination, and any trouble jumps to it. The kinds are a fixed list: open, close, move and resize, workspace switch, fade and border colour. This ADR settles what all of them share and builds the first, moving and resizing. The others follow in ADRs of their own.

Two facts shape it. Bach draws every frame whole and draws all the time, so motion needs no timer and no list of what changed. And an app that is asked for another size gives its new picture before the window manager's round is shown, so for a moment the new picture lies in the old place.

## Options considered

Who works out each frame:

- **The window manager moves windows itself**, a render round per frame. A round trip per frame, and a slow or dead window manager leaves a window halfway. The roadmap rules it out.
- **Bach does, from a pace the window manager gives once.** Chosen.

What moves:

- **The window itself**, so that the pointer, the outputs and the apps follow the motion. Every rule about where windows stand would then have to know about time. Rejected.
- **Only the picture.** Chosen.

What a resized window shows on the way:

- **Its old picture, faded into the new one.** Hyprland and niri do this. It needs a copy of the old picture for each resize. Left out for now; the copy comes with closing windows, and this can be looked at again then.
- **Its new picture, stretched to the frame of the moment.** Chosen. The text is a little squeezed for some hundredths of a second.

## Decision

1. **Three requests on `bach_wm_v1`**, all render wishes: `animate_with_spring(animation, duration, bounce)` (opcode 11), `animate_with_curve(animation, duration, x1, y1, x2, y2)` (12) and `do_not_animate(animation)` (13). `animation` names the kind; so far there is only `move`. A kind that does not exist or a number out of its bounds is the error `invalid_animation` (16). Every kind starts without animation, so a window manager that says nothing gets no motion, and all of it ends with the window manager.
2. **Springs and curves.** A spring has a duration of 1 to 2000 milliseconds, one swing of it, and a bounce of 0 to 50 percent, how much it is short of critical damping. A curve is a cubic Bezier curve as in CSS, with its points in thousandths, and takes exactly its duration. Both are worked out from the time that passed, never step by step, so a late frame shows the right place and nothing adds up.
3. **Only the picture takes its time.** When a round is shown, the window stands at its new place for the pointer, the outputs, the apps, the window manager and safe mode. What is drawn starts at the old place and ends exactly at the new one.
4. **A change on the way starts from what is seen.** A spring also keeps its speed, a curve starts anew.
5. **A resized window stays in its old frame until its round is shown**, though its app has drawn already, and then grows or shrinks to the new one. An app that answers after the round still gets its motion, unless that round jumped or the window covered a whole screen before it, and each answer belongs to the round that asked, told by the number of the request the app answers: it moves or jumps as that round did and takes nothing from the next. A round whose move jumped counts as one that jumped, also when it jumped because the window was seen on no screen just then. At most 16 requests of a window wait for their answers, twice as many as an app may leave unacknowledged, and of those that Bach has not sent yet only the newest. Only the size an app gives as its answer grows or shrinks slowly. A size it takes by itself is there at once, also when it answered just before, whether the round is shown yet or not; when the round also moves the window, the window goes to its new place at that size.
6. **What goes along.** Border, corners, shadow, glow and blur are drawn for the frame of the moment and keep their own sizes. Until its round is shown, a resized window also keeps the looks of its old size, its corners and shadow or the lack of them on a whole screen. The parts of a stretched window are placed on the pixels of that frame together, so parts that touch still touch, and what is hidden behind an opaque part stays left out. A menu goes along with its window and is not stretched.
7. **It jumps** for a window that covers a whole screen before or after, also when it hangs over that screen's edges, for one that comes from or goes off every screen, or is seen on none at that moment, for one that is seen more than twice as wide or as high as both its old and its new size, when the lit screens change and in the round that tells the window manager so, while the pointer drags, while the session is locked, when the window manager goes, and as long as the CPU draws any screen. The nested window always jumps.
8. **It gives way first.** Motion is the first step of ADR 0294's order, before real blur: after two heavy seconds, of which at least one showed a frame with a moving window, every window jumps on every screen until the graphics card has kept up for a while. One second is enough here, unlike for the effects that stand still, because a motion is short and seldom fills two. For the same reason a second in which nothing moved does not start the 60 calm seconds of its return over; it is only not counted. Motion comes back last, and `bachctl status` says `animations` among what is left out. The step is passed over when the window manager asks for no motion. A frame counts only for the screen that showed the moving window in it, and only when the renderer drew one of its pictures. A menu that stands still while its window grows is no motion.
9. **A frame that fails ends it.** When a screen's frame fails or is not done in time, every window that moves stands at its place in the next frame. The next change moves again.
10. **The rules are pure**, in `bach-model`'s `motion`, fed with the time. `bach-core` only maps pictures from the frame where a window stands to the frame where it is seen.
11. **`wm.kdl`** gets `motion full|off`, one switch for everything, and a block `animations { move spring ms=300 bounce=10; }`, where a kind takes `spring`, `curve` or `off`. The default is that spring: 300 milliseconds with a small bounce, in place of the overshooting curve that Hyprland setups often have, which `move curve` gives.

## Consequences

- The picture and the pointer disagree for as long as the motion lasts: a click goes to the window that will be there. This is what Hyprland does too, and it lets a person work faster than the picture.
- A stretched picture is not pixel for pixel until the window arrives.
- Workspace switches still jump: a window that was hidden has no earlier frame.
- A window manager that asks for motion cannot see how far it is, and needs no answer when it ends.

## In plain words

Until now a window that got another place or size was there at once. Now it glides there, in about a third of a second, with a tiny bounce. Only the picture glides: the window already is at its new place, so you can click and type there right away, and if `bach-wm` crashes in the middle, every window simply stands where it belongs. You can choose another speed, another kind of motion, or none, in `wm.kdl`. When you drag a window with the mouse it still follows your hand directly.
