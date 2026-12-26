# 0043: Bach reads its settings with its own bounded parser

Status: Accepted

## Context

ADR 0012 decided that Bach's settings file is strict KDL 2, read by the reference Rust library, the `kdl` crate. It also decided how a hostile or broken file is kept from exhausting memory or stack: a pre-scan refuses a file that nests blocks too deeply, and only then does the library parse it, on a worker thread with a stack size Bach sets.

Writing the reader showed that this protection does not hold. Measured on 2026-12-17 with `kdl` 6.7.1:

- The library does not stop at the first mistake. It notes the mistake and carries on, and for many kinds of mistake it does so by calling itself again. Its stack use therefore grows with the number of mistakes in the file, not with how deeply the file is nested.
- 100,000 `}` characters, with no `{` at all, overflow an 8 MiB stack. So do 100,000 `"`, `/*`, `/- ` or `(a)`. None of these files is nested, so the pre-scan lets every one of them through.
- An ordinary 180 KB JSON file saved as `config.kdl` needs more than 4 MiB of stack in a release build.
- A real block costs 32 to 64 KB of stack per level in a debug build and 4 to 8 KB in a release build.

A stack overflow is not an error a Rust program can catch. The process is killed, and with it the session. Saving the wrong file over `config.kdl` while Bach watches it (ADR 0012 rule 5) would end the desktop, which is the one thing a settings file must never do (ADR 0012 rule 6, roadmap INV-07).

Bounding the library from outside would mean knowing every path on which it calls itself, for this version and every later one. Bach cannot promise that.

The choice: Bach reads the file with its own small parser, and the library stays as a referee in the tests.

## Decision

1. **`bach-config` reads the file with its own parser.** It is one pass over the text in a loop, with a list of the blocks that are open. No function in it calls itself, so its stack use is the same for every file, and its memory use grows only with the size of the file. It has no dependency.

2. **The file is a narrow part of KDL 2.** Everything Bach accepts is valid KDL 2 and means the same there, so a KDL editor still highlights the file. Bach accepts less than KDL 2 allows, so that there is one way to write each thing and no construct whose reading is in doubt:
   - A setting is a name, then values and properties, then at most one block, on one line. It ends at the end of the line, at `;`, at a `//` comment or at the `}` of its block. A `\` cannot continue it on the next line.
   - A name, and a word used as a value such as `on`, is lowercase letters and digits in parts joined by single dashes, starting with a letter. It is written without quotes. Any other text is written in quotes.
   - A text is `"..."` on one line with the escapes `\n \r \t \\ \" \b \f \s \u{...}`, or a raw text `#"..."#` on one line. Texts over several lines (`"""`) are not used, and neither is `\` before a space or a line break inside a text.
   - A number is plain decimal: digits, an optional `-` in front, an optional point with digits after it, at most 18 digits before the point and 9 after, no leading zeros. No `+`, `_`, exponent, or hexadecimal, octal or binary form.
   - A property is `name=value` with no space around the `=`.
   - `/-` switches off the setting, value, property or block that follows it on the same line. Inside a setting it has a space before it. A setting switched off this way ends at the end of its line, not at `;`. What is switched off must still be well formed.
   - `//` and nested `/* */` comments are allowed. A `/* */` comment on one line counts as a space. One that runs over several lines stands between settings, or at the end of a setting: a setting does not go on after it, and it cannot stand between `/-` and what `/-` switches off. So a setting and whatever switches it off are always on one line.
   - Type annotations such as `(u8)5` and the keywords `#true`, `#false`, `#null`, `#inf`, `#-inf` and `#nan` are refused, as ADR 0012 already said. The bare words `true`, `false` and `null`, a raw text written the KDL 1 way (`r"..."`), and a first line `/- kdl-version 1`, are refused with a message that says the file looks like KDL 1.
   - A line ends with a line feed, alone or after a carriage return. Between values stands a space or a tab. The other line breaks and spaces of Unicode are refused outside texts and comments, and the line breaks everywhere, so a character that looks like a space can never glue two values together or split a comment. The code points KDL forbids (control characters, direction marks, a byte order mark anywhere but at the very start) are refused everywhere.

