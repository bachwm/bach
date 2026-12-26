# 0300: Bach counts what can make the picture jerk

Status: Accepted

## Context

On a laptop with a 4K monitor the picture jerked (2026-12-23). Bach's log of that run said little about it: how many frames each screen drew, and three times that the graphics card was late. The first cause was that each screen threw away the pictures the other screens show, so that Bach copied about 50 MB to the card again at every refresh. The second was that apps drew by another clock than the monitors (ADR 0299). Both were found by reading the code and by counting frames in the log by hand. Nothing in Bach would have shown them, and nothing would show the next cause.

The watchdog (ADR 0109) notices a main loop that stands still for a second. A picture jerks when the loop is busy for 16 ms.

## Decision

1. **Bach counts the refreshes without a new picture.** The kernel gives each finished frame the number of the monitor's refresh that showed it. A monitor that shows a new picture at each refresh has numbers without gaps. Each missing number is one refresh that showed the old picture again. A frame that switches the monitor on or to another mode starts the count anew, however late it is shown, and a gap of more than 240 refreshes is a pause and not counted, such as a stay on another console.
2. **Bach counts its own long work.** Each piece of work that the watchdog has a name for is timed. One that takes 8 ms or longer, half a refresh at 60 Hz, is counted under its name, with the longest time. Work inside other work counts only for itself, so each name says where the time went. Copying what apps drew has a name of its own, and all the copying for one frame counts as one piece.
3. **Bach counts the pictures it copies to where it draws from,** and their size. A picture that lies in the card's memory is not copied and not counted, and neither is the arrow that Bach draws itself.
4. **`bachctl status` says all three,** since Bach started and for each lit screen since it was lit, by the number of its place.
5. **The black box gets one line a minute,** with the numbers of that time only, and one when Bach stops. The line says how long that time was. The minutes go on while Bach draws nothing, on another console for instance, and a screen that went away is told with what it missed before. A minute without a missed refresh and without long work writes nothing. The line names places and kinds of work, no monitor and no app.
6. **Nothing follows from the numbers.** Leaving effects out when the card is late stays the task of ADR 0294.

## Consequences

- After a run that jerked, the log says when, on which screen, and what Bach was doing for too long.
- An app that draws slowly does not show up here. Bach draws at each refresh whether an app has something new or not.
- Work that has no name in the watchdog is not timed. A missed refresh without any long work beside it points there, or at the graphics card.
- Timing costs two looks at the clock for each piece of work.
- The VM test shows a bar that never changes on one of two screens. Its picture must be counted when it is copied first, and must not be copied once more in a second in which both screens draw. A planted bug takes that away.

## In plain words

When the picture on a monitor jerks, that is because the monitor showed the same picture twice. Bach now counts how often that happens on each monitor. It also notes each time it was busy for too long with one thing, and how much it had to copy. `bachctl status` shows these numbers, and once a minute they go into Bach's log when something was not smooth. So the next time something jerks, the log says where to look.
