# 0755: Bach draws one picture ahead where drawing and carrying do not fit into a refresh

Status: Accepted. Follows ADR 0753, whose point 10 left this to measurements. ADR 0754 makes the carrying itself shorter. Rule 3 is superseded by 0757 (only the main loop's own time counts).

## Context

On a laptop whose Intel chip draws and whose NVIDIA chip shows a 4K monitor at 60 Hz, a full-screen animation ran at 25 to 30 pictures a second. One picture took 9.7 ms to draw and read out, 4.6 ms to take into main memory and 19.7 ms to carry into the other card, 34 ms in all. Bach did these one after the other and began the next picture when the last one was shown.

The main loop and the thread `bach-card` each need less than a refresh or little more for their part. So they can work at the same time, on two pictures.

## Decision

1. **The next picture is drawn and taken in while the last one is still carried or waits for its refresh.** It is then kept on the main loop, and the thread gets it when the last one is shown. So the thread still has one picture of a screen at a time, and its rules for the lock stay as they are.
2. **Only where it is needed.** `draws_ahead` in `bach-model` answers from the average times of that screen: when drawing, taking in and carrying together need more than 7/8 of a refresh. A picture that waits is older when it is shown, by up to one refresh.
3. **Never when Bach's own part takes more than 20 ms.** The main loop would then do nothing but draw, and apps and `bachctl` would wait.
4. **A second copy in main memory.** The thread still reads the first. Each copy knows the last picture it got, and takes in what changed since then. The second one is made when a screen first draws ahead, 33 MB for 4K, and is freed with the screen.
5. **A kept picture is thrown away** when the session was locked after it was drawn, when the picture before it was not shown, or when the screens are not Bach's.
6. `bachctl status` says "drawn one picture ahead". Such a picture counts as late when one of the two halves takes longer than a refresh, not their sum.

## Consequences

- With the times above and a copy of 11.5 ms, as a plain test on that laptop measured it, 60 pictures a second are possible for one such monitor. Whether it is reached has to be measured.
- Two large monitors on the second card share its thread. Their copies together have to fit into a refresh, so for them this may not be enough. The next step would then be that the showing card copies (ADR 0754).
- Left out: more than one picture ahead.

## In plain words

To show a picture on the second graphics chip, Bach first draws it and then carries it over. Until now it waited until a picture was on the monitor before it began the next. That is like one person who cooks and serves: the kitchen stands still while the plates are carried. Now the next picture is drawn while the last one is on its way. That happens only when one after the other would be too slow, because such a picture is shown a moment later.
