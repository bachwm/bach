# Contracts for lock and login programs

This [RFC 0055](rfc.md) guide describes how to write a lock or login screen. Bach’s own programs use the same interfaces. See [the interface list](../../interfaces.md) for their stability and [the RFC status](rfc.md#status) for progress.

- `plain` lock programs check credentials themselves (ADR 0383).
- `bach-lock` uses `guarded 1` (ADR 0390, 0392, 0394, 0397). Fingerprint messages below describe planned support.
- `bachctl lock check` checks the setup (ADR 0452). Fallback depends on the configured policy and whether the machine can check passwords (ADR 0450, 0451).
- `bach --login` starts the guard and `bach-login` with `login 1` (ADR 0591, 0592, 0596). The optional login background uses the last user’s picture (ADR 0607).

This page is under the MIT licence ([LICENSE-MIT](../../../LICENSE-MIT)). The code it points to in `xtask` is under the GPL like the rest of Bach (ADR 0540).

## In short

- **You write what people see. Bach does the rest.** Bach locks the session, keeps your program alive, has the password checked, counts wrong tries and opens the session.
- **Your program cannot unlock anything.** So no mistake in it can open the session. When it crashes, Bach starts it again.
- **It has four things to do:** draw with the Wayland protocol for lock screens, read keys, send what was typed as a message, and say every 5 seconds that it is well.
- **Ours get nothing more.** What `bach-lock` can do, your program can do.
- **Any language will do.** The messages are short words over a socket.

## The three contracts

| Contract | For | Who checks the password |
|---|---|---|
| `guarded 1` | A lock program made for Bach | Bach's guard |
| `plain` | Any lock program there is, such as `hyprlock` or `swaylock` | The program itself |
| `login 1` | A login program | The login service `greetd`, through Bach's guard |

The settings name the program and the contract it speaks. Bach never asks what the program is called.

```text
lock {
  program "my-lock" "--big-clock"
  contract "guarded 1"
}
```

This stands in `config.kdl`. For a login program, `/etc/bach/login.kdl` has a `login` block with the same two lines. A program is named with its arguments and without a shell, and is looked up in `PATH`. In `config.kdl` both lines must be there. A `lock` block without them is Bach's own lock. In `login.kdl` the contract may be left out and is `login 1` then.

## What a lock can count on

| | Every lock program | Only with `guarded 1` |
|---|---|---|
| The session is locked at once, before any program is started | Yes | |
| No app is drawn, and no app hears a key or the pointer | Yes | |
| A program that ends, crashes or is missing opens nothing | Yes | |
| It is started again when it fails, as often as the settings say | Yes | |
| From its second failure on, Bach's own lock stands in for it | Only with `fallback yes` | Yes |
| Another program that asks for the lock is refused | Yes | |
| The session is locked before the machine sleeps | Yes | |
| No key that was pressed at the lock reaches an app after the opening | Yes | |
| The lock program cannot read or set either clipboard, and screenshots are refused | Yes | |
| Only the right password or a permitted fingerprint (planned) opens | The program decides | Yes |
| Wrong tries are counted, and the waits hold over a restart | No | Yes |
| An answer from before a sleep opens nothing | Bach ends the program at every sleep | Yes |
| Each password is checked by a new process that ends after one try | No | Yes |
| Planned: a finger counts only by the rules of the RFC, and `bachctl lock no-finger` keeps it out | No | Yes |
| A program that hangs is noticed | No, the person presses `Ctrl+Alt+Shift+Return` | Yes |
| A program that does not fit is noticed while the session is open | Only when it is not there | Yes |

## Lines and messages

Bach and your program talk over a **line**: a connected pair of Unix sockets of the kind that keeps messages apart (`SOCK_SEQPACKET`). One packet is one message. It is a word, and after one space what belongs to that word. A message has at most 1,024 bytes. TEXT is UTF-8 without control characters. BYTES are what was typed, as UTF-8 and without a zero byte.

- Pass over a word that you do not know. Later builds may add some within the same version.
- A word that Bach or the guard does not know from you, a message of the wrong form or one that is too long ends your program. So do more than 100 messages in a second.
- A line that closes means that it is over for you. End. When the session is still locked, Bach starts you anew. This happens, for example, when the guard crashed. It is not held against your program: the same one comes back. It does use up one restart.

## `guarded 1`

### How your program starts

Bach starts it with one open handle, its line to Bach. The environment is that of every program Bach starts, with these changes:

| Variable | What it says |
|---|---|
| `BACH_LOCK_CONTRACT` | `guarded 1`, the contract Bach wants to speak |
| `BACH_LOCK_LINE` | The number of the open handle |
| `WAYLAND_DISPLAY`, `WAYLAND_SOCKET`, `DISPLAY`, `WAYLAND_DEBUG` | Not there. Your program gets its Wayland connection over the line, and nothing may write its keys into a log |

It answers within 2 seconds with `guarded 1`. Then Bach says what it wants: `prepare` or `lock`.

When your program names a contract that Bach does not speak, Bach answers with those that it does, for example `refused guarded 1`, and ends it. `bachctl status` then names both. The session is locked meanwhile, if it was to be locked. A program that knows more than one version names the one it finds in `BACH_LOCK_CONTRACT`.

### Your line to Bach

| Word | From | Meaning |
|---|---|---|
| `guarded 1` | You | You speak this contract. Always the first message |
| `refused CONTRACTS` | Bach | You named a contract that Bach does not speak. CONTRACTS are the ones it does, with a comma and a space between them. End |
| `prepare` | Bach | The session is open. Read your settings, make your picture ready, keep what you need for the lock, and end |
| `trouble TEXT` | You | Something the person should know, such as "the picture is missing". At most 8 while you prepare, 200 letters each; what goes beyond is left out. `bachctl status` shows them |
| `ready` | You | You are prepared, within 10 seconds. You may pass one open file with it, see below. Then end |
| `lock N` | Bach | The session is locked. N counts the starts under this lock, from 1. Two open handles come with it: first your Wayland connection, then your line to the guard |
| `uncovered 1`, `uncovered 0` | Bach | A monitor of a second graphics card could not be covered for 5 seconds and may still show the open session. Say so on every monitor, since one of them may not show it, and that the person should switch it off, until `uncovered 0` comes. It can come right after `lock` (ADR 0753) |
| `well` | You | At least every 5 seconds from `lock` on, sent by the loop that draws and hears keys. After 15 seconds of silence Bach ends your program and starts it again |

**Do the slow work in `prepare`, never in `lock`.** Bach asks for it at its start, when the `lock` block of the settings changes, when `theme.kdl` or `lock.kdl` beside them is saved, when the settings are saved again after you did not fit or told a trouble, after each opening, and when a person runs `bachctl lock check`. Read and blur your picture there, and keep the result as plain colours in a file of your own. At the lock you only read that file. A picture may be what crashed you, so with N above 1 do without it.

A lock does not wait for you. When one is asked for while you prepare, Bach closes its line, starts you again with `lock` at once, and ends the first one half a second later with TERM. So write that file under another name first and give it its own name when it is whole.

**The picture for the login screen.** With `ready` you may pass a sealed memory file of exactly 122,889 bytes: 256 by 160 dots of red, green and blue, and after them three more colours in the same form, for what a login draws over the picture: the two between which the edge of the field fades, and its glow (ADR 0645). Without colours of your own, use `2ff0a8`, `9a86ff` and `58d8c0`, the colours of the theme Aurora (ADR 0680). Seal it against shrinking and writing (`F_SEAL_SHRINK`, `F_SEAL_WRITE`). When the person allows it with `show-on-login yes`, the login screen shows it behind the login. Without that line Bach makes every dot black and passes on the three colours alone (ADR 0684). Pass it each time you have one: when none comes, or you fail before `ready`, Bach removes the one from before. With `show-on-login yes`, `bachctl status` says when it could not be used and why, and Bach asks you to prepare again the next time it reads its settings, also when you did nothing wrong, for example when the folder for these pictures was missing. Without that line nothing is said when the colours are not there. An earlier file that cannot be removed is told in both cases.

### Drawing and keys

Use `ext-session-lock-v1` on the connection you were handed, as its documentation says: ask for the lock within 10 seconds, and make one lock surface for each output, also for one that comes later. The connection offers what drawing a lock needs: surfaces and subsurfaces, pictures in memory and on the graphics card, one seat with keyboard and pointer, outputs, the exact scale, and the shape of the pointer. It offers no windows, no clipboard and no pictures of the screen.

- Whatever your surface leaves see-through is black.
- Bach shows a small padlock on a screen until you have drawn there.
- The key that lit dark screens again is not sent to you, neither when it goes down nor when it is let go, and neither are the keys that Bach keeps for itself: its lock key, `Ctrl+Alt+Shift+Return` and the keys that change the console. With `console-keys no` in the settings those last ones do nothing and come to you like every other key. They type nothing.
- A key for volume, brightness or media may never reach you: the person's settings can let it run a command at the lock, and then you do not hear it (ADR 0510). None of these keys types anything.
- The keyboard starts in the first layout of the settings, whatever the person used last. Show the layout, and say when Caps Lock is on.
- Keep what is typed in one place that is never swapped to the disk, and wipe it as soon as you have sent it, on Escape and when nobody typed for 30 seconds. An accent that still waits for its letter goes with it. Write it nowhere. Let no other program look into yours (`PR_SET_DUMPABLE`).

**Four rules for the password field** are up to your program, because nobody else sees what is typed:

1. Enter sends what is in the field once, and only after the guard said `ask`. While a password is being checked, and during a wait, Enter does nothing. What was typed stays in the field, and the next Enter after `ask` sends it.
2. Enter in an empty field sends nothing. So does an Enter that is held down and repeats.
3. An entry that gets longer than 511 bytes is void as a whole. Say so, empty the field, and never cut the entry to fit. From then on take nothing more until Enter or Escape was pressed. That key ends the entry and sends nothing; the next letter begins a new one. Otherwise the end of a long entry would be sent as a password. Count bytes and not letters: one letter can have up to four.
4. A key that only changes something, such as Shift, types nothing.

### Your line to the guard

The guard is a process of Bach's. It has passwords and fingers checked, and it alone tells Bach to open.

| Word | From | Meaning |
|---|---|---|
| `ask` | Guard | A password can be sent now, once. After a sleep it can come a second time: what you sent before the sleep is not looked at |
| `password BYTES` | You | What was typed, 1 to 511 bytes. Send it only when the person asked for it, with Enter or a button. Empty your field and wipe your copy |
| `checking` | Guard | A password is being checked. What you send now is dropped |
| `wrong COUNT` | Guard | It was not right. COUNT is how many were wrong since the session was locked. The guard also says it at your start when there were some |
| `wait SECONDS` | Guard | No password is taken for so long. Then comes `ask`. A finger may still count |
| `typing` | You | Something was typed into the empty field |
| `empty SERIAL` | You | The field is empty. SERIAL is the number Wayland gave the last key press you handled, or 0 when there was none. Say it at your start, after you sent a password, when you wiped the field because nobody typed for 30 seconds, and after each key press that leaves the field empty, such as Escape or Shift alone |
| `finger on`, `finger off` | Guard | Whether a finger on the reader counts now. Show a sign only while it is on. `finger off` comes for a key, and also when the reader rests or no finger counts until a right password. On a machine without a reader that Bach trusts, `finger on` never comes |
| `says TEXT` | Guard | What the password service of the system says, at most 200 letters. Show it as it stands. Up to 9 can come for one password, also all at once: keep them until you send the next one, and show them in turns when they do not all fit |
| `unable TEXT` | Guard | This computer cannot check passwords, and why |

**There is no word for yes.** When the session opens, you hear `finished` on your lock object, as the Wayland protocol has it. End within 2 seconds.

`typing` and `empty` keep a finger from opening the session while somebody types: the rest of the password would land in the window that comes back. A program that never says `empty` works, but without the finger.

### How your program ends

- **The session is open:** you hear `finished`. Clean up as the Wayland protocol wants it: `unlock_and_destroy` when you had heard `locked` before, `destroy` when not. Both are harmless then. End within 2 seconds.
- **A line closes.**
- **At a sleep,** when a key had been sent to you: Bach ends your program and starts it anew, so that nobody can press Enter on what someone else typed.
- **When Bach replaces it:** `SIGTERM`, and `SIGKILL` a second later.

An `unlock_and_destroy` before `finished` opens nothing. It counts as a crash.

### One lock from start to end

```text
you to Bach      guarded 1
Bach to you      lock 1               two open handles come with it
you to Bach      well                 and again every 5 seconds
you to guard     empty 0
guard to you     ask
guard to you     finger on
                                      the person types
you to guard     typing
guard to you     finger off
                                      and presses Enter
you to guard     password hunter3
you to guard     empty 4711
guard to you     checking
guard to you     wrong 1
guard to you     finger on
guard to you     wait 2
guard to you     ask
                                      the person types again, this time right
you to guard     typing
guard to you     finger off
you to guard     password hunter2
you to guard     empty 4729
guard to you     checking
                                      you hear `finished`, send
                                      `unlock_and_destroy` and end
```

## `login 1`

Before anyone has logged in, `greetd` starts Bach in a mode of its own that shows only the login. That Bach starts your program as the user of the login screen, who owns nothing. You draw as for a lock, on lock surfaces, and that Bach never opens. Of the Wayland interfaces in [`docs/interfaces.md`](../../interfaces.md) you are told those that sandboxed apps are told, and `ext_session_lock_manager_v1`.

The start is as for `guarded 1`, with `BACH_LOGIN_CONTRACT` and `BACH_LOGIN_LINE`, and with the same `refused CONTRACTS`. There need not be an `XDG_RUNTIME_DIR` or a home folder, so take the memory for your pictures from `memfd_create` and not from a file. Your line to Bach has these words:

| Word | From | Meaning |
|---|---|---|
| `login 1` | You | Always the first message, within 2 seconds |
| `start` | Bach | Two open handles come with it: your Wayland connection, then your line to the guard |
| `picture` | Bach | A sealed memory file comes with it: the picture of the person who logged in last, in the form above. When every dot is black, that person shares only the three colours: draw a background of your own with them (ADR 0684). It comes at most once: before `start` or at any time after it. So do not wait for it to begin, and when it comes later, change the background of what you already show |
| `well` | You | As for a lock |
| `power off`, `power restart`, `power sleep` | You | The person pressed that button. Bach passes it on to the system, one at a time. While the system has not answered, the same word again gets that answer too, and another one gets `power-failed` at once |
| `power-failed off`, `power-failed restart`, `power-failed sleep` | Bach | The system did not do it, perhaps because somebody else is logged in at this computer, or Bach did not ask it, because it still waits for the answer to another button. Say so |
| `power-unsure off`, `power-unsure restart`, `power-unsure sleep` | Bach | The system was asked and did not answer in time. It may still do it. Say so |

Your line to the guard:

| Word | From | Meaning |
|---|---|---|
| `session N TITLE` | Guard | A session that can be started. N is its number, from 1 to 64. TITLE is the rest of the message, with its spaces. All of them come before the first `ask` |
| `last NAME` | Guard | Who logged in last. Left out when nobody did or when the machine hides it |
| `last-session N` | Guard | What that person started. Left out also when it is no longer on the list. Show it as chosen, or else the first of the list |
| `ask K name` | Guard | Nobody is logging in. A name is wanted. K is the number of the question |
| `name K NAME` | You | Who wants to log in, at most 255 bytes, without control characters. After an empty one the guard asks again |
| `ask K secret TEXT`, `ask K open TEXT` | Guard | The system asks something. Show the answer to a secret one as dots. There can be several, one after the other |
| `answer K BYTES` | You | The answer, up to 511 bytes. An empty one to a secret question is not passed on, and the guard asks again |
| `ask K session` | Guard | The person is let in. Which session? |
| `choose K N` | You | The session with the number N. Answer at once with the one that your screen shows as chosen. A number that is not on the list is a message of the wrong form |
| `cancel` | You | The person gave up, or wants to change the name. `ask K name` follows |
| `checking` | Guard | The system is busy with the answer |
| `wrong TEXT` | Guard | Not let in, with what the system says. `ask K name` follows |
| `says TEXT` | Guard | As for a lock |
| `starting` | Guard | The session is on its way. Bach ends your program |
| `unable TEXT` | Guard | Nobody can log in here, and why: the list of sessions cannot be read, for example. Show it. After 10 seconds Bach gives up, and a text login comes |

- **Each question has a number, and each answer names it.** K goes up with every question. An answer to the open question with another word than it asks for, such as `name` for a password, is a message of the wrong form. The guard throws an answer to an older question away unread. So a password that you send just as the guard gave up waiting is never taken for a name.
- **Empty the field and wipe your copy whenever an `ask` comes,** also when somebody was still typing. The rules for the password field of a lock hold here for every secret answer. There are two exceptions. What was typed after you sent a name may stay when the next question is a `secret` one whose text is `Password`, with or without a colon, and only then. And when an `ask K name` follows another one with nothing in between, the field may stay as it is if somebody pressed a key or a button in the last 30 seconds.
- A question that is not answered within 2 minutes is given up, and `ask K name` comes with a new number. So send the name when somebody presses Enter on it, or types the first letter of the password for a name that you show already, not before.
- **The choice of session counts only when the guard asks for it,** after the right password.
- **The choice starts anew with every `ask K name`.** Set it back to what `last-session` names, or to the first of the list, also after a wrong password. So nobody can choose something, walk away, and have the next person start it. Only the second exception for the field above holds here too: while somebody is at it, the choice may stay.
- At every sleep Bach ends your program and starts it anew.
- That your program ends means nothing, whatever its exit code. Only the guard says that somebody is logged in.
- Show something within 30 seconds after a screen is lit.
- What you write yourself, such as a log, must not hold what stands in the name field. People type their password there by mistake.

### One login from start to end

```text
you to Bach      login 1
Bach to you      start                two open handles come with it
you to Bach      well                 and again every 5 seconds
guard to you     session 1 Bach
guard to you     session 2 Plasma (Wayland)
guard to you     last kim
guard to you     last-session 1
guard to you     ask 1 name
                                      the person presses Enter on the name
you to guard     name 1 kim
guard to you     checking
guard to you     ask 2 secret Password:
                                      types, and presses Enter
you to guard     answer 2 hunter3
guard to you     checking
guard to you     wrong The name or the password is not right.
guard to you     ask 3 name
                                      once more, this time right, and
                                      with the second session chosen
you to guard     name 3 kim
guard to you     checking
guard to you     ask 4 secret Password:
you to guard     answer 4 hunter2
guard to you     checking
guard to you     ask 5 session
you to guard     choose 5 2
guard to you     checking
guard to you     starting
                                      Bach ends your program
```

**A login program for `greetd` that you use already,** such as `tuigreet` or one in a small compositor, needs none of this. `greetd` can start it in place of Bach. Then nothing on this page holds. `tuigreet`, for example, lets anyone at the keyboard type a command that runs as the person who logs in next.

## `plain`

Bach starts the program at the lock, with its Wayland connection in `WAYLAND_SOCKET`. The program asks for the lock, checks the password itself and unlocks through `ext-session-lock-v1`.

- **It must have no grace time.** With `hyprlock --grace 5`, any key opens the session in the first 5 seconds of each start, and Bach may start it again.
- Bach cannot see that it hangs. `Ctrl+Alt+Shift+Return` starts a new one.
- At every sleep Bach ends it and starts it anew.
- When it fails, Bach starts it again, as often as `restarts` says. Nobody else takes its place, because Bach does not know what your lock asks for.
- **With `fallback yes`** Bach's own lock stands in from the second failure on, and also when the program is missing. It asks for the password of the person and for nothing else, and takes no finger then. So write that line only when your program asks for no more than that.
- Fingers and wrong tries are the program's own business. `bachctl lock no-finger` and a second press of the lock key cannot keep a finger from it.

## When something goes wrong

**While the session is open.** Your program is not there, names another version, is silent or breaks the form. `bachctl status` says why. At the next lock Bach's own stands in for it where it may. Where it may not, Bach starts yours all the same.

**Under a lock.** The session is locked and stays so. These are failures: an end or a crash, 15 seconds without `well`, a message of the wrong form, 10 seconds without asking for the lock, and a press of `Ctrl+Alt+Shift+Return`. Who comes next depends on the setting `restarts`:

| `restarts` | After the first failure | After each later one |
|---|---|---|
| 0 | Nobody | |
| 1 | Bach's own lock | Nobody |
| 2 and more; 5 when left out | Your program again | Bach's own lock, until no restart is left |

- **Bach's own lock may stand in** for every guarded program, and for a `plain` one with `fallback yes`. Where it may not, or when one of its files is missing, your program is started each time instead.
- The last start that is left is always Bach's own, where it may stand in, also when it was the guard that failed.
- A program that does not fit is not tried twice: Bach's own comes at once, and that uses up a restart.
- When the guard fails, your program is started anew together with it, unless this is the last start. That uses up a restart as well, but is not counted as your failure.
- When nobody is left to start, the screens say to log in on another console and run `bachctl lock take`. That starts the program from the settings again, or the one you name. With `console-keys no` in the settings the keys to another console stay off, and the screens say "over the network" instead. Whoever writes that line needs a way in over the network beforehand.

**At the login** `restarts` does not count. Your program is started again once, then Bach's own login comes. After five failures in all Bach gives up, and a text login comes.

## Versions

The rules of RFC 0056 hold. Within a version words are only added. From the beta on, Bach speaks an old version for at least six months after a new one. A version never delays a lock.

Our own programs run on `guarded 1` and `login 1`, and so does a second, small pair in `xtask`. That second pair is written from this page alone, to show that the page is enough. It is also the place to start from: `cargo xtask guarded-lock` in `xtask/src/guarded.rs` (ADR 0391), and `cargo xtask guarded-login` in `xtask/src/guarded/login.rs` (ADR 0604). Both contracts stay marked as changing until the finger and the picture for the login screen are built.

## Trying your program

- `bachctl lock check` says whether Bach would take it, and why not. A `plain` program is not asked; there the command only looks whether it and what it needs is installed.
- `cargo xtask lock-stage PROGRAM` opens Bach in a window, locked by your program (ADR 0399). The password there is `bach`; `slow`, `talk` and `broken` show you a check that takes long, one that says something, and one that fails. F1 to F3 plug screens in and out, and F4 crashes your program. No real password is asked for, and your session stays as it is. For a `plain` program put `--plain` before it; such a program checks the password itself.
- `cargo xtask login-stage PROGRAM` does the same for a login program (ADR 0603). Every name may log in there, with the password `bach`. `slow`, `talk` and `broken` mean the same, `code` asks a second question, and `new` asks for a new password. The sessions are those that are installed on your computer; nothing is started. When a login is done, the window is dark for 3 seconds, and your program is started anew.
- `bachctl lock take ./my-lock`, from another console, gives the lock to a `plain` program while the session is locked (ADR 0385). It runs in that terminal, so you see what it writes. A program that speaks `guarded 1` cannot be run that way (ADR 0459): try it with `lock-stage`, then name it in the settings.
