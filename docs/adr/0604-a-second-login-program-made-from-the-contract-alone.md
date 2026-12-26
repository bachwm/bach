# 0604: A second login program made from the contract alone

Status: Accepted

## Context

`contracts.md` promises that anybody can write a login screen for Bach from that page. `bach-login` speaks `login 1`, but it was written beside the guard. So a misreading of the page could sit on both sides. For the lock a second program closed that gap (ADR 0391), and RFC 0055 asks for the same at the login. RFC 0056 calls a contract stable only after a second program uses it.

A login can also ask for more than a password, for example for a code. With the real greetd this had been tried only by hand.

## Decision

1. **`cargo xtask guarded-login` is a login program that speaks `login 1`.** It follows `contracts.md` and shares no code with Bach's own programs. It draws with the second lock program: one colour, and a small square for each letter, also for a name. It takes the letters and numbers of a US keyboard, Tab takes the next session, and F9, F10 and F11 are the buttons for sleep, restart and switching off. Like that program it is a pattern for the talk with the guard and with Bach, and not for a login screen.
2. **It takes the simplest road where the page leaves a choice.** It empties the field at every question, sends the name of the last person when Enter is pressed on an empty field, and never keeps a choice of session over a new question for the name.
3. **What it writes down holds only the first word of what the guard says.** The rest can hold a name, and people type their password there by mistake.
4. **The VM part `--login` ends with it.** `/etc/bach/login.kdl` names it, and the PAM service gets one more module, which asks a second question after the password. Under the real greetd it must be refused with a wrong password, be asked both questions, give the second one up and begin anew with the name, answer both, and get the session that it chose. What was typed may stand in no file.

## Consequences

- Bach, the guard and greetd got nothing for this test.
- The test found a sentence that the page lacked. The program made its pictures in the runtime folder, as clients often do, and the user of a login screen need not have one. The page now says so.
- The second question comes from `pam_stress`, a module that Linux-PAM brings for tests and that both Arch and Debian install. It takes any answer.
- With this both contracts have a second program. Whether the page is clear enough for somebody who never saw Bach's code, it cannot show: the same author wrote both sides.
- Tests: the login of the page from start to end, the choice that goes with a new question, each kind of question with its one answer, an entry and a name that are too long, what is forgotten after 30 seconds, and the buttons with what Bach answers.

## In plain words

Bach lets other people write their own login screen. To be sure that this works, there is now a second, very plain one in Bach's test tools, written after the public description and not after our own login screen. The big test starts it in place of ours, with the real login service: it types a wrong password, a right one, answers a second question as some computers ask it, and gets the person in.
