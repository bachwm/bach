# 0572: The settings window speaks the language of the session, and says in its own words why Bach refuses

Status: Accepted

## Context

ADR 0571 put the texts of programs into files, one for each language, and began with the lock screen. The settings window is next. Most of what it shows is its own, but when Bach refuses something the window showed the English sentence that Bach sent (ADR 0480). Bach cannot know the language of the window that asks: the socket is there for every program.

## Decision

1. **All texts of the window stand in `settings.ftl`,** also its title and the units. `words.rs` puts them together in a `Speech`, the texts and the way numbers are written, which is handed in and is no global.
2. **A refusal is told by its code.** `docs/interfaces.md` promises the codes, and says that the text beside one can change. The window has a sentence of its own for each code that says enough: `trial`, `monitor`, `ambiguous`, `full`, `name`, `taken`, `profile`, `fits`, `file`, `run` and `busy`. For any other code, `setting` among them, which stands for several mistakes, it shows Bach's English text after "Bach refuses this:".
3. **English goes the same way.** The window reads the same in every language, and no test has to know which language asks Bach's words and which does not.
4. **The name for "no profile" is that of the language.** When a profile has the same name, the window adds "(no profile)", as in English.
5. **The entry in the launcher** has its Russian name, description and search words in the `.desktop` file, which is where launchers look.

## Consequences

- What `bach.rs` tells of a lost Bach is the name of a text, and the page turns it into words.
- A sentence for a code is less exact than Bach's own: it does not repeat the name of the profile. That name stands in the field above.
- Tests: in every language all texts are there with the same values, the font has every letter, and no two texts of the window lie over each other or leave it, in both layouts; each code that has a sentence is said without Bach's text.

## In plain words

On a Russian system the window for the screens is now in Russian, with "Гц" and a decimal comma, and so is its entry in the launcher. When Bach says no, the window explains why in your language too. Only a rare reason that the window does not know is still shown in English.
