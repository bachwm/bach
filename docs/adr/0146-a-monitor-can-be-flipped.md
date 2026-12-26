# 0146: A monitor can be flipped

Status: Accepted

## Context

The roadmap's M3 lists rotation and reflection for each monitor. Rotation is the `turned` line (ADR 0056, 0057, 0081). Reflection was missing. A picture seen through a mirror, as on a teleprompter, or thrown from behind a screen by a projector, reaches the person with left and right swapped, unless the picture is swapped first. Wayland names the same thing in its output transforms: four turns, each with or without a flip.

## Decision

1. **An `output` block takes `flipped yes` or `flipped no`.** Two words without quotes, like the other settings of fixed words (ADR 0043). Without the line the monitor is not flipped. `bachctl output PLACE|NAME flipped yes|no` asks the same for a trial, and a kept flip survives a restart (ADR 0144, 0145).

2. **Flipped means left and right swap for the person who looks.** The picture is drawn as it is seen (ADR 0081 rule 1), mirrored left to right, and then laid onto the screen by its turn. So `flipped yes` with `turned right` is a mirror picture that stands upright for the person in front of a monitor on its side.

3. **A flip changes nothing on the desktop.** A flipped screen has the same size and the same spot as when it is not flipped. Only the drawing changes. As with a turn, Bach mirrors the picture itself when it draws, and the display is asked for nothing (ADR 0081 rule 2).

4. **A mirror is flipped by its own block.** A monitor that mirrors another shows that one's picture as it is before any flip, with its own flip and its own turn (ADR 0084). Flipping the monitor that is copied does not flip the copy.

5. **The display's part of Bach knows which screens are flipped before it lights them** (`Display::flipped`), as it knows the turns (ADR 0081 rule 3).

6. **What Bach says and records names the flip only when there is one.** "place 2 is the monitor ...: scale 1 (Bach's guess), turned right, flipped"; the last line says `turned right flipped`; the black box's look line says `turn Right flipped`. A monitor that is not flipped is said and recorded as before, word for word.

## Consequences

- `bach-config`: `flipped` and `flipped_written`. `bach-model`: `Setting::Flip`, `Kind::Flip`. `kept-changes` holds up to seven settings for each monitor.
- `bach-core`: `Wish.flipped`, `Look.flipped`, `adapter::flip_wished`, `Shown.flipped`; `counter::picture` mirrors each piece inside the room the picture has (inside the bars of a copy) before the turn.
- Applications are not flipped yet; nothing of theirs is shown on real screens. When they are, a flipped monitor's Wayland output gets the matching flipped transform.
- The VM test's second screen of the scale and turn run is also flipped: its line and the black box must say so. One bug is planted there: the flip is dropped when the settings are read. Whether the picture is mirrored the right way is checked by the counter's tests and by eye on a real monitor.

## In plain words

A monitor can now show its picture mirrored, left to right. That is useful when you look at the screen through a mirror, or when a projector shines on the back of a screen.

```
output "DEL-U2720Q-7XYZ" {
    flipped yes
}
```

- The number Bach draws then reads backwards on the screen, and the right way round in the mirror.
- It works together with `turned`: first the mirror, then the turn.
- `bachctl output DEL-U2720Q-7XYZ flipped yes` tries it for 15 seconds, like any other change.
- A monitor that copies another one is flipped only if its own block says so.
