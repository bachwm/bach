# 0412: A part of a stretched window counts too

Status: Accepted

## Context

ADR 0301 has Bach copy only the part of a picture that an app says it changed. It made an exception: when the app names that part in units of the window and the window is stretched, Bach copied the whole picture. The reasoning was that apps which stretch their windows name parts in pixels of the picture instead.

That is wrong for Chrome and for every app built on it, such as Slack, VS Code or the Claude desktop app. On a screen whose scale is not 1 they tell Bach how big their picture is to be shown (ADR 0241), which is a stretched window, and go on naming parts in units of the window. So on a 4K screen with a scale each blinking cursor had Bach copy 33 MB while its main loop stood still, whenever such an app draws without the graphics card.

This fits what a laptop showed on 2026-12-23, after ADR 0301 was on it: 104,978 pictures of 20 MB on average, up to 58 GB in one minute, and 1,997 copies that took 8 ms or longer.

## Decision

1. **A part named in units of a stretched window is turned into pixels of the picture.** The size the app wants to be shown and the size of the picture give the factor for each direction.
2. **One unit more counts on each side, and the result is rounded outward.** An app on a scaled screen rounds its size to whole units, so its factor and the one Bach works out differ a little. The difference is always less than one unit.
3. **When a part lies wholly to the right of the window or below it, the whole picture counts.** With the same rounding, the last column of pixels can belong to a unit that the window no longer has. A part to the left or above is no part of the picture and is left out, as before: nothing is rounded to less than zero. When an app named more than 16 parts, Bach has only the one rectangle around them (ADR 0301), and then the rule asks where the one nearest to the first corner lies, as in ADR 0301.
4. **The whole picture still counts** for a window that is turned or cropped, and when the app names a part of a stretched window without giving a picture with it, because the factor is not known then.

This replaces what rule 3 of ADR 0301 says about a stretched surface. The rest of ADR 0301 stands.

## Consequences

- Measured with Chrome drawing without the graphics card, on a screen of 3840 by 2160 at scale 1.5, with Mesa's software renderer, two seconds each (a cloud machine, 2026-12-23): a square of 30 by 30 units that changes its colour had 1,228 MB copied in 548 ms before and 31 MB in 10 ms after. A chat to which words are added went from 608 ms to 10 ms, and to 14 ms when its page also moves up now and then.
- A page that scrolls changes nearly all of its window. It costs as much as before. Only drawing with the graphics card helps there (ADR 0245), or a copy that does not hold up the main loop, which is a decision of its own.
- X11 apps on a scaled screen gain as well when their picture comes stretched.
- Tests: the numbers of the rule; 20,000 random parts of pictures at scales from 1 to 3, named as such an app names them, of which no pixel may be left out; and the random app of ADR 0301, which now also draws into stretched windows and must look as if each picture had been copied whole.
- Not checked: a real graphics card.

## In plain words

An app like Chrome tells Bach "only this little square changed". On a screen with a scale Bach did not understand the answer, because it was given in window units and not in pixels, and copied the whole window to be safe. On a 4K monitor that is 33 MB for a blinking cursor, and everything waits while it is copied. Now Bach converts the units and copies only the square and a thin rim around it.
