# 0592: `bach-login` is the lock screen with a name and buttons

Status: Accepted, partly superseded by 0645 (the picture has three colours after the dots)

## Context

The drawn login of RFC 0055 has a guard since [ADR 0591](0591-the-guard-of-the-drawn-login-speaks-login-1.md). What people see was missing: a login program that speaks `login 1`. The RFC asks for the same picture as the lock's, plus a name, the list of sessions and buttons for sleep, restart and power off. A picture settled the look.

`contracts.md` left three things open, or settled them in a way that would make the login slower than the lock. It says that the name is sent when somebody presses Enter on it. Someone whose name is known already would then have to press Enter before their password. It says that every question empties the field. The guard asks for the name anew every 2 minutes, though, so letters would vanish under somebody's hands. And the guard says its sentences in English.

## Decision

1. **`bach-login` is a second program of the crate `bach-lock`.** `program.rs` is the loop of both: it covers the screens, says `well`, draws and hears the keys. What the two do with keys and words stands behind the trait `Front`: `typing.rs` for the lock, `login/asking.rs` for the login. So a fix for monitors that come and go, or for a held key, is one for both.
2. **It speaks `login 1` and has no other way in.** Bach has to start it. Started by anybody else it says so and ends. It never names greetd, PAM or a password file.
3. **When the machine knows who logged in last, the field is that person's password field at once.** The first letter sends the name, and so does Enter in the empty field, for an account that needs no password. So the login is typed exactly like the lock. Esc in the empty field leads to a field for another name, and from there back again.
4. **What is typed between the name and the first question goes only to a question for the password.** That is a `secret` question whose text is `Password`, with or without a colon. Before any other question the field is emptied, so a password never ends up as an answer to something else, in sight least of all. Enter in that moment is remembered and sends the password when the question comes, unless a letter was typed or taken back after it.
5. **A name question that only follows another one empties nothing while somebody is at it,** which means that a key or a button was pressed in the last 30 seconds. Moving the mouse or its wheel does not count. Otherwise the field is emptied, and the name and the session go back to those of the last login. After a wrong password the name stays, and the session goes back.
6. **`contracts.md` allows 3 to 5 to every login program.** Each is a sentence at the rule that it loosens. The guard needs no change, since it cannot see any of this.
7. **A name is typed in sight, a password as dots,** and so is the answer to an `open` question. In a field that is too short for a name the end of it is seen, with the caret. What stands in a password's field is forgotten after 30 seconds without a key, as at the lock, also when the mouse is used meanwhile. A name stays. There is no field and no button for the session before the guard asks for the first name, and "wrong password" appears only when the next question is there. So the screen never invites somebody to type while letters would be lost.
8. **The mouse and the keyboard both reach everything.** Tab and Shift+Tab go to the session, sleep, restart and power off and back to the field, the arrows and the wheel go through the list of sessions, Enter or the space bar presses, and any letter goes into the field again. The three buttons act at once, without a question, since nobody is logged in who could lose anything. The list marks one session, the one that Enter would choose: the arrows, the wheel and a movement of the mouse onto another one move that mark. The list itself moves only when the marked one would leave it, so it stands still under the mouse. A click goes to what the screen shows, not to a picture that still waits to be shown. Once the session was sent to the guard, no other can be chosen. A click while the pointer is hidden presses nothing and only brings the pointer back, so nobody switches the computer off with a pointer that they cannot see.
9. **The guard's three sentences appear in the language of the machine.** `bach-login` knows them by their exact English text and says them from `texts/<language>/login.ftl`, in English, Russian and Hebrew. Every other sentence, such as one of PAM's, is shown as it comes. When the guard's words change and this program's do not, the English ones appear.
10. **The picture for the background comes from Bach, never from a path.** `bach-login` takes it only when it is exactly 256 by 160 colours and sealed, so that nobody can change or shorten it while it is read. Otherwise the background is the plain one. It may come at any time.
11. **The buttons have a thin light edge.** The picture that was approved has none, but on the plain background the button for the session could not be seen.

## Consequences

- Nothing starts `bach-login` yet. `bach-core --login` comes in a later step.
- The lock behaves and looks as before. Its tests ran unchanged but for the names of things that moved.
- Someone who presses a letter by accident starts a login. That costs nothing: the guard gives it up after 2 minutes, and nothing counts as a wrong password.
- With a system that asks something else first, such as a code from a phone, the letters that were typed before the question are lost, and have to be typed again.
- Making the pictures of all three languages is part of `cargo run --release -p bach-lock --example pictures FOLDER`.
- No new dependency.
- Tests: what is asked, answered, kept and forgotten, with a stand-in for the guard; the look on every size of screen in every language, that each button can be clicked where it is seen, and that only what changed is drawn anew; the whole program against Bach's real server (`wayland/login_screen.rs`): a login from the first key to the end with a session chosen by mouse, a name typed in sight, the power button, and a background that is taken only when it is sealed. The run with the real greetd in the VM comes later (L.17 to L.22 of the RFC).

## In plain words

This is the login screen itself: what you will see after the computer starts, before you are logged in. It looks like the lock screen. Your name stands over the field, and you just type your password and press Enter. At the bottom left you choose what to start, for example Bach or Plasma. At the bottom right are Sleep, Restart and Shut down.

If you want to log in as somebody else, you press Esc and type the other name. The program cannot let anybody in by itself. It only passes on what you type, and the guard behind it decides.

It cannot be used yet. The part of Bach that starts it comes next.
