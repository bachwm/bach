# 0570: Clocks, dates and numbers follow the locale of the system

Status: Accepted

## Context

Everything that Bach shows a person was made for one reader: English texts, a 24-hour clock, the day before the month and a point in numbers. All of it should follow the locale of the system, that is its setting for language and region. Settings files stay English.

This is the first of five steps: formats, then texts in Russian, texts in Hebrew, the output in the terminal, and a page in the settings window that changes the system's own setting. A person sees formats in two places today: the clock and the date on the lock screen, and refresh rates such as 59.94 Hz in the settings window.

The C library has the formats too, but a program gets at them only through `setlocale` and calls that need `unsafe` code, and only for the locales that were generated on that machine. ICU4X is the Rust library of the Unicode Consortium for this. It brings the data of all languages along and needs no file of the system.

## Decision

1. **The new crate `bach-locale` knows the locale and what is written differently in it.** `Dates` writes a time and a date, `Numbers` a number. It reads no file and no variable itself: a program hands it a function that looks one up, as `bach-lock` did for its keyboard already.
2. **The variables count as for every other program:** `LC_ALL`, then the one for the matter (`LC_TIME`, `LC_NUMERIC`), then `LANG`, and an empty one is passed over. Bach has no setting of its own for this. A program reads them once, when it starts, and a session has its variables from the login on.
3. **It uses four crates of ICU4X:** `icu_calendar`, `icu_datetime`, `icu_decimal` and `icu_locale_core`. Dates are always those of the Gregorian calendar, and digits always 0 to 9.
4. **What is not known looks as it did before:** `21:05` and `Thursday, 24 December`. That goes for a session without a locale, for `C` and `POSIX`, for a name that cannot be read and for a language of which ICU4X has no names of days.
5. **So does what the built-in font cannot draw** (ADR 0396), each piece for itself. In Hebrew the clock is that of Israel and the date stays English until Bach has Hebrew letters. Question marks in place of a date would help nobody.
6. **"PM" stands small beside the clock.** The digits keep their size, and both together stand in the middle. Every such mark is drawn behind the digits, also in the few languages that write it before them.
7. **What programs read keeps its point.** `bach-settings` still asks Bach for `mode 1920x1080@59.94`. Only what a person reads is written in the locale.

## Consequences

- A system set to `en_US` gets a 12-hour clock on the lock screen: 9:05 PM. Who wants English and 24 hours sets `LC_TIME` to a region that has them, such as `en_GB` or `en_IL`.
- The lock screen has more code that is not Bach's: 30 crates more, with the data built in. Unlike the crate that reads the time zone, some of them have `unsafe` code inside. They are given the name of the locale and the time, never anything that is typed. The name comes from the person's own session.
- The texts beside the date stay English until the next step, and so does the form of a percentage, which will be one of those texts.
- Not covered: a person who changed single formats in a locale file of their own. ICU4X does not read those files.
- Tests: ten locales with their clock and date, odd and very long names, a font without the letters, digits in languages that have their own, the order of the variables (`bach-locale`); that clocks of every form fit on 13 kinds of screens (`look/painter.rs`); the clock with the real font (`clock.rs`); that a rate is shown with a comma (`words/tests.rs`).

## In plain words

The lock screen now writes the time and the date the way your system is set. On a Russian system you see "четверг, 24 декабря", on an American one "9:05 PM" and "Thursday, December 24". The settings window writes 59,94 Hz where people use a comma. The words around them are still English; they come next.
