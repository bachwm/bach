# 0573: Hebrew has a font of its own and runs from right to left

Status: Accepted, point 6 superseded by 0575 (every language has the texts of every program)

## Context

Hebrew is the second language after Russian (ADR 0571). Three things stood in its way. Manrope, the font that Bach's own programs bring along (ADR 0396), has no Hebrew letter. `bach-look` set every text from left to right. And a Hebrew sentence often holds a number or a name such as "Caps Lock", which still reads from left to right inside it.

## Decision

1. **Hebrew letters come from Heebo,** in the same two weights as Manrope, built into `bach-look`. I compared Heebo, Rubik, Assistant and Noto Sans Hebrew beside Manrope: Heebo's strokes and height are the closest. Its licence is the SIL Open Font License, like Manrope's. The two files hold only the 95 Hebrew signs, 9 kB each, cut out of the variable font of Google's collection (version 3.100) with `fontTools`: `instancer` for the weights 300 and 500, then `pyftsubset --unicodes=U+0591-05F4,U+FB1D-FB4F --layout-features='*' --no-hinting --desubroutinize`.
2. **Manrope is asked first for each letter,** so digits, signs and Latin names look the same in every language. A letter that neither font has stays a question mark.
3. **The order of the letters follows Unicode's rules for mixed text,** with the crate `unicode-bidi`. The text runs in the direction of its first letter that has one. Rules of our own were the other choice. They would have to handle numbers, brackets and names inside names, and that is exactly what the crate does. It comes from the Servo project and brings no other crate. Its one `unsafe` line stands in a function that Bach does not call. It does fail on an empty text, which `bach-look` therefore never hands it, and a test sends 800 random mixtures through it.
4. **A broken text keeps its direction on each line.** A line that would start another way by itself gets an invisible mark in front, and a value that goes on in the next line keeps its own direction there, so that the slash of a path stays in front of it.
5. **A language says whether it runs leftwards** (`Texts::run_leftwards`). For such a language each text starts with the invisible mark for "from right to left", so that "Caps Lock פעיל" is Hebrew although it starts with an English name. Fluent's invisible marks around each value, which ADR 0571 left off, are on for all values of these languages. In the other languages they stand only around a value with letters that run leftwards (`bach_locale::piece`): without them the two profiles "2 בית" and "בית 2" looked the same in the question before deleting one. The overview does the same with the name and the title of a window. `bach-look` obeys all these marks and never draws them. The older marks that turn letters around by force stay question marks, so a name from outside cannot use them to look like another one.
6. **A program can lack a language that another one has.** It is then English as a whole and runs from left to right. Hebrew starts with the lock screen. The settings window, the overview and the battery warnings follow.
7. **On the lock screen the password field is mirrored:** the word "Password" and the dots start on the right, and the keyboard layout stands on the left. Everything else stands in the middle anyway.
8. **The Hebrew texts name nobody as a man or a woman:** "יש להקליד סיסמה" and not a form of "type".

## Consequences

- The date is written in Hebrew too now, because the font can draw it (ADR 0570).
- A Hebrew name of a monitor, a window or a workspace can be read everywhere `bach-look` draws, in every language. In the settings window the caret after typed Hebrew still stands on the right. That is for its own step.
- Arabic needs a font whose letters join. The order of its letters is solved with this.
- Tests: the order of nine mixed texts, brackets, random mixtures, broken lines (`text.rs`); the numbers and marks of the Hebrew texts (`bach-locale`); each text of the lock screen and the mirrored field (`talk.rs`, `look/painter.rs`).

## In plain words

On a Hebrew system the lock screen now speaks Hebrew, from right to left, with a typeface that fits the rest of Bach. Numbers and names such as "Caps Lock" inside a Hebrew sentence still read the right way. The other windows follow one by one and are English until then.
