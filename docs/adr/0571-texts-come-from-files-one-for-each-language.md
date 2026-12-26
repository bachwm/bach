# 0571: Texts come from files, one for each language, and the lock screen speaks Russian

Status: Accepted

## Context

ADR 0570 made dates and numbers follow the locale of the system. The words around them are still English and stand in the middle of the code. Russian is the first other language and Hebrew the second.

A translated text is more than one string for another. Russian says 1 секунду, 2 секунды and 5 секунд, and a language may need the number at another place in the sentence.

## Decision

1. **Texts stand in files, one for each language and program:** `crates/bach-locale/texts/ru/lock.ftl`. They are built into the program, so the lock screen still needs no file of the system.
2. **The files are in Fluent, Mozilla's format,** read with the crate `fluent-bundle`. It knows the plural forms of each language and lets a translator put a value where the sentence wants it. A table of strings in Rust was the other choice. It needs no crate, but every language's plural rules would be code of ours, and a translator would have to edit Rust.
3. **The language comes from `LC_ALL`, `LC_MESSAGES` or `LANG`,** in that order (ADR 0570). A language without a file is English.
4. **A text that is missing or cannot be written in one language appears in English.** One that is missing in English too appears by its name. Nothing panics.
5. **The first program is `bach-lock`.** The settings window, the battery warnings, the overview and the entry in the launcher follow one by one.
6. **What others say is shown as they say it:** the texts of PAM, and the reason that the guard gives when it can check no password. That reason is for whoever repairs the computer, and it stays English like the log.

## Consequences

- A new language with letters that the built-in font has needs a file for each program and an entry in `LANGUAGES`.
- The lock screen gets about ten more crates. They are handed the texts, the numbers in them and the reason above, never what is typed.
- Fluent can put invisible marks around each value to keep right-to-left text in order. They are off, because the font would have to know them. Hebrew has to look at this again.
- Tests: every language has the same texts with the same values as English, the Russian forms for 1, 2, 5, 11 and 21, a language that is not there, a text that fails (`bach-locale`); every text of the lock screen in English and in Russian (`talk.rs`), and the count of the pages, which the drawing writes itself (`look/painter.rs`).

## In plain words

On a Russian system the lock screen now speaks Russian: "Введите пароль", "Неверный пароль. Подождите 30 секунд." The words are in a plain text file, so correcting one or adding a language needs no change to the program. Where a translation is missing you see English.
