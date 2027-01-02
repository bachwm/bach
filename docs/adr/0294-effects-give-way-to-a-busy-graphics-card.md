# 0294: Effects give way when the graphics card is late

Status: Accepted, partly superseded by 0658 (rules 3 and 4: all effects go and come back together, animations and blurs too) and by 0711 (what goes is a setting) and by 0757 (rule 4: while effects are left out, time without frames is calm)

## Context

Visual quality is the last of Bach's priorities (ADR 0013, priority 6), and the bach-wm roadmap says that Bach drops effects under load first. A shadow must never be the reason that a screen shows half its frames. Bach draws every frame whole, so an effect costs in every frame. The graphics card can also be busy with something else, such as a game or a video export, and then too the effects are what can go.

## Decision

1. **What counts as late.** Bach starts a frame when the screen has shown the last one. When the graphics card draws in time, the new frame is on the screen one refresh later. A frame is late when it takes more than one and a half refreshes, from the moment Bach starts to prepare it until the kernel says that it is shown. Frames the CPU draws, and frames that switch a screen to a mode, do not count.
2. **When something is dropped.** Bach counts the frames of all screens in windows of a second. A window is heavy when at least 3 frames and at least a tenth of all frames were late. After two heavy windows in a row Bach drops the next effect, so a hiccup drops nothing.
3. **In which order.** The dearest first. Today there is one step: shadows and glows. Blur, when it comes, goes before them: first real blur, then all blur. Corners, borders, opacity and dimming stay, because they cost little and a window without them looks broken. An effect is dropped only when some screen showed a frame with it in both of the heavy windows, and each frame counts only in the window in which it is shown, so a fullscreen window alone, or a glow of a window without the keyboard, drops nothing.
4. **When it comes back.** After 10 calm seconds in which frames were drawn, Bach draws the last dropped effect again. When that is too much within 10 seconds in which the effect was drawn, the next calm must be twice as long, up to 320 seconds. After 60 calm seconds in a row with the effect drawn it is 10 again; a second in which no screen draws the effect, such as with a fullscreen app, says nothing about it and starts that minute over. A second with fewer than 3 frames is neither calm nor heavy, and it ends a row of either kind that must be without a gap: the two heavy seconds and the 60 calm ones. When nothing is drawn for a while, the last second with frames before the pause still counts, and the pause ends those rows too. A graphics card that goes away takes the counting with it.
5. **For all screens at once.** The screens share one graphics card, so what is dropped is dropped on every screen.
6. **Bach says so.** `bachctl status` has a line `effects: degraded: shadows and glows are left out until the graphics card keeps up again`, and the black box records each change. Nothing is printed, because this is not a fault.
7. **Only with `--tty`.** The nested window belongs to another compositor, which decides when its frames are shown.

## Consequences

- `strain.rs` in `bach-core` holds the counting. It gets times and says what to draw, with no clock of its own, so its tests need no graphics card.
- The time ends when Bach hears of the shown frame. When Bach's own main loop is slow, that looks like a late frame. This is why one bad second is not enough.
- Dropping happens at once, without a fade.
- The numbers are a first guess. A run on a laptop at the end of W5 shows whether they fit.

## In plain words

When the graphics card has too much to do, Bach first gives up what is only pretty. If frames keep coming late for two seconds, the shadows and glows disappear, and after ten quiet seconds they come back. If that turns out to be too early, Bach waits longer the next time. `bachctl status` tells you when something is left out, so you do not have to look for a mistake in your settings.
