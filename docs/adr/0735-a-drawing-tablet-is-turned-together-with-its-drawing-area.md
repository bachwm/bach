# 0735: A drawing tablet is turned together with its drawing area

Status: Accepted

## Context

A tablet can lie in front of a person in four ways. ADR 0733 knows two of them, and the second only as `left-handed yes` in `config.kdl`. With a tablet that stands on its side, to draw a tall picture or because the desk is narrow, a person draws sideways.

What a person draws keeps its proportions (ADR 0730, rule 5). So a tablet on its side wants a tall drawing area, and with a wide one most of the tablet does nothing. The two have to change together, and whether they are right is seen on the screens with the pen in the hand, not in a file.

## Decision

1. **Bach holds the way in which the tablet lies beside the drawing area.** A program changes it over `bach-control 1` with `tablet turned upright|right|upside-down|left`, the words for a turned monitor. The word says where the tablet's own upper edge points. The state tells it as `turned`, and the sizes of the tablets stay those of a tablet that lies `upright`, as the mode of a monitor does.
2. **It counts at once, and the area and the turn are kept together.** `tablet keep` writes both down, `tablet revert` takes both back (ADR 0731, rules 2 and 3). A stroke that has begun goes on as it began (rule 7 there).
3. **A part turns with the tablet.** When the tablet goes onto one of its sides, or back, the part turns around its middle. It moves only as far as it must to stay on the monitor, and gets smaller only where the monitor has no room for it. Bach does that, so each program gets the same answer and a choice of the whole monitor needs no case of its own.
4. **The places turn, and with them the way the pen leans and its rotation,** before the tablet is laid over the area. Bach does it itself: libinput turns only by half, and only the tablets that the library libwacom lists as made for it.
5. **`bach-tablet` turns the tablet by a quarter with the button "Rotate" and the key R.** The small tablet in its bar stands as the real one does, with an arrow to its own upper edge, and the frames that a drag makes have the proportions of the tablet as it lies.
6. **The page "Pen tablet" offers the four ways,** with the names that the page "Displays" has for a monitor, and a picture of the tablet that turns too. A click is kept at once. So that page writes no file.
7. **The setting `left-handed` of the block `tablet` is gone.** No release had it, `upside-down` is the same, and with two places a rule would have to say which one wins.

## Considered

- **A setting `turned` in `config.kdl`.** It would count only once it is saved, while the area on the socket counts at once, so a frame in the picker and the tablet under the pen would not fit each other in between. Bach never writes that file either (ADR 0561).
- **Asking the program for the turned area.** Every program would have to turn a part in the same way and send both in the right order.

## Consequences

- `crates/bach-model/src/tablets.rs` turns a place and a part, `adapter/driver/tablets.rs` carries out the request, `wayland/pens.rs` turns what the pen says. The file with the kept changes has a line `tablet turned right` when the tablet does not lie `upright`.
- A part that had to get smaller does not grow back when the tablet is turned on. Escape brings the old one back in the picker.
- Left out: a way for each tablet of its own, as there is one area for all of them (ADR 0731, rule 9).
- **Tests.** Places, parts and the way a pen leans in all four ways; the request, the state and the file; `bach-tablet` against Bach's server, where the key R turns the frame; the page in three languages on both boards, and its request against Bach's Wayland server.

## In plain words

You can now lay your drawing tablet down as you like: on its side, or the other way round for the left hand. Press R in `bach-tablet`, or click "Rotate", until the small tablet in the bar lies like yours. The frame on your screen turns with it, and you can try it with the pen at once. The settings window offers the same four ways on the page "Pen tablet".