3. **The `kdl` crate is the referee, in tests only.** It is a dev-dependency of `bach-config` and is not linked into any program. The rule the tests hold Bach to: whatever Bach's parser accepts, the library accepts too, and reads as the same settings, values and blocks. The tests check it on thousands of documents written by a generator, on the same documents with random damage, and on random strings of KDL's own marks. Nothing is required the other way round: the library accepts much that Bach refuses.
   - Two of the narrowings in rule 2 exist only for this rule. The KDL 2 text allows `a/-1` and `/-a;`, and `kdl` 6.7.1 refuses both. Bach refuses them as well, so the rule holds with no list of exceptions.

4. **Limits.** A file is at most 262,144 bytes. Blocks nest at most 8 deep, counted also inside what `/-` switches off. At most 32 errors are reported. These replace the limits ADR 0012 left open.

5. **Mistakes.** The first mistake in how the file is written (a quote that is never closed, a stray `}`) ends the read and is the only error reported, because nothing after it can be trusted. Mistakes in the settings themselves (an unknown name, a value out of range, a setting given twice) are all reported together. Every error carries its line and its column, counted in characters. One check comes before all of this: a character that may not appear anywhere in the file (rule 2) is reported first, wherever it stands, even when a mistake of another kind comes earlier in the file. Such a character can change what the lines around it look like, so nothing about the file is said before it is gone.

6. **No stack to set.** The worker thread of ADR 0012 rule 2 is no longer needed for safety. A load still happens off the event loop (ADR 0012 rule 4), because reading a file is I/O.

## Consequences

- ADR 0012 stays in force except for three sentences: the pre-scan and worker stack of rule 2, "multi-line and raw strings are allowed" in rule 2 (raw texts on one line stay), and "depends only on `kdl`" in rule 8.
- `architecture/dependencies.toml` lists `kdl` for `bach-config`, because `cargo xtask check-deps` does not tell a dev-dependency from a dependency. No other crate may use it.
- `bachctl config fmt` (ADR 0012 rule 9) must keep every comment, and Bach's parser throws comments away. How `fmt` is built is decided when it is built. Rule 3 leaves the door open to use the `kdl` crate there: every file Bach accepts is one the library reads, and a crash of `bachctl` costs one command, not the session.
- A setting whose value does not fit a bare word, such as a mode `2560x1440@144`, writes it in quotes or as properties. That is decided with each setting.
- A new construct is added to rule 2 only together with its referee test.
- Tests in `bach-config`: one for every rule above, with the place of the error; the files that overflow the library's stack are refused on a 64 KB stack; a block switched off 40,000 times is read on a 64 KB stack; nesting at the limit and one past it, also when switched off; the three referee tests of rule 3; random bytes and damaged documents never panic the reader and every error has a real line and column; a file at the size limit and one byte over it.
- Checked by hand and not in CI: of the 338 documents in the KDL project's own test suite, Bach reads 84, all of them documents the suite calls valid, and reads each as the library does. The suite is not copied into this repository. `BACH_KDL_SUITE=<folder> cargo test -p bach-config of_the_kdl -- --ignored` repeats the check.
- `BACH_CONFIG_ROUNDS` multiplies the number of random documents and `BACH_CONFIG_SEED` picks other ones, for a longer run than CI's.

## In plain words

Bach was going to read its settings file with a ready-made KDL library. That library turned out to use more and more stack the more mistakes a file has. A file full of mistakes, such as a JSON file saved under the wrong name, makes it run out of stack, and a program that runs out of stack is killed on the spot. For Bach that would mean the desktop dies because of a wrong file.

So Bach now reads the file with a small parser of its own. It walks through the text once and never needs more stack for a bigger or a worse file. To keep it small it accepts only a plain part of KDL: one setting per line, lowercase words, texts in quotes, plain numbers. The library is still used, but only in the tests, as a referee: whatever Bach accepts, the library must read the same way.
