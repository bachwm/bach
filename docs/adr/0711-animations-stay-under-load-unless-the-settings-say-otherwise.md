# 0711: Animations stay under load, unless the settings say otherwise

Status: Accepted. Supersedes in part 0294, 0330 and 0658.

## Context

When frames keep coming late, Bach leaves out animations, blurs, shadows and glows together (ADR 0658). On a laptop under heavy load this happened six times in nine minutes, for 10 to 49 seconds each. Windows that glide one minute and jump the next look like a fault, and nothing on the screen says that it is intended. A missing shadow is hardly noticed.

An animation is worked out from the time that passed (ADR 0330). A late frame skips a part of the way, and the motion still ends on time. Blurs, shadows and glows cost in every frame that draws them, an animation only while something moves.

How much smoothness somebody gives for looks is a matter of taste and of the computer.

## Decision

1. **`under-load` in `config.kdl` says what goes when frames are late:**
   - `keep-animations`, the default: blurs, shadows and glows go, animations stay.
   - `drop-effects`: animations go as well, as ADR 0658 had it.
   - `keep-all`: nothing goes.
2. **What goes still goes together and comes back together,** and what counts as late, heavy and calm stays as in ADR 0294 and 0658. None of those numbers is a setting.
3. **Only a frame with something that can go counts as a frame with effects.** With `keep-animations` a second in which windows moved, without a blur, shadow or glow on the screen, drops nothing.
4. **A change of the setting counts at once.** Everything is drawn again and the counting starts anew.
5. **`bachctl status` and the black box name what is left out,** with or without the animations.

It is in `config.kdl` and not in `wm.kdl`, because the compositor decides it, whichever window manager runs.

## Consequences

- On a computer that is really too slow, animations now show fewer frames where they were left out before. `drop-effects` brings the old behaviour back.
- An animation draws the whole screen in each frame (ADR 0411), so it can delay the return of the other effects for as long as something moves.
- A window that is closing just when the effects go takes its shadow and the blur of the wallpaper along until it is gone, two seconds at most. Leaving them out would need code for a moment that hardly anybody sees.
- The time of a frame also contains what Bach waits for the processor. Bach cannot tell that from a late graphics card, and this decision does not change it.

## In plain words

When the computer is very busy, Bach gives up some of what is only pretty. Until now windows also stopped gliding, which looked broken. Now they go on gliding, and only blurs, shadows and glows go for a while. One line in the settings file brings the old way back, or tells Bach to give up nothing.
