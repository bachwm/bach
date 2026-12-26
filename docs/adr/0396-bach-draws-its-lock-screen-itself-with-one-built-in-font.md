# 0396: Bach draws its lock screen itself, with one built-in font

Status: Accepted

## Context

RFC 0055 gives Bach a lock screen and a login screen that share one look: the person's own wallpaper, blurred, a large clock and one glowing password field. The look was chosen from mockups, and small drawing code of our own over a toolkit. The RFC names `tiny-skia` for shapes and `cosmic-text` for text.

This record is about the drawing alone. The program that locks comes after it.

`cosmic-text` finds the fonts of the system, falls back from one to the next, breaks paragraphs and edits text. The lock needs none of that. It draws a few short lines in one font that it brings itself. Under `cosmic-text` lie `harfrust`, which places the letters of a line, and `skrifa`, which gives their shapes. Those two are enough.

A lock screen must be quick and must not fall over. It is started when the person wants the screen covered, and whatever makes it crash costs one of its restarts.

## Decision

1. **The new crate `bach-lock` holds the drawing** (`look`), as a library that its two programs `bach-lock` and `bach-login` will share. It knows nothing of Wayland, files, clocks or passwords. It is told what to show: the time, the date, and for the field a prompt, the number of dots, the keyboard layout, whether the last password was wrong, and lines of text below.
2. **It uses `harfrust` and `skrifa` for text in place of `cosmic-text`,** `tiny-skia` for shapes, `zune-jpeg` and `png` for the wallpaper. The JPEG code is built without its parts for special processor instructions, because those are `unsafe`. `deny.toml` now allows the licences BSD-2-Clause and BSD-3-Clause, which `tiny-skia` brings.
3. **The font is Manrope, in two weights, inside the program.** The lock reads no font of the system, so none can be missing, replaced or broken. Manrope has Latin, Greek and Cyrillic letters. A letter it lacks is shown as a question mark. Its licence, the SIL Open Font License, lies beside it.
4. **Everything has one size for one screen.** The sizes come from the height and the width of the screen, so that all of it fits on 800 by 600 and stays in proportion on 4K, also on a monitor that stands on its side. The clock grows more than the field, whose text only has to be readable. On a small screen with a large scale all of it gets smaller, until the field and four lines below it fit.
5. **The wallpaper is made small and soft first, and spread out later.** `Backdrop::from_file` shrinks a picture to at most 640 dots along its longer side, blurs that and darkens it. Only the small picture is kept. For a screen it is spread out over the whole of it from the middle, whatever the shape of the screen. A fine pattern of light and dark dots hides the steps that slow changes of colour would show.
6. **White text can be read on every wallpaper.** A bright picture is darkened as a whole, and single bright spots in it once more, until white has a contrast of at least 4.5 to 1 anywhere, the value that the accessibility guidelines WCAG ask for. The lines below the field lie on a soft shade, because some of them are red or grey. A dark picture stays nearly as it is.
7. **A picture has at most 16,384 dots along a side and 100 million in all.** Its size is read and checked before anything is made for it. A PNG that is saved interlaced can only be unpacked as a whole, so for such a one the limit is 300 million bytes, and the reason says so. Whatever cannot be read gives a reason and no picture, and then the background is a plain one, dark with a blue and a green light.
8. **Only what changed is drawn.** A picture for a screen is the background with a few pieces on it: the clock, the date, the field's frame, its inside and the lines below. Each piece is kept until its content changes. `Picture::changed_since` names the parts of the screen that differ from an earlier picture, and `Picture::dots` makes the colours of any part.
9. **The dots in the field get smaller when there are many,** down to half their size. After 36 or so no more appear. So a very long password does not show its length, and a short one shows that each key was heard.
10. In a debug build this crate and `tiny-skia` are built with optimisation. Otherwise one picture for a 4K screen takes more than 2 seconds there, in the VM test as well.

## Consequences

- `cargo run --release -p bach-lock --example pictures FOLDER [WALLPAPER]` writes the lock screen as PNG files for six kinds of screens and five states. That is how the look was compared with the mockup.
- Measured there in a release build: the first picture takes 25 milliseconds for a screen of 1920 by 1080 and 85 for 3840 by 2160. A key takes half a millisecond. Preparing a photo of 2560 by 1440 takes 60 milliseconds.
- Hebrew, Arabic and Chinese are not shown. For the lock that touches only what PAM modules say in such a language. For the login screen it touches the names of people, which its own record has to settle.
- The layout is a short word such as `en`, and there is no picture of a finger yet. It comes with the fingerprint.
- Tests: that everything fits and stands in its order on 13 kinds of screens; that a key changes only the inside of the field; that the parts named as changed are all that differs; that each letter adds one dot until no more fit, and that a long password stays in the field; strange sizes and texts; that white text can be read on a white picture, on a dark one with a white spot and on yellow; that the background covers every shape of screen and shows no steps; every kind of PNG, a JPEG, broken files and one that claims to be huge.

## In plain words

This is the painter of the lock screen. It paints the clock, the date and the glowing field over your blurred wallpaper, and it makes any wallpaper dark enough that you can read the text. It brings its own font, so nothing in your system can break it. It cannot lock anything yet: the program around it comes next.
