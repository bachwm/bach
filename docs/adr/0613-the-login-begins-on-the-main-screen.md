# 0613: The login begins on the main screen

Status: Accepted, rule 4 partly superseded by 0608 (with `show-on-login yes` the last person's main screen counts at the login too); the fourth step of [RFC 0057](../rfc/0057-main-screen/rfc.md)

## Context

The login screen draws its field on the screen with the pointer, and the pointer starts on the main screen (ADR 0610 rule 8). But the login reads no person's settings, because nobody has logged in yet. So its main screen was always the one that had been there longest, which on a laptop at a dock is often the wrong one. The login has a settings file of its own, `/etc/bach/login.kdl` (ADR 0595).

## Decision

1. **`login.kdl` takes the line `main-screen "big" "small"`,** read by the code for `config.kdl`: 1 to 8 monitors, by their own or their given names, and the first one that has a lit screen counts. A name that no monitor has is no mistake.
2. **It belongs to the monitors' part of the file,** with `name` and `output`, because it can use the names given there. A mistake in one of these lines takes all of them away and nothing else (ADR 0595 rule 3).
3. **Nothing else changes.** Bach already handed the settings of this file to the code that picks the main screen. The login program and the guard do not know of it: the field stands where the pointer is, and it goes along with a main screen that lights later, until the first key, click or movement.
4. **Bach never writes this file.** Naming a main screen with `bachctl` or keeping it in a screen profile counts for that person's session and not for the login, which belongs to the whole computer.

## Consequences

- Somebody who wants the same main screen at the login and in the session writes it down twice.
- Tests: the line beside the other settings, a mistake in it and in its neighbours, and the template. The VM test names the second of two screens in the file, and the login's black box must say that this one is the main screen.

## In plain words

You can say on which monitor the login screen asks for your password. Write `main-screen "NAME"` into `/etc/bach/login.kdl`, the one file for the login of the whole computer. If that monitor is not there, the next one in the line stands in, or else the one that has been there longest.
