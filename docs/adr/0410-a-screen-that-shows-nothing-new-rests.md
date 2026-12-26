# 0410: A screen that shows nothing new rests

Status: Accepted

## Context

Bach drew every lit screen anew at every refresh, 60 times a second at 60 Hz, also when nothing on it had changed. On a laptop with three screens and a still desktop this took 28 % of one processor core and kept the graphics card busy for a third of the time; Hyprland took 8 % and 1.6 % (2026-12-23, `scripts/compare.py`). A card that is always at work never sleeps, which costs battery and warmth, and less of it is left when something does move.

Constant drawing also had a use. A frame that never completes is how Bach notices a screen that stopped working (ADR 0101), and apps hear from each frame when to draw (ADR 0299).

There are two ways to know that nothing changed. Other compositors have each part of the program mark what it changed. A mark that is forgotten somewhere leaves an old picture on the screen, and nothing notices. Bach already puts together, for every frame, a full list of what is to be drawn and where. Two such lists can be compared.

## Decision

1. **Bach compares what a screen should show with what it drew last.** The list holds every picture with its place, size, cut, corners, border, shadow, glow, blur, opacity and dimming, the pointer, the ground, the padlock and its strength, and whether the session is locked. A picture an app gives counts by its number, which is new with each picture, also when the app gives the same buffer again. When nothing differs, no frame is drawn: the screen rests. What lies wholly beside a screen is left out of its list, with a border or a shadow counted as far as it reaches, so the pointer or a video on one monitor does not wake another. A picture that is on its way, or that belongs to a window that closed, stays in the list wherever it is. The comparison names every field of a picture, so that a new one cannot be left out without the compiler refusing.
2. **A resting screen is looked at every 16 ms** by the timer that Bach has anyway, and at once, at the end of the turn of the main loop, after an app, the window manager, a keyboard or a mouse said something. So a key or a click is shown as early as before, and what changes with time alone, such as the padlock that appears, at most 16 ms late. An animated pointer changes more often than that, and a fast monitor shows more than one picture in that time. So Bach works out when its next picture is due, and a timer looks again just then, but only for a screen that any of the pointer's pictures reaches.
3. **These never rest:** a screen while a window, a workspace or a colour is on its way anywhere, a screen that shows Bach's own numbers with the frame counter, a screen that is being recorded and has a picture to hand over, a screen with a surface whose app began to wait, after the last frame, to hear when its picture was seen (ADR 0413), because only a frame can answer that, and every screen while effects are left out because the card was late (ADR 0294), since only frames can show that the card keeps up again.
4. **Every 10 seconds a resting screen is drawn once all the same.** This is the sign of life: a screen that stopped working while it rested is noticed then, by the rules of ADR 0101 and 0107. The kernel tells of an unplugged monitor by itself, as before.
5. **Only a frame that reached the screen counts as drawn.** After a frame that failed, was thrown away or came back as busy, after a mode was set, after the screen was black, and after a restart of the graphics driver, the screen is drawn whatever the comparison says.
6. **Apps on a resting screen are asked to draw at the pace of that screen,** as if it had been drawn: once for each refresh, counted from the last frame, however often Bach looks. When the next refresh comes before the next look, the same timer looks again just then, but only while an app on that screen waits for its sign. An app that asks for a sign and changes nothing goes on getting it (ADR 0299).
7. **The time a screen rested is no missed refresh.** The count of ADR 0300 begins anew with the first frame after the rest. When that frame reaches the screen later than one refresh after Bach began to draw it, the lateness counts. The time at which it reached the screen is the kernel's (ADR 0413), or Bach's own when the driver gives none.
8. **An app that waits in vain keeps no screen awake.** A picture that the renderer refuses is in the list, but no frame shows it, so its app is not told that its picture was seen (ADR 0413, rule 3). Bach draws one frame for each app that begins to wait, not one after the other. When the app gives a picture that can be drawn, the list differs and the screen is drawn for that reason. Each screen that shows the surface tries once for itself, also while a frame of another screen is on its way, and the first frame that reaches its screen answers.

This replaces the sentence of ADR 0300 that Bach draws at each refresh whether an app has something new or not. The nested window draws as before.

## Consequences

- A still desktop costs the look, not the drawing. A look at four plain windows took 3 microseconds in a release build (2026-12-23, on a cloud machine). A mouse that reports 1,000 times a second makes Bach look at each other resting screen as often, which is then less than one percent of a core.
- The whole screen is still drawn for a small change. Drawing only the part that changed is the next step and has a decision of its own.
- A blinking cursor in a terminal costs two frames a second, a clock with seconds one.
- A window that lies wholly behind another one and goes on giving new pictures still has its screen drawn, because the list names it. Leaving it out of the list is possible later.
- `bachctl status` shows frame counts that stand still. Tests that waited for them to rise now wait for what the frame shows.
- A screen that stops working while nothing changes on it is noticed up to 10 seconds later than before. Nobody could see a difference in that time, because the picture was the same.
- A random test does what apps do, 400 steps long, and checks that whenever two lists are equal the drawn pixels are equal too. The VM test checks that a screen with a still window is drawn at most twice in 2 seconds, that it is drawn again when a bar appears, and that an app which asks when its picture was seen, without giving a new one, is answered long before the next sign of life. Two planted bugs take the rest away and forget the app that waits.

## In plain words

Bach painted the same picture again and again, 60 times a second on every monitor, even when nothing moved. Now it first compares the new picture's description with the last one and paints only when they differ. A monitor on which nothing happens is painted once every ten seconds, so that Bach still notices when one breaks. That leaves the graphics card asleep most of the time and saves battery.
