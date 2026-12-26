# 0133: A mirror draws the windows it copies

Status: Accepted

## Context

A monitor that mirrors another takes no spot on the desktop and shows the copied screen's picture, fitted between black bars, turned and flipped as the mirror itself is (ADR 0083, 0084, 0146). Since ADR 0132 every screen on the desktop draws the app windows that stand on it, but a mirror drew none: it showed only the copied place number.

## Decision

1. **A mirror draws the windows of the screen it copies.** It takes that screen's spot on the desktop and draws the app pictures relative to its corner, as that screen does.
2. **They go into the copied picture.** The rectangle the copied picture is fitted into (`counter::within`, the same one that places the copied number and its ground) is where the desktop spot is drawn: a desktop unit becomes the rectangle's width over the spot's width in pixels, the picture is mirrored inside the rectangle when the mirror is flipped, and the result is turned with the mirror.
3. **Nothing is drawn on the bars, and nothing from beyond the copied screen.** The drawn area is the copied rectangle, cut down to the copied spot's own size at that scale: the rectangle's sides are whole pixels, so on a fit bounded by the height the spot can end a fraction of a pixel before the rectangle does, and a window that starts just below the copied screen would otherwise show in the last row. Each app picture is cut at the edge of that area, so a window that reaches past the copied screen, onto its neighbour on the desktop, shows on the mirror only as far as the copied screen goes. On an ordinary screen the rectangle is the whole screen, so nothing changes there.
4. **The picture is shared as on any screen.** A mirror drawn by the same renderer as the screen it copies uses the same textures (ADR 0132 decision 3); nothing is uploaded twice.

## Consequences

- `wayland::Onto` gains `within`, the copied rectangle in the screen as seen, or none for a whole screen, and `shows` cuts each picture at it.
- `Onto::copying` builds a mirror's `Onto` from the copied picture and the copied spot; `State::windows_on` in `backend/tty.rs` finds a mirror's spot through the place it copies and uses it.
- Tests: a mirror draws a window inside the copied picture and nothing on the bars; a window reaching past the copied picture is cut at its edge, upright, turned and flipped; on a fit whose width is rounded, a subsurface that ends at the bottom of the copied screen is drawn and one that starts there is not; the GPU cuts it as the CPU does and draws nothing outside.
- The VM test's mirror run starts the test app once the mirror copies its screen, and `bachctl status` must say that both screens draw its window. A planted VM bug, "a mirror draws no app window", gives a mirror no windows and is caught there.

## In plain words

A monitor that copies another one showed only the copied screen's number. Now it shows that screen's app windows too, inside the copied picture, turned and flipped the way the copying monitor is. Nothing spills onto the black bars: a window that reaches past the copied screen is cut at its edge.
