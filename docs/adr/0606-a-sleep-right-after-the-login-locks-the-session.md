# 0606: A sleep right after the login locks the session

Status: Accepted. Since 0461 a session without a `lock` line locks after such a sleep too, as soon as Bach knows that the password opens its lock.

## Context

Somebody types the right password and closes the lid at once. The login is over by then: greetd has started the person's Bach, and that Bach needs a second or two until it hears about a sleep and could lock. If the machine falls asleep in this gap, the session stands open after the wake-up, for whoever opens the lid.

Up to the start of the session our login is safe already: `bach-guard --begin` compares how long the machine has slept with what the guard noted before it asked for the name (ADR 0590). RFC 0055 wants the person's Bach to compare the same note once more.

## Decision

1. **`bach-guard --begin` hands the note on** to the session that it turns into, in the variable `BACH_LOGIN_SLEPT`: how many milliseconds the machine had slept in all when the login asked for the name. The person's own shell, which only the text login offers, gets no note, because it is no desktop.
2. **Bach takes it as the last time it looked at the clocks.** It looks at them anyway, to notice a sleep that nobody announced (ADR 0020). So a sleep between the question for the name and the first look is found at that first look, and Bach does what it does at any such sleep: with a `lock` block it locks (ADR 0394). This look comes as late as it can: Bach has the seat, the graphics card and its sockets by then, and nothing is left to do but to start programs. It locks before it starts the first one or asks anybody about the next lock, and before the first screen is lit, so no open picture is shown. A clock that cannot be read counts as a sleep here.
3. **When nobody can know whether to lock, Bach ends.** That is so when the machine slept and Bach has neither the settings file nor its copy, because they could not be read in time or have a mistake: then it does not know whether there is a `lock` block. It says why and ends at that same look, before it lights a screen or starts a program, and greetd shows the login again. There is no second look for this, so no sleep falls between the two. Without a sleep it starts with its built-in settings, as before. So it does when there is no settings file at all, since then it knows that there is no `lock` block.
4. **No program that Bach starts is told of the note.** Its starter leaves it out, as it does with `BACH_SOCKET`. A Bach that somebody starts inside the session later would otherwise take an old note for a new sleep.

## Consequences

- From the first program on, a sleep is an ordinary one. A Bach that does not know its settings has no lock then, in the moment before its first picture as little as an hour later. Ending it for the first moment only would protect nobody: with those settings the desktop also stands open after the next sleep, until the file is repaired. RFC 0055 draws the same line.
- A session without a `lock` block opens after such a sleep, as it does after every other sleep.
- Another desktop gets the variable too and does nothing with it. For it the gap stays, as RFC 0055 says.
- Text in the variable that is no number counts as no note. Our login never writes that.
- The VM part `--sleep` starts a second Bach after its sleep with a note from before it: every frame has to be locked from the first one on, and with a broken settings file and no copy Bach has to end with the reason. The part `--login` checks that each session is told the note.

## In plain words

You type your password, press Enter and close the laptop right away, before your desktop has appeared. Until now the laptop could fall asleep in the very second in which Bach was starting and could not lock yet, and whoever opened the lid next stood in front of your open desktop.

Now the login tells Bach how long the computer had slept in all when it asked for your name. Bach compares that at its start. When the computer has slept in between, your desktop comes up locked and asks for the password again.
