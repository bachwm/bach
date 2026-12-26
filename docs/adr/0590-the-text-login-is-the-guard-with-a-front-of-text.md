# 0590: The text login is the guard with a front of text

Status: Accepted

## Context

RFC 0055 puts Bach's login screen on top of `greetd`, a small login service that runs as root, talks to PAM, the system's password service, and starts the session. When the drawn login does not work, a login in plain text has to come, and the rules of the login must hold there too. The text logins that exist for greetd break some of them: both let anyone type a command that then runs as the person who logs in next, and both keep a half-typed password over a sleep.

So the RFC makes the text login a part of `bach-guard`, with the same rules that the drawn login will get. This is built first, because it needs nothing of Bach but the guard and is useful by itself: greetd can start it today.

Four things were open: where the rules live so that both logins share them, how a session is handed over so that a sleep in between ends it, what a session is, and what the guard does with the words of greetd that a person cannot understand.

## Decision

1. **`bach-guard --login --text` is the text login.** greetd starts it on its console and names its socket in `GREETD_SOCK`. It ends with 0 only after greetd said that it starts the session, and with a failure otherwise.
2. **The rules of a login are one pure part, `login/rules.rs`,** which knows neither the console nor greetd's form of a message. It holds one request to greetd at a time. It cancels what greetd still holds before it asks for a name: at the start, after each no, when somebody gives up, after a sleep, and when a question was not answered for 2 minutes. What greetd says to a login that was given up counts for nothing, with one exception: a session that greetd has planned cannot be called back. A greetd that is silent for 60 seconds, or for 5 when it was asked to start a session, ends the login with a failure. An answer that comes after its time counts for nothing, also when nobody looked at the clock in between. Three errors in a row that are no "wrong password" mean that nobody can log in here.
3. **greetd's protocol is written by us, in `login/greetd.rs`:** a length and a flat piece of JSON, at most 16 KiB each way. An answer is written into the line in short pieces, each made in a buffer that is wiped, so that no whole copy of a password in JSON exists. A message that is not understood is an error and never a yes. So is one that names the same thing twice.
4. **A notice or an error of PAM is shown and answered with nothing.** At most 8 are shown between two questions, and 100 end the login.
5. **What greetd says after a no is put into words** where it is a code of PAM: a wrong name and a wrong password get the same text. greetd before 0.10 cannot change a password that ran out. The login then says to change it on another console.
6. **A sleep is seen by the test of ADR 0020.** Before it asks for a name, the login notes how long the machine has slept in all, and it compares that at each key, once a second, and once more right before each word to greetd, so that an answer that is on its way at that moment is not sent. After a sleep it throws away what was typed and what the console holds, cancels, and asks for the name. Clocks that cannot be read count as a sleep, and at the note itself they end the login.
7. **greetd starts `bach-guard --begin NOTE WHAT`,** never the session itself. It runs as the person, looks up what to start, compares the note, reads `/etc/profile` and `~/.profile` in a shell, does both again, and only then becomes the session. WHAT is `shell` or `session ID`. The command of a session is not passed on: `--begin` reads it anew from the list. So nothing but an identifier of plain letters goes through the shell of greetd.
8. **A session is a `.desktop` file in `/usr/local/share/wayland-sessions` or `/usr/share/wayland-sessions`,** the first folder winning, as the system's rules for such folders have it. Another list of folders can be given when Bach is built (`BACH_SESSION_FOLDERS`). A file and its folder count only when they belong to root and nobody else can write to them. At most 64 are listed, by title. The `Exec` line is split into words by us and run without a shell. A file that is hidden or has no command is left out, and so is one whose `Exec` or `TryExec` names no program that can run. A bare name is looked up in the `PATH` of the login and in the usual folders of the system. A session whose program is only in a folder of the person is not listed, because the login does not know yet who comes. At most 16 of its `DesktopNames` are passed on.
9. **The console shows no key by itself.** The login writes the letters of a name, an open answer and a number, and nothing for a secret. The keys that end or stop a program do nothing. A password typed before its question counts. What was typed before a name, a question whose answer is shown, or the list of sessions does not. An entry that is too long is refused as a whole, and Enter alone at a secret question starts over. What stands in the entry is wiped as soon as a login is cancelled. At its end the login puts the console back, into its usual state also when a login before it was killed and left it silent, and throws away what is still waiting there.
10. **What to start is asked last,** after the right password, and only a number from the list counts. The last one is the person's own shell. It can be chosen also when the list cannot be read. It does not read its own login files, since `--begin` has read the profile by then.

## Consequences

- With `command = "/usr/lib/bach/bach-guard --login --text"` in greetd's settings the text login can be used by itself. `source_profile = false` belongs beside it, or greetd runs the profile before the first look at the note.
- The PAM service that greetd uses is not ours yet, nor is the script that chooses between the two logins. Both come with later steps.
- A person whose shell is zsh gets `~/.profile` and `~/.zshrc`, but not `~/.zprofile`.
- The texts are in English, because the console of the system cannot show every script.
- greetd writes its own line about a wrong password on the same console.
- No new dependency and no new `unsafe` code. For tests only, the crate uses a pair of false terminals of `rustix`.
- Tests: the rules, also with 3,000 random logins; greetd's words, also broken ones and in pieces; the front key by key; the whole login on a false terminal against a stand-in greetd, with a wrong password, an early one, a sleep with a password typed and one while greetd is busy; the real program for `--begin`. By hand, with the real greetd 0.9 in a container: a wrong and a right password, a session, the shell, and a password that ran out. A real sleep is not tried yet; that comes with the run in the VM (L.18 and L.56 of the RFC).

## In plain words

When Bach's drawn login screen breaks, you must still be able to log in. This is the plain text login that comes then. It asks for your name, your password, and then what to start.

It is stricter than the ones that exist. Nobody can type a command into it that later runs as you. If you type half a password and close the lid, it is gone when the lid opens. And if the computer goes to sleep in the moment between the right password and your desktop, the desktop does not appear for whoever opens the lid. The login asks again.
