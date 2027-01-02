# RFC 0055: Lock screen and login manager

## Status

Accepted, with the answers to the six questions at the end. Step 1 is complete (ADR 0380). Of step 2 there are the padlock and a lock that Bach sets by itself (ADR 0382), `bachctl lock` (ADR 0383), the lock key (ADR 0384), the lock by time and before the screens go dark (ADR 0393), the lock around a sleep (ADR 0394), logind's words and the person's other logins (ADR 0395), the first keyboard layout (ADR 0398), what keeps the keys and the copied text away from everything but the lock (ADR 0457), and `console-keys` (ADR 0458). Of step 3 there are the rules of the lock program's life (ADR 0381) and what follows them: starting, restarting, giving up, its own place, who may ask, the emergency key and `lock take`, for the program of the settings (ADR 0383) and for one that is run by hand (ADR 0385), only with `plain` (ADR 0459), the places that the starter keeps for the lock (ADR 0460), and the lines under the padlock (ADR 0386). Of step 4 there are the checker (ADR 0387), the guard (ADR 0388), how Bach starts it (ADR 0389), how Bach opens on its word (ADR 0390), the second lock program (ADR 0391), asking a program to prepare (ADR 0392), asking the guard whether this computer can check a password (ADR 0451), `bachctl lock check` (ADR 0452) with what goes around the lock (ADR 0453, 0458) and the stage (ADR 0399). A random test goes through steps 2 to 4 (ADR 0462). Of step 5 there are the look (ADR 0396), the program (ADR 0397), what makes it the usual lock and lets it stand in for others (ADR 0450), and how Bach locks without a `lock` line (ADR 0461). Of step 7 there are the text login (ADR 0590) and the guard of the drawn one (ADR 0591), and of step 8 the login screen itself, `bach-login` (ADR 0592), the script that greetd starts, with the PAM service of the login (ADR 0593), the rules of the login program's life (ADR 0594), and the settings file of the login (ADR 0595). ADR 0660 took the contract `plain` and `fallback` out of the settings again: what this text says about a `plain` program that Bach starts holds no more, and such a program works with `lock none`. Each step gets its own ADR (0380 to 0399, 0450 to 0469 and 0590 to 0609 are set aside).

Three pages belong to this one and are reviewed with it:

- [`plain-words.md`](plain-words.md) is the short version.
- [`attacks.md`](attacks.md) lists how lock screens, login screens and fingerprint readers were broken elsewhere, and what Bach does about each.
- [`contracts.md`](contracts.md) is for people who want to write a lock or login program for Bach. The words that the programs exchange stand only there.

It builds on ADR 0173 (the session lock protocol), ADR 0174 (how the lock is tested), ADR 0191 and 0198 (the starter and the life of the window manager), ADR 0169 (the idle clock) and [RFC 0056](../0056-interfaces-for-other-programs/rfc.md) (every tool of Bach can be replaced). It changes these earlier decisions, each to be replaced by the ADR of the step that builds it:

- **A crashed lock program** was to be started again by hand (the context of ADR 0173). Bach would start it, as often as the settings allow. The number stays bounded, as ADR 0014 rule 7 asks.
- **Locking when idle and before a sleep** was the job of an outside tool (contexts of ADR 0169 and 0174). Bach would do it.
- **ADR 0380 rule 4** leaves Bach only the console keys while the session is locked. With a `lock` block Bach also keeps the emergency key and the lock key, and `console-keys no` takes the console keys away. While another program has locked a session that Bach does not lock by itself, the rule stays as it is. The keys that quit Bach and restart the window manager do nothing while locked in either case.
- **The roadmap's scope** (§1) puts the idle daemon `bachidle` and the lock program `bachlock` outside the compositor's roadmap. With this RFC, deciding when to lock belongs to `bach-core`, and `bachidle` keeps only power policy. The lock and login programs stay programs of their own, are called `bach-lock` and `bach-login`, and `bach-core` still works without them.

What M6 built stays the base: the lock protocol, who hears keys while locked, and when a lock counts as shown.

## Summary

Bach gets a lock screen, `bach-lock`, and a login screen, `bach-login`. They share one look and one code base, so they feel like one thing. Somebody else's program can take the place of either.

Five ideas carry the design:

1. **Bach locks first and starts the lock program second.** No app hears a key from that moment, and the desktop is gone from the screens before Bach says that it is locked. A lock program that crashes, hangs or is missing can never show the desktop.
2. **The program you see has no power to unlock.** It draws and hears keys. A second, small process of Bach's, the guard, has the password checked, counts wrong tries and tells Bach the result. Bach alone opens the session. So a mistake in the drawing cannot open it. This is no wall against a program that was taken over: it runs as the person and could use `bachctl` as any of their programs can (see Security considerations).
3. **Bach keeps the programs alive.** It starts them again when they crash or hang, as often as the settings allow. When somebody else's program fails twice, Bach's own takes over, where that makes nothing weaker. When no start is left, the session stays locked, and the screen says how to get back in. Of a lock program that was not made for Bach it can only see that it is gone, not that it hangs.
4. **No code of ours decides whether a password is right.** PAM, the system's own password service, decides, in a process that does nothing else. At the login screen `greetd`, an existing small login service, runs PAM and starts the session.
5. **What a program is given depends on the contract it speaks, never on its name.** Our own two programs get nothing that another one cannot get.

The display settings window that was designed beside these two is not part of this RFC.

## Problem statement

- **The lock program is a stranger to Bach.** `hyprlock` crashed in Bach before it asked for the lock, so the session stayed open. Nothing told the person.
- **Bach does not lock by itself.** ADR 0173 waits for a lock program to ask. Between the person's key and that request the desktop is open. Before a sleep, nothing makes sure that the lock came first, so the desktop can show for a moment after the wake-up.
- **A crashed lock needs an expert.** The session stays locked and black, and the person has to log in on a text console and start another lock from there.
- **The end of Bach opens the console it was started from.** When Bach was started from a text console and crashes while locked, the shell it was started from is open to whoever is there. The keys that quit Bach did the same until ADR 0380.
- **Being away is not the same as the screen timer.** The clock that switches the screens off stands still while another console is shown (ADR 0169), so it cannot be the clock of the lock.
- **Login and lock look like two systems,** because they are.

## Goals

- G1. Once the session is locked, only a right password or an allowed finger opens it. No crash, hang, missing file, unplugged monitor, sleep or key does.
- G2. Once Bach says that the session is locked, no screen shows the desktop until it is opened. After a sleep the first picture Bach draws is a locked one. The one case Bach cannot rule out is written under Before a sleep.
- G3. A crash or a hang of a lock program made for Bach, and a crash of any other, heals without the person doing anything, as long as the settings leave a restart. With `restarts 0` nothing starts a new one, the emergency key included, and G4 is the way back.
- G4. A person who can log in on another console, or over the network, can always get back into a locked session without losing it, with `bachctl lock take`.
- G5. When the login screen does not work, a plain text login comes by itself, and the rules of the login hold there too. This covers the programs that Bach starts, not a broken `greetd` or PAM, for which there is a way back by hand.
- G6. Lock and login share the look chosen on December 23: the person's own wallpaper, blurred, a large clock and one glowing password field.
- G7. Somebody else can write a lock or a login program from `contracts.md` alone, and it gets all that ours get.
- G8. Every known attack in `attacks.md` is settled there, each in the way that its label names (criterion 2 of the Acceptance criteria): by a rule with a test, by the version of another program that closed it, as a limit, or because Bach has nothing of the kind.
- G9. Everything above is tested without real hardware, except the look on real screens, the fingerprint reader and real sleep.

## Non-goals

- Protection from programs that run as the same person (see Security considerations).
- Protection from someone who opens the machine, reads its memory or starts it from another disk. That is the job of disk encryption and firmware settings.
- Lock and login programs that also work with other compositors.
- Somebody else's guard. Another way to recognise a person goes into the system's PAM files, and who wants no guard uses a `plain` lock program.
- Switching between people while one session stays locked.
- A picture that never flickers between login and desktop. The console goes through text mode for a moment.
- Notifications, music controls, widgets or a virtual keyboard on our lock screen.
- Automatic login, and a login into a session that is already open.
- Packages for distributions other than Arch. The design must not stand in their way; see Linux distributions.
- An own replacement for `greetd` or PAM.

## Existing implementations and prior art

How they were broken is in `attacks.md`. What we take from them:

- **`ext-session-lock-v1`** already says that a compositor must not unlock because the lock program died. Bach keeps that (ADR 0173).
- **swaylock** asks PAM in a child process, and calls only `pam_authenticate` and `pam_setcred`. We take that over.
- **hyprlock** copied the picture of the desktop for its background and crashed in a compositor that does not offer such copies. Our lock never asks for a picture of the desktop.
- **gdm** has one PAM service for the password and one for the finger. The manual of `pam_fprintd` names this as the way to offer both, since PAM itself asks one after the other.
- **Phones** want the password after a restart, after some days without it and after a few misses of the finger. We take that over.
- **greetd** is a small root service. It starts a login program as an unprivileged user, talks to PAM for it, and starts the session once the login program has ended. ReGreet and gtkgreet are login programs for it that run inside a small compositor.
- **tuigreet and agreety** are text logins for greetd. Both let anyone at the keyboard type a command before the login, and run it as the person who logs in next (own reading). So the text login behind ours is neither of them.
- **gdm and KDE's Plasma Login Manager** use the desktop's own compositor for the login. That is what makes login and desktop feel alike, and what we do with Bach.

## Proposed architecture

```text
 lock                                       login

 bach-core (the person's)                   greetd (root)
   locks and opens the session                PAM, starts sessions
   starts and restarts both                   starts, as its greeter user
     |                 ^                        |
     v                 | "yes"                  v
 lock program        the guard              bach-login-start (script)
 (bach-lock)  ---->    counts tries,            |
   draws,    password  waits after a no         +--> bach --login
   hears keys,         |                        |      starts and restarts both
   no power to         v                        |        |                 |
   unlock            a checker                  |        v                 v
                       PAM, one try,            |    login program ---->  the guard
                       then gone                |    (bach-login)  answers  talks to greetd
                                                |      draws, no power
                                                |
                                                +--> when that fails: the text login,
                                                       the same guard, on the console
```

### Bach's part for the lock

#### Locking

1. **Bach can lock without a lock program.** `Shut` in `wayland/lock.rs` gets a state for "Bach locked, no lock program yet". It behaves as today's "the lock program left": each screen draws no picture of any app, and no app hears a key or the pointer. The rules of ADR 0173 and 0174 for monitors that come and go apply as they are.
2. **"Asked" and "shown" are two things.** From the moment of the request no app hears anything. The session counts as *shown locked* only by ADR 0173 rule 4: every lit screen has shown a frame drawn under this lock, and every screen going dark is dark. Bach's own request gets its own lock number, as a lock program's does. A frame of the desktop that the graphics card is still drawing, or that is already on its way to a screen, never counts for it. Such a frame is dropped if it was not handed over yet, and waited for if it was. `bachctl lock` answers and the lock program hears `locked` only once the lock is shown, also when no lock program ever starts. logind is told at the request already (ADR 0395).
3. **What locks the session:**
   - Bach's lock key, see rule 7;
   - `bachctl lock`, which another key can be bound to in `wm.kdl`;
   - time without use, after `after-minutes`;
   - the screens going off, see the next rule;
   - logind's notice that the machine is about to sleep;
   - a sleep that nobody announced, which Bach finds by the kernel's clocks (ADR 0020);
   - logind's `Lock` signal for Bach's session, which `loginctl lock-session` sends.

   logind's `Unlock` signal is ignored and noted in the black box. Bach tells logind with `SetLockedHint` whether the session is locked.
4. **Dark means locked.** Before Bach switches the screens off, by the clock of ADR 0169 or for `bachctl screens off`, it locks. A person who sees dark screens takes them for locked. Only with `after-minutes 0` it does not. While the session is locked, the screens go off after one minute without use, or never when `screens-off-after-minutes` is 0. On a dock with the laptop's lid closed, logind can take dark screens for missing ones and put the machine to sleep. It can do so today after ten minutes (see the roadmap, end of M4), and the one minute makes it come sooner. The session is locked then, so this is no hole. ADR 0393 says why nothing is built against it and which two settings avoid it.
5. **The time without use has a deadline of its own.** It is counted from the last use with the clock that goes on during sleep. It also runs while another console is shown. When Bach gets its console back and the deadline has passed, it locks before it draws a frame or passes on an event.
6. **The person's other desktops are asked to lock too.** When Bach locks while it has the display, it asks logind to lock every other session of the person that sits at a screen of this machine (ADR 0395). logind only passes that on, so a desktop that does not listen stays open. `bachctl status` names each other session that does not say that it is locked. When Bach locks in the background it asks nobody, so that two of them cannot go on locking each other.
7. **The lock key belongs to Bach.** It is `Ctrl+Alt+Shift+l`, or the key that `key` in the `lock` block names. Bach takes it before the window manager and every app: also when no window manager runs, when one is busy with a round, and when an app fills the screen or holds the pointer. It works in every keyboard layout. The letter counts in the layout in use or in another one of the settings, as with the window manager's keys (ADR 0196). When none of them has it, as with Hebrew and Russian alone, the key counts that stands in its place on a US keyboard. When the keyboard of the settings cannot give the `key`, the usual one locks and Bach says so; it looks at that again whenever the `keyboard` block changes (ADR 0384). So a picture that only looks like the lock cannot keep the key from Bach, and the real lock comes over it. A key in `wm.kdl` that runs `bachctl lock` is a convenience beside it and promises none of this. While the session is locked, the lock key goes to nobody and ends the finger until a right password (see Fingerprint). Without a `lock` block there is no such key.

#### While it is locked

1. **Only the lock is drawn, over black.** Whatever a lock surface does not cover or leaves see-through is black. While no lock program shows anything on a screen, Bach draws a small padlock there. It is a fixed picture inside Bach. It tells the person that the machine is locked and not broken.
2. **Every key goes to the lock program,** except three kinds that Bach keeps for itself: the console keys, the emergency key and the lock key. The key or button that lights dark screens again goes to nobody. Keys for volume, brightness and media go to the window manager instead, also on dark screens, when the settings allow it (ADR 0510).
3. **The console keys work while locked,** because another console is the way to rescue a session whose lock does not. With `console-keys no` in the `lock` block, `Ctrl+Alt+F1` to `F12` do nothing while the session is locked, also after Bach gave up. Only a login over the network can rescue it then.
4. **The keyboard starts in the first layout of the settings,** so that a password does not fail because of the layout used last. The opening brings that one back.
5. **Nobody with the keyboard has a clipboard,** whichever lock program runs. The lock is offered nothing that was copied, and what it copies is not taken. Helpers outside a sandbox, which use the clipboard without the keyboard, go on, so that a password store can take a password out of it (ADR 0457).
6. **The text console beneath Bach gets no key.** Bach runs on a console of the system. The kernel passes no keys to that console while Bach is there, but `SysRq`+`R` brings them back, where the system allows it. Then a password typed at the lock would also stand on the console, for anyone to read or for a shell to run once Bach has ended. So from its start to its end, also as the login, Bach keeps the console from showing keys and from turning them into signals, and it throws away what arrived there: after each turn of its main loop, so after each key and at least once a second, and before it ends. While locked it also ignores the signals `INT` and `QUIT`, and `TSTP` never stops it. `TERM` and `HUP` still end it (ADR 0457).
7. **Monitors can still be changed** by `bachctl output`, a screen tool or a settings window, as today. RFC 0056 has the reason: it lets a dock be set up and a dark screen be repaired from another console.

#### The lock program

1. **Bach starts the program that the settings name,** through its starter (ADR 0191). How it talks to it depends on the contract, see Somebody else's program. One place is kept free for it beyond the limit of 256 clients, so that a session full of apps can still be locked and opened.
2. **Only that program may lock,** or Bach's own where that stands in for it, or the one that `bachctl lock take` handed out. Bach checks this when the request comes, not only when it offers the protocol, since a program may hold the protocol's object from before the settings changed. Without a `lock` line Bach locks with its own lock where it knows that the password can open it, and other lock programs may still lock while the session is open (ADR 0461). With `lock none`, or where Bach does not lock by itself, everything stays as it was: any app outside a sandbox may ask for the lock, and Bach locks when it does.
3. **The emergency key restarts what you see.** `Ctrl+Alt+Shift+Return` opens a terminal while the session is open. While locked it goes to the lock program today. With a `lock` block it instead ends the lock program and starts the next one. It never touches the guard, so nobody can use it to guess faster. Each press counts as one of the allowed restarts, since a stranger can press it too. When none is left, or with `restarts 0`, it does nothing.
4. **Bach's own programs come from the build that runs.** At its start Bach's starter opens the guard and `bach-lock`, which lie beside `bach-core`, and later starts them from those open files. It never looks for them in `PATH`. So an update of the system while Bach runs cannot mix two builds. When the settings name that very `bach-lock`, it is started the same way.

The rules for starting, pausing, taking over and giving up go into `bach-model` as a pure part (`locker`), beside `keeper`. `bach-core` carries out what it says.

#### Before a sleep

1. Bach locks and tells the guard, which ends every check that runs (see The guard). It ends a lock program that has heard a key, and with it whatever was typed, and starts it again after the wake-up. Then it shows a locked frame on every lit screen, for which it waits up to 1 second, and switches the screens off, as today. Only when the display says that they are dark, or when each has shown a locked frame, does Bach let the sleep go on.
2. When no locked frame could be shown and switching off fails too, Bach tries to switch off again. It holds the sleep for that nearly as long as logind lets it, 5 seconds by default. ADR 0019 let the sleep go after one failed try; with a `lock` block this replaces it. ADR 0394 says why the locked frame comes first.
3. **The limit of this:** when both fail, or logind's time runs out, the machine sleeps with the old picture in the graphics card. The kernel may show that picture for a moment after the wake-up, before Bach runs. No key reaches an app then, and Bach's first own frame is a locked one. Bach writes this in the black box and says it in `bachctl status`.
4. A sleep that nobody announced has the same limit. Bach finds it before it reads an event or draws (ADR 0020), and locks right there.

#### Opening

1. Bach opens the session when the guard says yes for the lock that is on now, the machine is not going to sleep or asleep, and Bach has the display. The yes belongs to the guard that sent it, and says whether a password or a finger was right.
2. **No key goes over from the lock to an app.** Bach first waits until no key is held down. Until then every key still goes to the lock program. After 2 seconds it opens anyway, and a key still held is told to no app, neither as held nor as let go, until it was let go and pressed again. **The wait decides nothing.** When it ends, by the last key or by the 2 seconds, Bach checks step 1 again: the same guard, the same lock, the same sleep, the display. For a finger it also checks the rules under Fingerprint again, so that a newer key press, the lock key or `bachctl lock no-finger` during the wait still counts. A sleep, a new guard, `bachctl lock take` or giving up in between ends the wait too. In all these cases the session stays locked.
3. Bach then tells the lock program `finished`, which the protocol has for a compositor that unlocks in a way of its own.
4. An `unlock_and_destroy` from a guarded program opens nothing. Before `finished` it counts as the program having gone. After it, it is the way the protocol wants a program to clean up, and means nothing more.
5. With the opening, the counts start anew: wrong passwords, misses of the finger, and restarts.

### `bach-lock`

A new crate `crates/bach-lock` with two programs, `bach-lock` and `bach-login`, over one shared drawing part. It knows nothing of PAM.

- It has one lock surface for each screen. Every screen shows the background and the clock. The screen with the pointer, or the first one, also shows the password field.
- It shows the keyboard layout, says when Caps Lock is on or Num Lock is off, and how many wrong tries there were since the session was locked.
- **Drawing** is our own code over `tiny-skia` for shapes, and `harfrust` and `skrifa` for text in place of `cosmic-text` (question 5, ADR 0396). The font for the field and the messages is built in.
- **The background** is a picture file that `lock.kdl` names. `bach-lock` reads, shrinks and blurs it while the session is open, when Bach asks it to prepare, and keeps the result as plain colours in the person's cache folder. At the lock it reads only that. No picture format is decoded while the session is locked. Without a file, or when it cannot be read, the background is a plain gradient.
- From the second start under one lock on it uses the gradient and no saved picture, since a picture may be what broke it.
- **What it sends:** a password only when Enter is pressed in a field with something in it. Enter in an empty field, Enter held down and Enter during a check or a wait do nothing. An entry that gets longer than 511 bytes is void as a whole, with a message: it is never cut, and the field takes nothing more until Enter or Escape ends the entry, which sends nothing.
- What was typed is wiped as soon as it was sent, on Escape and after 30 seconds without a key. During a check or a wait it stays in the field, and a later Enter sends it.
- It never asks for a picture of the desktop and opens no network connection.

### The guard

`bach-guard` is a program of its own, in a crate of its own. Bach starts it with each lock, and it stays until the session is open. It draws nothing and has no Wayland connection. It has a private line to Bach and one to the lock program that is running. When Bach starts a new lock program, it hands the guard a new line and closes the old one. The guard itself goes on.

**How the lines are handed over.** The starter gives a program at most one open handle (ADR 0191), and that stays. It is the program's line to Bach. Everything else comes over that line from Bach once the program has said that it is there: Bach makes a pair of sockets for guard and lock program and passes one end to each. The guard's line to Bach is never passed to anyone.

- **It starts with a clean environment:** the language and nothing else that a program of the person could have set, such as another address for the system's message bus or a library to load first.
- It takes a password from the lock program, gives it to a checker, and tells the lock program what to show.
- **It counts, and Bach keeps the number.** The guard tells Bach before it starts a check. From then on the check counts as wrong until it says yes, **whatever ends it**: a no, a crash, the time limit, a sleep, a closed lid, a guard that was killed. A right password opens in less than half a second and a wrong one takes longer, so a check that could be cut off for free would be a free guess.
- **It waits after a wrong try:** 2 seconds after each of the first four in a row, 30 seconds from the fifth on, 5 minutes from the twentieth on. The waits go on during a sleep. Neither a new lock program nor a new guard makes them shorter: a new guard first waits what is left. A wait holds back passwords, not the finger, which has a count of its own.
- **On a yes it tells Bach,** with the number of the lock and the number of the sleep it belongs to, and whether it was a password or a finger. Bach raises the second number at each sleep, announced or found. A yes with an old number is worth nothing: a password that was being checked when the lid closed does not open the machine afterwards.
- **When the guard dies, its checkers die with it, and the lock program goes too,** because its line to the guard has closed. Bach starts both anew, by the same pauses and out of the same number of restarts as after a crash of the lock program, and tells the new guard the counts. The pair uses up one restart. The lock program is not blamed for it, so the same one comes back, except with the last start (see Who takes over). When no restart is left, Bach gives up, see Lifecycle.
- It says every 5 seconds that it is well, as a lock program does, and is ended after 15 seconds of silence.

### The checker

The guard starts `bach-guard --check SERVICE` anew for each try.

1. It gets one password over a pipe, or nothing for a finger.
2. It asks PAM about the user the process belongs to. The name comes from the user id, never from outside.
3. It answers one question of PAM with the password. A second question gets no answer, which PAM takes for a no.
4. It calls `pam_authenticate`, and `pam_setcred` after a yes. As in swaylock, it does not call `pam_acct_mgmt`: the person is logged in already, and an expired password must not cost them the session.
5. It writes messages from PAM, then one answer, and ends. One process serves one try.
6. **Only the exact answer for "yes" from a checker that then ended with code 0 is a yes.** Anything else is a no: another answer, no answer, two answers, a crash, or no end in time. A password has 30 seconds and a finger 60. Then the guard kills the checker and waits for its end.
7. **It cannot outlive the guard.** The kernel kills it when the guard dies. In case the guard hangs, it also has a time limit of its own, 5 seconds after the guard's.
8. PAM's own messages, such as "the account is locked for 10 minutes", are shown as plain text, at most 200 characters.

A password check works without root: `pam_unix` starts the system's helper `unix_chkpwd`, which checks only the password of the person who runs it.

**The service file must do the checking itself.** Linux-PAM uses its catch-all service `other` when a service file is missing, and also when the file has no `auth` line. If `other` lets everyone in, so would we. So before each try the checker reads the service file. It must be readable, belong to root, be writable only by root, and have at least one `auth` line that names a module, not only lines that include other files. If not, the answer is no and PAM is not asked. In the files we bring only "success" of a module is good, every other answer is a no, and the last line refuses.

### Fingerprint

A finger is a convenience beside the password. It can be copied, and its owner can be made to use it. So whatever goes wrong with it ends at the password. It opens only the lock, never the login (question 2). The guard starts a checker with a service of its own for it, and Bach keeps the counts here too.

1. **It counts only while nothing is typed.** The lock program tells the guard when a key was typed into the empty field and when the field is empty again. In between, and while a password is being checked, no finger is taken. Otherwise the rest of a password could be typed into a chat window that just came back.
2. **A finger that is overtaken by a key loses.** The first key can be on its way to the lock program when the finger matches, so the guard cannot know of it. Bach can, since it sends the keys. The lock program names the last key press it handled while the field was empty, and the guard puts that on a finger's yes. Bach opens only when that is the last key press it sent to this program. Otherwise it drops the yes, and the finger is asked for again.
3. **Three misses without an opening in between end the finger until a right password.** Nothing else brings it back: no dark screen, no new guard, no sleep. As with passwords, a check counts as a miss from its start, whatever ends it. That keeps a fourth from starting. It does not stand in the way of the third itself, which still opens when it matches. The miss is taken back in one case only: the guard itself ended it, because of a key, a sleep, a rest of the reader, a change of the USB devices or its time limit, **and** no finger was on the reader from its start to its end. `fprintd` tells when a finger comes and goes, and the guard listens the whole time, so a short touch before the key counts. Some readers never tell (own reading of three drivers of `libfprint`). So the guard believes "nobody touched it" only of a reader that has told of a touch before. A guard that died, a reader that vanished and an `fprintd` that went away leave the miss counted.
4. **After 48 hours without a password no finger is taken** until a right one. The time counts from the last right password or from Bach's start, with the clock that goes on during sleep and that nobody can set. `password-after-hours` changes it.
5. **The person can switch it off in a moment.** `bachctl lock no-finger` locks, and no finger is taken until a right password. The lock key does the same when it is pressed while the session is locked: once locks, twice leaves only the password. Both also stop a finger that has matched while Bach waits for the keys to be up.
6. **Only a reader that is built into the machine.** Otherwise a small USB device could pose as a reader and say yes. That it was there when Bach started, or when a right password was typed, proves nothing: a false one can be there all the time. So the guard asks the firmware of the machine, which says for each USB port whether it is a plug or wired to something inside.
   - **First the guard finds out which device the reader is.** `fprintd` must know exactly one reader, but it does not say where that one is attached. So two signs have to agree. Of all USB devices that are attached, inside or on a plug, exactly one is on the list of readers that comes with `libfprint`. `fprintd` offers every device on that list, so its one reader must be this one. And while our check runs, exactly one USB device more than before is held by a program (`/sys/bus/usb/drivers/usbfs`), it is this one, and it is free again afterwards. When the two do not agree, no finger counts, also when it is only because some other program took some other device at that moment.
   - **Then every port from that device to the machine must say `hardwired`** in `connect_type`. That is the firmware's word. The word `removable` beside it is not used, since there the kernel also believes a hub, and a hub that is plugged in can say anything.
   - The guard looks before the sign for the finger is shown, and again before it passes on a yes. When a USB device came or went in between, the yes is dropped. The guard also hears of such a change at once: it takes the sign away, ends the check and looks again from the beginning.
   - Whatever cannot be told for certain means password only: a firmware that says nothing, a reader that `libfprint`'s list does not name, two readers, or a reader that is not on USB, for which the ADR of that step may find a way. A reader on a cable never counts. `bachctl lock check` says why.
7. **The sign for the finger shows only while our own checker holds the reader.** A touch for something else, such as `sudo` in another window, is then never meant by it.
8. **The reader rests** while all screens are dark, and after a minute in which nobody used the machine. The next key or movement brings it back.

A finger checker that does not end holds up only the next finger, never the password.

### Somebody else's program

The settings name the lock program and the contract it speaks. `contracts.md` describes each contract, with a table of what holds for every lock program and what only for a guarded one.

- **`guarded 1`** is for programs made for Bach. Whoever wrote it, such a program gets what `bach-lock` gets: the guard, the finger, the recovery from a hang.
- **`plain`** is for every program that speaks only `ext-session-lock-v1`, such as `hyprlock` or `swaylock`. It checks the password and unlocks by itself, as every lock program does today.

**With `plain`, G1 holds only as far as that program keeps it.** With `hyprlock --grace 5`, for example, each start opens on any key for 5 seconds, so each restart would open an old lock. Such a program must be set up without a grace time. Our instructions say so and our example for `hyprlock` has none. Bach cannot see it. Nor can it see that such a program hangs, since the lock protocol has no sign for being well. It is never ended for being silent; the person presses `Ctrl+Alt+Shift+Return`. At a sleep Bach ends it and starts it again after the wake-up, since it cannot tell whether an answer belongs to before the sleep. The rule about keys that go over to an app holds for it too. The rules about the finger do not: Bach cannot see whether such a program took one.

**Only Bach's own lock ever stands in for another, and only where that makes nothing weaker.**

- **For a guarded program it always may.** The guard decides either way, so only the look changes.
- **For a `plain` program only with `fallback yes`.** Bach does not know what such a program asks for. It may want a key in a USB port besides the password, and `bach-lock` asks for the password alone. So Bach does not guess: without that line nobody stands in, not after a crash, not when the program is missing at the start, and not when saved settings name one that does not work. Our example for `hyprlock` has the line, since it asks for the same password.
- **While it stands in for a `plain` program, only the password opens.** The settings say nothing about a finger there, and the person may not know that one would count.

**Bach finds out early whether the program fits.** It asks a guarded program to prepare: at its own start, when saved settings change the `lock` block, after each opening of the session, and on `bachctl lock check`. The program must name its contract within 2 seconds and be ready within 10. It uses the time to read its settings and make its picture. When it names a contract that Bach does not speak, Bach answers with those it does. Of a `plain` program Bach only finds out whether it is there. When a program does not fit, `bachctl status` says why, and at the next lock Bach's own stands in where it may. Where it may not, a lock starts the named program all the same, and nobody else. It asks the guard as well, wherever the guard is needed: whether PAM's service file is there and does the checking itself, and whether PAM can load what that file names. Nobody is asked for a password for this.

**A lock never waits for this.** When one is asked for while a program prepares, Bach locks, ends that program and starts it again for the lock.

**Who takes over when a program fails under a lock:**

1. The first time it fails, the same program is started again.
2. From its second failure on, Bach's own `bach-lock` comes, until the session opens. It also comes for the last start that is left, whoever used up the ones before, because nothing follows after it. So with `restarts 1` the only restart is `bach-lock`, also when it was the guard that died.
3. A program that turns out not to fit is not tried twice. `bach-lock` comes at once, and that uses up a restart too.
4. Where `bach-lock` may not stand in, or cannot because a file or its PAM service is missing, the named program gets all restarts instead. `bachctl lock check` says so before.
5. With `restarts 0` nobody takes over.

A press of the emergency key counts as a failure of the program. A guard that died does not, although it uses up a restart: the same program comes back, unless this is the last start.

### Bach's part for the login

`bach --login` is `--tty` with everything taken away that a login screen does not need:

- It starts locked and can never be opened. The end of a login is the end of this Bach.
- It opens no Wayland socket. The only client is the login program it starts, on its own connection.
- It has no window manager, no `Xwayland`, no emergency terminal, no quit keys, no lock key and no `bachctl` socket. It takes no commands but the few words of the login contract. The console keys always work.
- It reads one settings file, `/etc/bach/login.kdl`, and never one of a person.
- **It keeps the login program and its guard alive** by the rules of the lock: the sign of life every 5 seconds, the same program once more, then Bach's own. When the guard dies, both start anew, and that is one failure. A login program that has shown nothing on any lit screen for 30 seconds counts as failed too. A machine with no monitor waits.
- **After five failures in all it gives up** and ends with an exit code that says so. How long a run lasted does not matter: a program that freezes 55 seconds after each start would otherwise stay for ever. Only the ends that Bach itself brings about at a sleep do not count.
- **It also gives up when the login runs but cannot let anyone in.** When the guard finds that no login is possible, because the list of sessions cannot be read or greetd answers only errors, the login program shows the reason for 10 seconds. Then Bach gives up. A person who sees that the login does not work need not wait for any of this: `Ctrl+Alt+Shift+Return` makes Bach give up at once. The text login that comes then is as strict as the first one, so nobody wins anything by asking for it.
- **When Bach itself hangs,** its watchdog thread (ADR 0109), which only writes a note in a normal session, ends the process after 30 seconds. In login mode that thread is the first thing Bach starts and the last thing that stops, so it also covers the opening of the seat, the screens and the keyboards, and the way out, which may take 10 seconds. If it cannot be started, Bach ends with a failure. There is no session to lose. The kernel then takes the display back and the script goes on.

### The guard at the login

`bach-guard --login` stands between the login program and greetd. It is the only program of ours that is told `GREETD_SOCK`. A login program sees only questions and answers, so somebody else's cannot get the following wrong. The text login is the same guard with a front of its own, so all of this holds there too.

- **The conversation.** greetd passes on what PAM asks. The guard passes each question on and says whether the answer is secret. A notice or an error is only shown, and the guard answers it with nothing. There may be several questions, such as a new password after an old one ran out. An empty answer to a secret question is not passed on. Each question has a number and each answer names it. An answer to an older question is thrown away unread, so that a password sent just as the guard gave up waiting is never taken for a name.
- **greetd holds one half-done login at a time, and keeps it after a no and after the login program is gone.** So the guard sends `cancel_session` when it starts, for each new login program, after each no, when the person changes the name or gives up, and when a question stayed unanswered for 2 minutes. Only when greetd has answered does it begin a new login.
- **A yes from PAM is not a session yet.** The guard then asks the login program which session to start, passes that on to greetd and waits for the second yes. Only that lets Bach end with code 0. When greetd refuses, the guard cancels, says so and asks for the name again. When no answer comes within 5 seconds, Bach ends with a failure. If greetd had planned the session after all, it ends the greeter by itself and starts the session.
- A question to greetd that is not answered within 60 seconds also ends Bach with a failure at once: another start would only wait another minute. So a login never waits for ever behind a picture that looks fine.
- **A sleep ends every half-done login.** Before a sleep, or as soon as one is found, Bach ends the login program, and starts it again only after the wake-up. What was typed is gone with it. So nobody can press Enter on a password that someone else typed before the lid closed. An answer can be faster than Bach after the wake-up, so the guard checks by itself. It notes how long the machine has slept in all **before it asks for a name**, and keeps that one note until the end of that login. It compares it before each word it passes to greetd and before it asks for the session. When the machine slept in between, it passes on nothing more from this login program, cancels, and waits for the next one. The comparison is ADR 0020's test for a jump of the clocks, not plain equality, since two readings differ a little also without a sleep. A clock that cannot be read counts as a sleep.
- **When greetd has already planned the session, it cannot be called back.** So the guard does not have greetd start the session itself, but `bach-guard --begin`, and gives it that same note. It runs as the person and compares the note by the same test before it turns into the session. When the machine slept in between, or a clock cannot be read, it ends and the login comes again. No session is lost, since there was none yet. This holds for every session on the list, and for the shell of the text login. greetd would run `/etc/profile` and the person's `~/.profile` before that, and these files can start programs. So our settings for greetd say `source_profile = false`, and `bach-guard --begin` runs the two files itself, once the note has passed. It compares the note again when they are done, so a sleep during a slow profile also brings the login back. What the profile started by then stays.
- **From then on the session is on its own.** The person's Bach needs a while until its first picture, so it compares the note once more. When the machine slept, it starts locked. When it cannot find out whether there is a `lock` block, because the settings and the kept copy could not be read in time, it ends before it shows a picture or starts a program, and the login comes again. Only when it knows that there is no `lock` block does it come up open; without a `lock` line it first has to find out whether the password can open its lock (ADR 0461). Another desktop, or a shell, that has begun does what it does at every later sleep too. That is a limit, for the moment before it can lock by itself.
- **Sessions** come only from `/usr/share/wayland-sessions` and `/usr/local/share/wayland-sessions`. greetd hands the command to a shell, so a command must never come from a folder a person can write to, nor from the keyboard. The guard gives each session on its list a number, and only such a number can be chosen. It asks for the choice last, after the right password, so nobody can leave one behind for the next person.
- **An error is shown as an error.** It is never taken for a machine without users, as happened to gdm. There is no first set-up, no guest, no automatic login, and no way into a session that is already open.
- **It remembers who logged in last,** the name, the user number and the session, in `/var/lib/bach-login`, and only once greetd has taken the session. What stood in the name field before that is written nowhere: people type their password there by mistake.
- greetd's protocol is a length and a piece of JSON. We write that small part ourselves, with a limit on every length, because the `greetd_ipc` crate is GPL-3.0, which `deny.toml` does not allow. It also lets us keep each secret in a buffer that is wiped.

### `bach-login`

- It shows the same picture as the lock, plus a name, the list of sessions, and buttons for sleep, restart and power off. Bach passes those three on to logind.
- It speaks `login 1` and knows nothing of greetd or PAM. Another program that speaks it can take its place with one line in `/etc/bach/login.kdl`.
- A login program for greetd that exists already, such as `tuigreet`, needs none of this. greetd can start it in place of `bach-login-start`. The rules of the guard do not hold then.

### The way back to a text login

greetd ends when its login program ends without a session, and systemd starts it again, but at most five times in 30 seconds. After that there is no login at all. So greetd starts a small script, `bach-login-start`, which stays until somebody has logged in:

1. It runs `bach --login`. When that ends with 0, so does the script.
2. When Bach says that it gave up, or has failed in another way for the third time, the script runs the text login, `bach-guard --login --text`, which first puts the console back into text mode (ADR 0593). When that ends with 0, so does the script.
3. When the text login ends in any other way, the script starts it again, after pauses of 1, 2, 4 and 8 seconds. After five failures in a row it writes "The login does not work. Press Enter to try again, or Ctrl+Alt+F2 to log in there." and waits. Enter begins again with step 1. So nothing is tried without end, and whoever wants to log in is there to press it.

It runs both as its children and never turns into one of them. So greetd sees one login program that never failed, and nothing depends on systemd starting greetd again.

**The text login is the guard at the login with a plain front of text.** It needs no Bach, no graphics and no login program. It asks for a name, then for what PAM asks, line by line. The console never shows keys by itself here: the text login writes the letters of a name, and nothing for a secret. So a password that somebody types before the question is there is not shown either. `login` shows it, on a slow machine. Everything under The guard at the login holds: what greetd still holds is cancelled first, a question waits 2 minutes, a wrong password costs nothing but another try, and a sleep ends a half-done login. The console keeps keys that were typed before Enter, so the text login throws those away after a sleep and each time before it asks for a name. The keys that end or stop a program on a console do nothing. It neither shows nor keeps who logged in last.

**What to start is asked last here too.** After the right password it lists the sessions by number, and as the last one the person's own shell. The shell can be chosen also when the list cannot be read.

**Why not a text login that exists.** `tuigreet` and `agreety` let anyone at the keyboard type a command before the login, keep it after a failed try, and run it as the person who logs in next. A password typed into them waits over a sleep for whoever presses Enter. `agreety` ends after five wrong passwords (all by own reading). Each of these undoes a rule of the login behind it.

**What the script cannot help with.** greetd looks for its PAM service file before it starts any login program, and the text login uses the same service. When that file is missing or refuses everyone, when greetd never answers again, or when `bach-guard` itself is broken, neither login works. For that there is console 2, where the system's own `login` shares nothing with us but PAM:

- `sudo bachctl login setup gui|tui` looks whether all parts are there, copies them to `/usr/local/lib/bach` when it is run out of a build, and tries the service with a password before it changes anything ([ADR 0601](../../adr/0601-one-command-sets-our-login-up.md)).
- It keeps greetd's old settings beside the new ones. Another login is turned on as usual, for example with `sudo systemctl enable --force sddm`.
- The text consoles from 2 on do not use greetd but `login`. They are the place to run that command.

### The person's look on the login screen

The login screen runs as another user and cannot read the person's files. So the person's Bach leaves small files for it, named by user number. Both lie in `/var/lib/bach-looks`, because `/var/lib/bach-login` is closed to everybody but the login (ADR 0607, ADR 0608):

- a blurred background, always 256 by 160 dots of plain colour and the three colours of the theme (ADR 0645), 122,889 bytes. It comes from the lock program, which passes it to Bach when it has prepared. Any guarded one can;
- where the monitors stand, with scale, turn and flip, and which is the main screen, in the words of the settings file, at most 16 KiB. Bach writes it itself, once the screens stand still.

The folder can be written by everyone and listed by nobody, and each file belongs to whoever made it, as in `/tmp`. Such a name can hold anything, so the Bach of the login:

1. opens it relative to the folder, without following links and without waiting, because a pipe with nobody at its other end would otherwise stop the login for good;
2. asks the opened file, not the name, whether it is an ordinary file, belongs to that user number and has the right size;
3. reads it once into its own memory, never more than that size, and checks the form there.

It does this for the person who logged in last, in a thread of its own, and hands the picture to the login program. **Writing is as careful as reading.** Another user can put something under the person's number first. So Bach makes a new file under a random name, which must not exist, writes it, and then gives it its real name in one step. It never opens what is already there. In such a folder the system refuses to replace a file of another user; then nothing is shared and `bachctl status` says why. A thread of its own does this too, never the main loop. The same thread removes the file, one job after the other in the order they were asked for, and it drops a job for writing when a newer one waits. So a slow writer cannot bring the picture back after the person turned it off.

Whatever fails while reading, the login screen shows the plain gradient. There is no picture format to decode, so a bad file cannot attack a decoder.

**It is off unless the person asks for it** with `show-on-login yes`, since others can then see it. Without that line Bach removes the file, and leaves only the three colours of the theme (ADR 0684), at each start and each time it reads its settings, also when these have a mistake and Bach has no copy that worked. What another user copied before that cannot be taken back.

The monitor part can only place, scale and turn, and name the main screen. It cannot switch a monitor off or make it mirror another, so nobody can make the login invisible. It counts only when `/etc/bach/login.kdl` says nothing about monitors.

## State ownership

| State | Owner | Who may change it |
|---|---|---|
| Is the session locked | `bach-core`, `wayland/lock.rs` | Bach locks and opens; a `plain` lock program opens through its own connection |
| Has every screen shown the lock | `bach-core`, by the lock's number | The display |
| The number of the lock and of the sleep | `bach-core` | Bach |
| When programs start, wait, take over or are given up on | `bach-model`, `locker` | Events told by `bach-core` |
| Wrong tries and when the last one was, misses of the finger, when the last right password was, `no-finger`, whether the reader tells of touches | `bach-core`; the guard has a copy | What the guard tells Bach; `bachctl lock no-finger` and the lock key |
| What is typed so far | The lock program, in one buffer | The keyboard |
| Is a password right | PAM | Nobody of ours |
| The system's own waits | PAM (`pam_faillock`) | PAM |
| A half-done login | greetd | The guard at the login, which cancels it |
| Who logged in last | A file in `/var/lib/bach-login` | The guard at the login |
| Is a person logged in, and their session | greetd and logind | greetd |
| The settings for lock and login | `config.kdl`, `lock.kdl`, `/etc/bach/login.kdl` | The person; the administrator |

A lock program holds nothing that matters. It can be killed at any moment and started again.

## Lifecycle and state transitions

### The lock

| State | Event | What happens | Next |
|---|---|---|---|
| Open | Something asks for the lock | Apps hear nothing any more; Bach starts the lock program, and the guard when it is guarded | Locked, starting |
| Open, and Bach does not lock by itself: `lock none`, or no `lock` line and a password that may not open the lock (ADR 0461) | `bachctl lock`, or logind asks | Refused, with the reason; noted | Open |
| Locked, starting | The program asks for the lock | Granted; `locked` is sent once the lock is shown | Locked, held |
| Locked, starting | 10 seconds without asking, or a contract that does not fit | Program is ended | Locked, waiting |
| Locked, starting or held | The program ends or loses its connection, or a guarded one is silent for 15 seconds or breaks the form | Screens show the padlock | Locked, waiting |
| Locked, starting or held | The emergency key, with a restart left | Program is ended, the next one starts at once | Locked, starting |
| Locked, waiting | The pause is over, or the emergency key | The next program is started | Locked, starting |
| Locked, waiting | No restart is left | Bach gives up | Locked, given up |
| Locked, starting, held or waiting | The guard dies, is silent for 15 seconds or breaks the form | The lock program is ended too. With a restart left both start anew, and the guard is told the counts so far. With none, Bach gives up | Locked, waiting, or Locked, given up |
| Any locked state | `bachctl lock take` | Program and guard are ended, the new program gets the lock | Locked, starting |
| Any but given up | The guard says yes for this lock and this sleep | Bach waits for the keys to be up, checks again, then opens | Open |
| Locked, held by a `plain` program | It asks to unlock | As with a yes of the guard for a password | Open |
| Any locked state | The lock key, or `bachctl lock no-finger` | No finger counts until a right password. With a `plain` program the key does nothing and the command says that it cannot do this | Same |
| Any locked state | The guard says yes for an older one, or a guard that was ended does | Nothing; noted | Same |
| Any locked state | A sleep, announced or found | Running checks end, the sleep's number goes up. A program that heard a key, and every `plain` one, is started anew | Same |
| Any locked state | Monitors come and go, console switch, settings change | Nothing changes about the lock | Same |

- **How often:** `restarts` says how many starts may follow the first one, 5 unless the settings say otherwise. One number is shared by all of them: the lock program after a crash, a hang, a start that never asked for the lock or a contract that does not fit; the guard after it died or fell silent, together with its lock program; the emergency key. How long a run lasted does not matter. The count starts anew in two cases only: when the session opens, and when somebody takes the lock with `bachctl lock take`. So nobody wins more by waiting. The starts after a sleep do not count, since Bach itself ended those programs.
- **Pauses:** a new try comes at once, then after 1, 2, 4 and then always 8 seconds. There is always at most one lock program and one guard.
- **Giving up is one step.** Bach ends the lock program and the guard, takes back their lines, and ends a wait for keys. A yes that arrives after that opens nothing. The session stays locked. The padlock now carries three short lines, part of the fixed picture: "No lock program is running.", "Log in on another console (Ctrl+Alt+F3 or F4) and run:" and "bachctl lock take" (ADR 0386). With `console-keys no` it says "over the network" instead of the console. That command starts the program of the settings, or Bach's own lock when they name none. When nothing that Bach can start would open the session, the line names a program instead: "bachctl lock take swaylock", and any other lock program does as well (ADR 0450). So it is when the starter is gone, when the lock needs the guard and the guard could not be started, and when Bach's own lock should come and could not be started.
- **When the starter is gone** (ADR 0191), Bach can start nothing. The first time it would have to, it gives up. `bachctl lock take` with a `plain` program still works, since `bachctl` starts that one itself.
- **There is only one way from a locked state to Open:** the guard's yes, or with a `plain` program its own unlock request. A program that ends with code 0 has not unlocked.
- **The settings change while locked:** the new `lock` block counts from the next lock on. Removing it does not open or change the running lock.
- **Keys typed before the lock program is there are dropped.** They reach no app and are not kept.

### The login

| State | Event | Next |
|---|---|---|
| greetd starts the script | Bach lights the screens | Bach starts the guard, which first cancels what greetd still holds, and the login program |
| Asked for name and password | PAM says no | Cancelled, then asked again with PAM's message |
| Asked for name and password | PAM asks something more | Shown and answered |
| Asked for name and password | PAM says yes | The guard asks which session, then greetd to start it: Session is being started |
| Session is being started | greetd says yes | The guard tells Bach, Bach ends with 0, greetd starts the session |
| Session is being started | greetd says no | Cancelled, asked again with the reason |
| Session is being started | No answer in 5 seconds | Bach ends with a failure; greetd ends the script if it had planned the session |
| Any | The login program crashes or hangs, or the guard does and takes it along | Bach starts it again, until there were five failures in all |
| Any | The guard finds that no login is possible | The reason is shown for 10 seconds, then Bach gives up |
| Any | `Ctrl+Alt+Shift+Return` | Bach gives up at once |
| Any | Bach gives up, after the fifth failure or for the two reasons above | The script goes to the text login at once |
| Any | greetd does not answer the guard within 60 seconds | Bach ends with a failure at once; the script counts it |
| Any but a planned session | A sleep, announced or found | The login program is ended; a new one starts after the wake-up, and the guard cancels what greetd holds |
| Session is planned | A sleep | It ends before it begins, and the login comes again. A Bach with a `lock` block that had begun starts locked |
| Any | Bach fails or hangs three times | The text login, which first cancels what greetd still holds |
| The text login | A right password | The person picks a session or their shell; then as above, and the text login ends with 0 |
| The text login | A sleep | What was typed and what greetd holds is thrown away; the name is asked for again |
| The text login | It ends without a session | The script starts it again. After the fifth time in a row it waits for Enter, with a line about console 2 |
| Session runs | The session ends, for whatever reason | greetd starts the script again |

The last row is why the login matters for the lock: **when the person's Bach was started by greetd and ends, also by a crash, the login screen comes, and never an open shell.**

## Public interfaces and protocols

`config.kdl`:

```text
lock {
  program "bach-lock"
  contract "guarded 1"
  key "Ctrl+Alt+Shift+l"
  after-minutes 5
  held-off-by any-app
  restarts 5
  console-keys yes
  fingerprint yes
  password-after-hours 48
  show-on-login no
}
```

No line must be there: `lock { }` is Bach's own lock, and the lines show what holds when they are left out. For somebody else's program `program` and `contract` must be there, and it can be as short as this:

```text
lock {
  program "hyprlock"
  contract "plain"
  fallback yes
}
```

- `program` names the program and its arguments, like `window-manager`, without a shell. Left out, or as `bach-lock` alone, it is Bach's own lock, the file beside `bach-core` (ADR 0450). Without a `lock` line Bach does the same as with `lock { }`, but only where it knows that the password can open the lock, and `lock none` switches that off (ADR 0461).
- `contract` is `guarded 1` or `plain`. `hyprlock` and `swaylock` need `plain`. For somebody else's program the line must be there, so that nobody gets the wrong one without a word (ADR 0450).
- `fallback` says whether Bach's own lock may stand in for a `plain` program that fails or is missing. Left out it is `no`. Write `yes` when the program asks for nothing but the password that `bach-lock` asks for too.
- `key` is the lock key, written like the keys in `wm.kdl`. A key that types something needs `Ctrl`, `Alt` or `Super` with it, and a key that Bach uses already is refused.
- `console-keys no` switches off `Ctrl+Alt+F1` to `F12` while the session is locked. The price: only a login over the network can then rescue a session whose lock does not work, and a stranger can bring that about by using up the restarts with the emergency key.
- `after-minutes` takes 0 to 1440; 0 is never. An app that asks to keep the screens on, such as a video player, holds the lock off too, whether it asks through Wayland or over D-Bus (ADR 0170, 0456).
- `held-off-by` takes `any-app` or `nothing`. With `nothing` no app can hold the lock by time off, and one that asks only keeps the screens on until the lock comes. Left out it is `any-app` (ADR 0455).
- `restarts` takes 0 to 100. With 0 a crash is final (see Lifecycle).
- `fingerprint` does nothing on a machine without a built-in reader or for a person without a stored finger.
- `password-after-hours` takes 0 to 720; 0 never asks for a password by time.
- `show-on-login` lets the login screen show the lock's picture (ADR 0607). With `plain` it needs `fallback yes`, because only a guarded program can give one.
- **A line that the contract cannot keep is a mistake in the file,** and Bach says so instead of passing it over: `fingerprint` and `password-after-hours` with `plain`, where the program alone decides about fingers, and `fallback` with a guarded program, for which Bach's own may always stand in.
- Before a sleep Bach always locks, unless it does not lock by itself at all (ADR 0461).
- Safe mode ignores the settings file, so it does not know what the person wanted and locks nothing by itself. Bach's own window inside another session never locks.

Files of the programs: `lock.kdl` belongs to `bach-lock` and holds one setting, `background "PATH"`. A mistake in it leaves the lock with its built-in look, and `bachctl lock check` says where the mistake is.

`/etc/bach/login.kdl` is read by `bach --login`. It has a `login` block with `program`, `contract` (`login 1`) and `show-last-name`, and may have the `name`, `output`, `main-screen` (ADR 0613), `keyboard`, `touchpad`, `mouse`, `lid-closed-panel` and `screens-off-after-minutes` settings of `config.kdl`. Left out, the program is `bach-login`. A mistake costs only the part it stands in (ADR 0595). With `show-last-name no` nothing about the last login is kept, so there is no picture of that person either.

`bachctl`:

- `bachctl lock` locks and answers once every screen has shown the lock. When that does not happen within 5 seconds, it says so and ends with a failure, and the session stays locked. For this request `bachctl` waits 8 seconds instead of its usual 2, and Bach keeps the asker for 7 instead of 3, so that both answers arrive.
- `bachctl lock take` works only while the session is locked, in every locked state, also while a program holds the lock that runs but cannot open. The old program and the guard lose the lock in the same step, and the session is locked all the way through. The restarts count anew, the wrong tries do not.
  - Without a program, Bach starts the one from the settings again, or its own when they name none.
  - With one, `bachctl` runs that program in its terminal, as `bachctl wm take` does. It has to speak `plain`; one that speaks `guarded 1` is tried with `cargo xtask lock-stage PROGRAM` or named in the settings (ADR 0459). When it ends without opening, Bach goes on with the one from the settings.
- `bachctl lock no-finger` locks, and no finger counts until a right password. With a `plain` program it locks, says that Bach cannot keep a finger from that program, and ends with a failure, also when that program holds the lock already.
- `bachctl lock check` tells whether the lock would work and what on this machine weakens it. It looks at the program, the PAM service files, the settings, the picture and the reader. It says when the reader does not count and why, and with a `plain` program that fingers and wrong tries are that program's business. It warns when other programs can read the keyboard (group `input`), when keys can stop Bach (`SysRq`, started from a shell without `exec`), when nobody types a password at the start (automatic login), when a text console lets somebody in without one (automatic login there, or systemd's `debug-shell`, a root shell on console 9), when PAM keeps no count of wrong passwords, when an account has no password, and when `sudo` takes a finger. Bach itself finds out when it starts and when the settings change whether a password could be checked at all, so that a missing file is noticed while the session is still open. `bach-guard --look` does that looking, in a process of its own, so a slow disk never holds up Bach (ADR 0451). `bachctl` looks for what goes around the lock (ADR 0453), and with `console-keys no` for keys of the kernel that go around that (ADR 0458).
- For the login, `bachctl login setup` writes greetd's settings whole, so a login by itself ends, and no profile of the person runs before our own check (`source_profile`).
- `bachctl status` says whether the session is locked, by what, which app holds the lock off (ADR 0454), how the lock program stands, what the check found, on which other consoles the person is logged in, and which other sessions of theirs do not say that they are locked.

Another console has no `WAYLAND_DISPLAY`. There `bachctl` takes the one Bach it finds in the person's runtime folder, and names them all when there are several.

PAM services, each a file that the package brings:

| Service | Used by | What it must do |
|---|---|---|
| `bach-lock` | the checker, password | Password only, with `pam_faillock` |
| `bach-lock-fingerprint` | the checker, finger | Finger only, one try, and a time limit longer than the guard's, so that it is always the guard that ends a check nobody touched |
| `bach-login` | greetd, through `service` in its settings, for both logins | Password only, then the system's usual account and session steps |

They are files of our own because the shared file of the system may ask for a finger first, which would make each typed password wait for the reader. What the checker demands of such a file before it asks PAM is written under The checker.

No new Wayland protocol is needed. `ext-session-lock-v1` stays as it is. The lines between Bach, the guard and the programs are pairs of connected sockets that Bach makes and hands over. Each message has a fixed form and a fixed greatest length, and one that breaks the form ends its sender. The contracts `guarded 1` and `login 1` are marked as changing in the page of interfaces (RFC 0056) until our own programs and a second pair in `xtask`, written from `contracts.md` alone, pass the tests. The line between Bach and the guard stays private.

### Linux distributions

The first version is built and tried for Arch. Other distributions come later, with M8's packaging work (RFC 0054). This list is here so that nothing in the first version makes them harder. It is what a first look found, not a finished survey.

| What differs | Examples | What it means for us |
|---|---|---|
| The shared PAM files | Arch and Fedora have `system-auth`, Debian, Ubuntu and openSUSE have `common-auth`, Alpine has `base-auth` | Our service files cannot be the same everywhere. Each package brings its own; the program only knows their names |
| Where PAM files live | A package puts them in `/etc/pam.d` on Debian and in `/usr/lib/pam.d` on openSUSE. NixOS makes them from its own settings | The checker looks in both folders and writes neither |
| Whether guessing is slowed | Ubuntu's `common-auth` does not use `pam_faillock`. On Fedora it is a choice | Our own service file names it. The guard also counts and waits by itself, whatever PAM does |
| Accounts without a password | Ubuntu's `common-auth` and Fedora's `system-auth` can accept an empty password (`nullok`) | Ours never does. `bachctl lock check` warns, since such an account could lock and never unlock |
| How a finger is asked for | Fedora can put `pam_fprintd` into `system-auth`, and has a `fingerprint-auth` beside it. Ubuntu adds it to `common-auth` when chosen | A password service and a finger service of our own, as planned. A package must not include these shared files in the password one unread |
| Readers that need a driver of their maker | Ubuntu's `libfprint` can load such drivers for some laptops | They are not on the list of readers that comes with `libfprint`, so no finger counts there until a way is found that is as sure |
| Company accounts, `systemd-homed` | Checked by `pam_sss` or `pam_systemd_home`, not by `pam_unix` | A package or administrator adds the line to our service file. Each needs a test of its own before we claim it works |
| The helper of `pam_unix` | `unix_chkpwd` belongs to root on Arch and to the group `shadow` on Ubuntu. NixOS keeps it in a wrapper folder | The checker must not be started with "no new privileges", or no password is ever right |
| No PAM at all | `swaylock` still has a mode for such systems, which runs as root | Not supported. We have no program with root's rights |
| The user of the login screen | `greeter` on Arch and NixOS, `_greetd` on Debian and Ubuntu, `greetd` on Fedora and Alpine | The name is never written into a program. The script and the folders take it from greetd's settings or the package |
| greetd's version and service | Ubuntu 24.04 has 0.9.0. NixOS starts it again only after a success. Arch and Ubuntu use other consoles | The script may count on neither the version nor on systemd starting greetd again. L.19 is run with each supported version |
| No systemd | Alpine and others use OpenRC, with `elogind` or only `seatd` | With `elogind` the notices should come the same way, not checked. With `seatd` alone there is no notice of a sleep and no `Lock` signal: Bach says in `bachctl status` that it cannot lock before a sleep |
| SELinux and AppArmor | Fedora has a policy of its own for greetd (`greetd-selinux`) | Our login may need rules added there. A check that is blocked must look like a no, and be named in the log |
| Where sessions are listed | NixOS keeps them outside `/usr/share` | The list of folders is a build setting, never something a person can change |

Three rules follow for the first version already:

1. No program of ours contains the name of the greeter user, the lines of a PAM file or the name of a distribution.
2. Everything that differs is in files a package brings: PAM services, the script, the folders and their owners, greetd's settings.
3. `bachctl lock check` tests the machine it runs on and not what Arch would have.

## Failure scenarios and recovery

| What fails | What the person sees | What happens |
|---|---|---|
| The lock program crashes | The padlock for a moment, then the lock again, plain | Restarted by Bach |
| Somebody else's lock program crashes again | The padlock, then Bach's own lock | Bach's own takes over until the session opens. A `plain` program without `fallback yes` is started again instead |
| No restart is left, or `restarts 0` and one crash | The padlock with a line that says what to do | A login on another console, or over the network, and `bachctl lock take`. The emergency key does nothing then |
| A guarded program hangs | A lock that does not answer, for at most 15 seconds | Ended and restarted by Bach, or at once with `Ctrl+Alt+Shift+Return`, as long as a restart is left |
| A `plain` program hangs | A lock that does not answer | The person presses `Ctrl+Alt+Shift+Return`. With no restart left, `bachctl lock take` from another console |
| It is not installed | Bach's own lock; `bachctl status` warned before | At the lock Bach's own stands in. Where it may not: the padlock, and soon the line that says what to do |
| Its contract does not fit | As above | As above; the program is told which contracts Bach speaks |
| A service file for PAM is missing or unsafe | "This computer cannot check passwords" | `bachctl lock take` with a `plain` program from another console; warned before |
| The guard crashes or hangs | The padlock for a moment, then the lock again | Guard and lock program are started anew, out of the same number of restarts; the count of tries stays |
| The guard crashes and no restart is left | The padlock with the line | Bach gives up in one step; a yes on its way opens nothing |
| The checker hangs or crashes | "That did not work, try again" | Killed after 30 seconds, a finger's after 60; counts as a wrong try or a miss |
| The starter is gone | The lock goes on; at its next crash the padlock with a line that names a program to take over | `bachctl lock take` with a `plain` program |
| The fingerprint reader is gone, or a second one is there | Password only | No finger as long as that is so |
| A picture breaks the lock | The plain lock | No picture from the second start on |
| All 256 places for apps are taken | Nothing special | The lock program has a place of its own |
| Bach and its programs were updated while it runs | Nothing special | They are started from the files Bach opened at its start |
| A monitor is plugged in | The lock on it as well | ADR 0173 |
| A screen cannot be switched off before a sleep | Perhaps the old picture for a moment after waking | Before a sleep, step 3 |
| The graphics driver restarts | Black for a moment, then the lock | ADR 0111 |
| Bach crashes while locked | The login screen; the session is lost | greetd |
| Bach crashes while locked, started from a text console | The open shell of that console | Not solved here; use the login, or start it with `exec bach --tty` on a console that asks for a password |
| The login program crashes or hangs | The padlock, then the login again | Restarted by Bach; the text login after five failures in all |
| Bach hangs in login mode | A picture that stands still, for at most 30 seconds | Its watchdog ends it |
| The login runs but cannot let anyone in | The reason for 10 seconds, then a text login | Bach gives up by itself, or at once with `Ctrl+Alt+Shift+Return` |
| The login does not work at all | A text login | `bach-login-start` |
| The text login does not work either | A line that says to press Enter or to use console 2 | Enter tries it all again |
| greetd or its PAM service does not work | No login on console 1 | Log in on console 2 and turn another login on, for example `sudo systemctl enable --force sddm` |

## Affected invariants

- **INV-13 (locked sessions never expose desktop contents)** becomes stronger: apps hear nothing from the moment the lock is asked for, and Bach says "locked" only when every screen has shown it. Its limit around a sleep is written down.
- **INV-06 (recoverable hardware errors never end the compositor)** stays whole, also in login mode.
- **INV-10 (a bad client is isolated)**: the lock program can be let go like any client; the session stays locked.
- **INV-11 (everything is bounded)**: at the login, five runs of the text login between two presses of Enter; one lock program and one guard at a time; at most 100 restarts in all between two openings or takeovers, and 5 unless asked for; one checker for a password and one for a finger, 30 seconds for the first and 60 for the second; 1,024 bytes a message, 511 of password, 200 letters of text; 64 sessions at the login; one place for a client beyond the 256.
- **INV-14 (the window manager's failure keeps clients)**: unchanged; the window manager may be restarted while locked, as today.

A rule of its own, not an exception to any of these: **`bach --login` ends by itself** when its programs failed five times or its own main loop stands still. It holds no session, and its end is what brings the text login. A normal session never ends for these reasons.

## Alternatives considered

- **Keep hyprlock or swaylock and only fix the settings.** Works today and stays possible, with `contract "plain"` and `fallback yes`. It does not give one look, and nobody but us tests it with Bach.
- **Draw the lock inside `bach-core`.** No second program could crash. But then text drawing, picture files and the typed password live in the one process that must never crash, a fault there costs the session, and nobody could replace it.
- **Let the lock program unlock, as the protocol has it.** The first draft did. Then the program that draws holds the power to open the session, and with it everything that must survive its restarts: the count of tries, the waits, and which answers are too old. A yes that arrives after the lid was closed would open the machine. The guard keeps all that in one small place that draws nothing.
- **Let the login program talk to greetd.** The first drafts did. Then everybody who writes one has to get right what the guard at the login does now: cancelling, sleeps, questions, wiping. With the guard in between, a login program is as simple as a lock program.
- **Let the program of the settings before stand in.** The first draft did, when saved settings named one that does not work. It can ask for less than the new one, and nobody would notice. Now only Bach's own stands in, where that is allowed.
- **Trust the reader that was there at the last right password.** The draft before this one did. A false reader can be there all the time. The firmware's word about the port is what a stranger at the keyboard cannot change.
- **Use `tuigreet` or `agreety` as the text login.** See The way back to a text login.
- **Let the guard be replaced too.** Every other way to know a person, such as a smart card or a key in a USB port, exists as a PAM module and goes into the service file. What is left in the guard are the counts and the rules of this page, which are what makes the lock a lock.
- **Run PAM inside `bach-core`.** PAM modules are foreign code that waits for hardware and may crash. The process that must never stop is the wrong place for them.
- **Check the password against the system's file ourselves.** Needs root and ignores fingerprint, waits and company accounts.
- **Our own login service instead of greetd.** A root program that starts sessions is the most dangerous part of a login. greetd is small and in wide use.
- **Never start a lock program again.** Then nobody gets a second chance at a fault in it. The person chooses this with `restarts 0`. It is not the default, because a lock that costs a trip to another console after each crash gets switched off.
- **GTK 4 or Slint for drawing.** Our own small code was chosen (question 5). A toolkit brings ready-made fields and buttons. GTK 4 is large, slower to start, hard to give this look, and loads modules from outside, which opened a login screen this year (`attacks.md`). Slint is smaller, but its free licence is the GPL or one that asks us to show its name.
- **Unlock when the lock program fails too often.** Never.

## Security considerations

`attacks.md` has the cases. This part says whom the design is for and where its edges are.

### Who we defend against

| Who | Kept out? |
|---|---|
| A person at the keyboard of a locked session | Yes. This is what the lock is for |
| A person at the keyboard of the login screen | Yes |
| Someone who plugs in monitors, keyboards, a dock or a false fingerprint reader, before or after the lock, or closes and opens the lid | Yes |
| A sandboxed app | Yes, as long as its sandbox keeps the control socket out (see below) |
| Another user of the same machine | Yes. The `bachctl` socket takes only its owner, and the file for the login screen is checked for its owner |
| **An ordinary program that runs as the person** | **No** |
| The administrator (root) | No |
| Someone with the hardware open, or another start disk | No |

**About sandboxed apps.** Bach hides the lock protocol from them (ADR 0172). The `bachctl` socket only checks the user id, and a sandboxed app has the same one. What keeps it out is that the sandbox does not show it `$XDG_RUNTIME_DIR/bach-*.sock`. Flatpak shows an app only what its permissions name; an app allowed to see the whole runtime folder could use `bachctl lock take`. L.09 checks that the socket is out of reach with Flatpak's standard permissions. A drawn window of a sandboxed app may also hold the screens on (ADR 0170), and so hold off the lock by time. It cannot hold off the lock key, the sleep or `loginctl`.

**About programs that run as the person.** Such a program can already read every file of theirs, watch what they type into other programs through a changed start file, and end Bach. It can also edit `config.kdl`, or end the lock and use `bachctl lock take`. The lock protocol being offered only to Bach's own lock program is therefore a guard against mix-ups, such as an old idle tool that starts a second lock. It is not a wall. The lock keeps out people, not programs.

### The password

- It lives in one buffer of fixed size in the lock program that is locked into memory, never written to swap, and wiped after use. It goes to the guard and from there to the checker over private lines, and each wipes its copy. PAM keeps its own copies, which we cannot wipe. Somebody else's program handles its own copy as it likes; `contracts.md` asks for the same.
- **At the login the same holds for every secret answer,** also for a second question and for a new password. The JSON sent to greetd is built in such a buffer too, and wiped after sending, when the login is cancelled and when sending fails. greetd's own copies are greetd's.
- `bach-lock`, `bach-login`, the guard and the checker are marked as not dumpable, so that a crash leaves no memory file and another process of the person cannot attach to them.
- **Bach itself sees every key.** While it is locked, a crash of Bach leaves no memory file either: for that time Bach marks itself as not dumpable. A limit of 0 bytes for such files would not do, because the kernel still hands the memory to a crash service then (ADR 0457).
- **No key gets into a log.** `WAYLAND_DEBUG` would write each one. `bach --tty` and `bach --login` do not listen to it, in any build, and no lock or login program is told it (ADR 0457).
- **The limit of this:** keys on their way through the kernel, libinput, Bach and the Wayland library cannot be wiped.
- The password is never in an argument, an environment variable, a file, a log or the black box. Nor is its length: the field shows dots, and the black box records only that an attempt was made and its answer.
- The black box records locks, unlocks, restarts and reasons, without names.

### Guessing

- The guard's waits allow about 300 tries on the first day and 288 on each further one. No crash, sleep or restart makes that more.
- With the usual settings `pam_faillock` also closes the account for 10 minutes after three wrong passwords within 15 minutes. The lock shows what PAM says. Not every system has it, and it keeps no count when its file is not there, so the guard does not rely on it.
- This means someone at the keyboard can lock the person out for 10 minutes, or for 5 after twenty tries at the guard. The first is PAM's choice, and an administrator can change it. The finger still works in both cases, and so does `bachctl lock take` from another console.
- **The text consoles take the same password** and have only PAM's waits. They can be reached from a locked session (question 3), so a stranger can guess there instead. `bachctl lock check` says when nothing slows them there, and `console-keys no` closes that door.
- The guard at the login adds no waits of its own, for the same reason: beside it are the text consoles.

### What restarting could give away

- **More guesses:** no, Bach keeps the count.
- **More chances at a fault in the lock program,** one with each start. A crash opens nothing, since a guarded program cannot unlock, and one lock gets 5 restarts, or as many as the person chose. A `plain` program that unlocks by itself is weaker here: `restarts 0` and no grace time are the careful choice for it.
- **A start that opens easily,** as `hyprlock --grace` does: see Somebody else's program.
- **A weaker lock that takes over:** no. Bach's own stands in for a guarded program, where the same guard decides, and for a `plain` one only when the settings say `fallback yes`, and then only for the password.
- **A false lock** that a program of the person puts into the settings: possible, as today, when such a program can end the lock and start its own (see above).

### Other ways around the lock

- **Other consoles.** `Ctrl+Alt+F2` still works while locked, unless `console-keys no` is set (question 3). A shell that the person left logged in there is open to anyone. `bachctl status` names such consoles.
- **Other desktops of the person.** They are only asked to lock. `bachctl status` names those that do not say that they did.
- **`SysRq` keys** can end Bach, when the system allows them. With the login screen that leads to the login. From a text console it leads to the open shell.
- **Bach itself.** Whoever makes Bach crash loses the session but, with greetd, gets nothing. Everything a stranger can touch while the session is locked is therefore attack surface: keyboards, monitors and their EDID, and USB devices.

### The login screen

- It runs as the user `greeter`, who owns nothing and can log in nowhere.
- `greetd` is the only part that runs as root. We add no root code of our own. `bachctl login setup` is a command that the person runs with `sudo`.
- It shows the name of the last person. `show-last-name no` hides it.
- With `show-on-login yes`, a very blurred version of the wallpaper can be seen by anyone at the machine and read by its other users. Without it, the login shows the plain gradient in the colours of the theme (ADR 0684).
- A finger does not log in (question 2): the password also opens the person's store of saved passwords, which a finger cannot.
- The text login that comes when ours fails keeps the same rules, since it is the same guard. The system's own `login` on console 2 does not: a password typed there without Enter waits over a sleep, as it always has.

### New `unsafe` code

Talking to PAM needs C functions. Either a crate does it or a small file of our own in the checker. Both need an ADR: today `unsafe` is allowed in a few named files only (ADR 0005 and its followers). The proposal is a file of our own in the checker, because it is about five functions, and the process around it is small, short-lived and holds one password.

## Test definitions

"The second programs" are a small lock and a small login program in `xtask`. They are written from `contracts.md` alone and depend on no crate of Bach's.

| ID | Scenario | Expected | Where |
|---|---|---|---|
| L.01 | Lock asked while the graphics card still draws a frame of the desktop, and while one is on its way to a screen; the lock program never starts | No app hears a key from the request on; `bachctl lock` answers only after each screen showed a locked frame, also when that takes 4.9 seconds, and says that it failed when it takes 5.1 | Tests of `flip` and `tty`, VM test |
| L.02 | Lock asked, program missing | Locked, padlock, then Bach's own lock | Model and VM test |
| L.03 | Lock program killed again and again while held, with `restarts` 0, 5 and 20, some runs longer than a minute; then one kill more; then `lock take` | Never open; one program at a time; started exactly as often as written, and after the last kill nothing starts; `lock take` works and gives the number again | Model, random test, VM test |
| L.04 | Lock program ends with 0, or asks to unlock without the guard's yes | Still locked | Server test |
| L.05 | The keys that quit Bach and restart the window manager, while locked, on a keyboard of the VM | The lock program hears them, Bach goes on, no window manager is started anew. Built (ADR 0380) | VM test |
| L.06 | Emergency key while locked, ten times right after a no, with `restarts` 5 and 0 | A lock program is started five times, by the order under Who takes over, then nothing; with 0 none at all; no terminal, the wait of the guard not shorter | Server test, test of `bach-guard` |
| L.07 | Sleep notice while open | Locked before the sleep goes on; the first frame after it is locked | VM test |
| L.08 | logind says `Lock`, then `Unlock` | Locked, stays locked | Stand-in logind |
| L.09 | Another client asks for the lock while one is configured, also one that took the protocol's object before the settings changed, and in the moment after the lock program died. A sandboxed app with Flatpak's standard permissions looks for the `bachctl` socket | Refused each time, and nothing of its surfaces is ever drawn. The sandboxed one finds no socket | Server test, VM test |
| L.10 | Settings saved without the `lock` block while locked | Still locked, same program | Server test |
| L.11 | Checker says yes, no, nothing, twice, garbage, yes then crash, or hangs | Only the clean yes opens | Test of `bach-guard` with stand-in checkers |
| L.12 | Real PAM with a test service, right and wrong password | Yes and no | CI container |
| L.13 | Service file missing, empty, unreadable, with only `account` lines, or writable by others, while `other` lets everyone in; a module in our files that answers "leave me out", "unknown user" or "try again" | No; in the first five PAM is not asked | CI container |
| L.14 | Broken, huge or unreadable background | The lock is shown, plain | Test of `bach-lock` |
| L.15 | `bachctl lock take` while open, while waiting, after Bach gave up, and while a program holds the lock that shows a picture but cannot open; with and without naming a program | Refused, then works each time; locked all the way through. Taken while a key is held after the guard's yes: that yes opens nothing. The wrong tries still count | VM test |
| L.16 | A finger matches: with nothing typed, with half a password typed, with a key held, with a quick first key whose news to the guard is held back until the key is up, and after a letter that was wiped because nobody typed on for 30 seconds, with no key since | Opens; does not open; opens once the key is up; does not open; opens. The app gets no key it was not pressed for, neither at entering nor after | Server test that reads what the app is told |
| L.17 | `bach --login`: a client, a command, X11 | No socket to connect to | VM test |
| L.18 | Login under the real greetd: wrong then right password, two questions, name changed halfway, crash of the login program and of the guard halfway, session refused, answer lost after the session was planned; a person who has a session open and locked already, and one with a stored finger; a sleep with a password typed but not sent, with greetd's yes on its way, with the session planned and not begun and a profile that leaves a mark, with Bach begun and no picture yet, and with Enter handed to a login program that is stopped until after the wake-up; the settings slow to read after that; clocks that differ by a little without a sleep | As in the table above; never "already being configured"; a new session each time, and the open one stays locked; no finger is asked for; after the sleep the password is asked for again, or the login comes again without a mark of the profile, or Bach starts locked; without a sleep nothing is asked twice | VM test |
| L.19 | `bach --login` fails or hangs three times; it stands still before its first loop turn and on its way out; the login program crashes at once, freezes after its first picture, and freezes 55 seconds after each start; one answer of greetd is lost; greetd never answers again; all of it with a systemd that starts greetd only once | The text login runs and lets someone in, and greetd saw no failure. Five failures of the login programs, however far apart, bring it without a second run of Bach. After a lost answer only the script's count goes up. When greetd is silent for good, the text login says so within 60 seconds, and console 2 lets someone in | VM test |
| L.20 | A look file that is a pipe with no writer, a link, another user's, of a wrong size, or that switches monitors off; the same things already there when Bach wants to write | Not used, and neither the login nor Bach is held up; nothing outside the folder is changed | Unit test |
| L.21 | The session's Bach is killed while locked, under the real greetd | The login screen | VM test |
| L.22 | A password after a try, in `bach-lock`, the guards and `bach-login`, also after a cancelled second question: in memory, in logs and the black box, in arguments, the environment and files. The memory that holds one while it is typed | Not found in what we wrote or keep. That memory is locked and never goes to swap | Test that searches for it |
| L.23 | A sleep that nobody announced, with logind gone | Locked before any event or frame | The VM's unannounced sleep |
| L.24 | A checker's yes that comes during a sleep and right after it | Not opened | Test with a stand-in checker, VM test |
| L.25 | Switching off fails before a sleep; logind's time runs out | A locked frame was shown first, or switching off is tried again and it is noted; first own frame after it is locked | Tests of the way into a sleep and of the driver |
| L.26 | Another console shown for longer than `after-minutes` | Locked before the first frame and event at the return | VM test |
| L.27 | All 256 places for clients taken, then lock, crash of the lock program, `lock take` | Each works | Server test |
| L.28 | The lock program is killed while a checker hangs; the guard is killed while one hangs, with a password and with a finger; a finger checker cannot be ended | No checker left 35 seconds after a password's start and 65 after a finger's, the finger reader free, the count of tries kept, the lock program started anew together with the guard, and no program holds a handle that is not its own. The password works beside the finger checker that stays | Test of `bach-guard` |
| L.29 | `show-on-login yes`, then `no`, then a mistake in the file; the writer held up until after the `no` | The look file is gone and stays gone | Server test |
| L.30 | greetd's service file missing, or refusing everyone | `bachctl login setup` tries a password first and leaves the login as it is when that fails | VM test |
| L.31 | `hyprlock` without a grace time, left alone for a minute, then restarted while locked | Not ended for being silent; stays locked until the password | By hand, in Bach's server |
| L.32 | Fingers: three misses; an error; the time limit with no finger there, and with one; a key, a sleep and a new guard right after a touch; a touch that was over before the key came; the guard killed and the reader gone during a check; a reader that never tells of a touch; screens off and on after the third miss; two misses and then a match, also with a key held; an hour with nobody there | Each touch without a yes counts, and so does a check that something other than the guard ended; after three no finger is taken until a right password, whatever happens; a match on the third opens; a check that nobody touched costs nothing once the reader has told of a touch; nothing holds the reader during the hour, and after it the first key brings the finger back | Test with a stand-in `fprintd` |
| L.33 | 21 wrong passwords, with the lock program restarted, the guard killed during a check, the lid closed half a second after Enter, and a sleep of 5 minutes in between | 21 counted; waits of 2, 30 and 300 seconds, none shorter; the sleep counts as waiting; a right password during a wait is not looked at | Test of `bach-guard` with a clock of its own, VM test |
| L.34 | 48 hours without a password, with the wall clock set back; `bachctl lock no-finger` while open, while locked, and during the wait for keys after a match; the same with a `plain` program, also one that holds the lock already | The finger is off, the match opens nothing, a right password brings the finger back. With `plain` the session is locked, and the command fails and says why | Test with a clock of its own, server test |
| L.35 | At the start: the only reader is a false one on a plug, there before Bach starts, across a right password, or behind a hub that calls its own port fixed. A second reader beside the built-in one. A firmware that says nothing about the port. One held by another program. Another program that takes a USB device inside the machine in the same moment as our check begins: beside the built-in reader, and with a reader that is not on USB. A reader that the list does not name. Later, with the built-in reader held and the sign showing: a false reader or another USB device comes or goes; the built-in reader is gone during a sleep and back after it | In all cases at the start no finger is taken and the sign never shows. A change later takes the sign away and drops a match that is on its way, and the sign comes back only when both looks were passed again. After the sleep the built-in reader works | Stand-in `fprintd` and device list; by hand on the laptop |
| L.36 | Enter 1,000 times and held for a minute in an empty field; Enter during a check and during a wait, and once more after it; the key that lights dark screens; a password of 10,000 letters, one of 513 plain letters and then Enter, one of 512 bytes whose last letter has several, and a good one after each | No check is started for the first two and memory stays level; the entry typed during a wait is sent once, by the later Enter; that key is not in the field; the long ones are refused whole and with a message, no part of them is sent, and the good one after them works | Test of `bach-lock`, server test |
| L.37 | Locked while the second of three layouts is on, and opened again | The lock begins in the first, the person can change it, and after the opening the second is on | Server test |
| L.38 | The second programs take the place of ours | They pass L.02 to L.04, L.06, L.16, L.18, L.19, L.28, L.33, L.36, L.41 and L.58 | The tests named |
| L.39 | A program that does not fit: missing, another version, silent, a broken form, ready after 11 seconds; in saved settings, at Bach's start, at a sleep nobody announced, and replaced on the disk after it was checked. Missing also as a `plain` program, with and without `fallback yes`. A lock asked for while one prepares | `bachctl status` says why, and another version is told which ones Bach speaks. Where Bach's own may stand in, it does, at the next lock or at once under one. Where it may not, only the named program is ever started, also at a cold start. Locked first in every case, and never waiting for the program that prepares | Server test, VM test |
| L.40 | Somebody else's program crashes each time, with `restarts` 5, 2, 1 and 0: a guarded one, and a `plain` one with and without `fallback yes`; the same with `bach-lock` missing, with its PAM service missing, and with the starter gone | It comes once more, then Bach's own; with 1 Bach's own at once; with 0 nobody. Without `fallback yes`, and with `bach-lock` or its service missing, it gets all restarts. At the end the command that the screen shows is run as it stands there. It brings a new start, with the starter gone of the program that the line names. A program that crashes again leaves the session locked, and the line comes back. Then `bachctl lock take` with a lock program that works takes the lock, and the password opens | Model, VM test |
| L.41 | A right password whose yes arrives just after Bach gave up; the same during the wait for keys; the guard dies beside somebody else's guarded program, with three restarts left, with one, and with none | Stays locked. With three left the same program comes back with the new guard, as one restart; with one Bach's own does; the counts of tries stay; with none the guard and the lock program are gone | Model, server test |
| L.42 | `WAYLAND_DEBUG=1`, and a crash of Bach while locked with a crash service set up | No key in any output; no memory file | VM test |
| L.43 | `INT`, `QUIT`, `TSTP` and `TERM` while locked and while open. `SysRq`+`R`, then Ctrl+C and Ctrl+Break, then a password typed at the lock, and the same at the login. Then Bach ends by itself, and by a crash: started by greetd, and started from a shell | While locked only `TERM` and `HUP` end Bach, and the login comes under greetd. Nothing that was typed ever stands on the console. When Bach ends by itself, the shell gets nothing of it. After a crash under greetd the next login throws it away before it asks for anything, the text login too. After a crash of a Bach started from a shell, that shell may get it, the limit named in `attacks.md` | VM test |
| L.44 | Bach locks while a second session of the person is open, in front and in the background; the second one does not listen | logind is asked to lock the other one in the first case only. `bachctl status` names the one that did not lock | Stand-in logind |
| L.45 | The screens go off by time and by `bachctl screens off`, with `after-minutes` 5, 60 and 0 | Locked before they are dark in the first two; not locked with 0 | Server test, VM test |
| L.46 | An hour of random keys, monitors, dark screens, sleeps, consoles, crashes of each program and devices with odd names, while locked | Never a frame or key for an app; never open; at the end the right password opens. The keys for volume, brightness and media that the settings allow at the lock are among the keys, and only their commands run (ADR 0510). The server goes through random events every night (ADR 0462). The VM test tries keyboards with odd names on its own. An hour of random things in the VM is still open | Random test of the server with the life of the lock, for half an hour every night; long run in the VM |
| L.47 | Every kind of input that Bach learns later: touch, pen, input method, on-screen keyboard, remote control, a program that poses as a keyboard | While locked it reaches only the lock. The one exception are the keys for volume, brightness and media that the settings allow there (ADR 0510). The pull request that adds the input adds this test | Server test |
| L.48 | Lock surfaces that are see-through, late, or still of the old size while their screen changes. One that shows a wrong size after it accepted the new one. Every way to show a picture that Bach learns later: a plane of the graphics card for one app, a virtual screen, a stream | Black where they are not, never the desktop. The wrong size is an error of the protocol: the program is let go, and the session stays locked. The pull request that adds such a way adds this test | Server test that looks at the picture |
| L.49 | Each danger that `bachctl lock check` and `status` name, set up in the VM, and those of systemd, which the VM lacks, on a made-up computer | Named, and not named when it is not there | Tests of the doctor, VM test |
| L.50 | Login with a broken list of sessions while greetd and PAM are well, with a greetd that answers only errors, and on a machine without users; `Ctrl+Alt+Shift+Return` at a login that works | In the first two the reason is shown for 10 seconds, then the text login comes, and with the broken list it lets someone into their own shell. The third asks for a name like any other. The key brings the text login at once. No way in without a password | Test of the guard with a stand-in greetd, VM test |
| L.51 | A password typed into the name field, then a login that fails | In no file and no log of ours | Test of the guard, VM test |
| L.52 | Something copied, then locked, with `bach-lock` and with a `plain` program; the same with a helper that takes it out of the clipboard meanwhile | Neither lock is offered it; after the opening the app has it again, or finds what the helper left | Server test |
| L.53 | `bach-lock` and `bach-guard` replaced on the disk by another build, then removed, while Bach runs | The lock starts and opens as before | VM test |
| L.54 | The lock key with no window manager, with one that holds a round open, before an app that fills the screen, looks like the lock and holds the pointer, in each of three keyboard layouts, with Hebrew and Russian alone, after a change of the layouts, and with `bachctl` missing. The key again while locked, with a guarded and with a `plain` program. A setting that names a plain letter, a key of Bach's, or one that the keyboard cannot give | Locked each time, and no app hears the key. The second press types nothing and leaves only the password; with `plain` it does nothing. A plain letter and a key of Bach's are refused; for a key that the keyboard cannot give the usual one locks, and Bach says so | Server test, VM test |
| L.55 | Bach's own lock stands in for a `plain` program with `fallback yes` while a finger is stored: after two crashes, by the emergency key, and because the program is missing at the start | Only the password opens, and the sign for the finger never shows | Server test |
| L.56 | The text login: a password typed before the question is there; a sleep with a password typed but not sent, one after the right password before a session is picked, one after the shell was picked, with the hand-over stopped until after the wake-up so that the note was not compared yet, and one while the profile runs, with a slow profile that leaves a mark; six wrong passwords; a login given up halfway, then another person; Ctrl+C, Ctrl+\ and Ctrl+Z; a command typed instead of a number; the text login killed five times in a row, then Enter | The early password is not shown, and it counts. After each sleep the name is asked for again, nothing typed before it counts, and no shell comes up. The profile's mark is there only after the sleep that came while it ran. It goes on after any number of wrong passwords. Nothing the first person typed reaches the second. The keys do nothing, and only a number from the list is taken. It comes back after each of the first four kills; after the fifth the line stands there and nothing is started until Enter | VM test with the real greetd |
| L.57 | `console-keys no`: `Ctrl+Alt+F2` while open, while locked, and after Bach gave up | Switches in the first case only. The line on the padlock then names the network | VM test |
| L.58 | The words of `login 1`: a password sent just as the guard gives the question up after 2 minutes, before and after the new question; a session chosen, then given up, a wrong password or 2 minutes of silence, then another person who chooses nothing; a session number that is not on the list; the session used last gone from the disk; a title of several words | The late password is thrown away and never taken for a name; the second person gets the session that `last-session` names, or the first, and not the one chosen before; the wrong number ends the program; no session is named as the last one; the title arrives whole | Test of the guard with the second login program |

### Where the tests of the lock are

These rows come from the attacks in `attacks.md`. The names stand here so that nobody has to look for them.

| ID | Tests |
|---|---|
| L.13 | `service.rs` and `pam.rs` in `crates/bach-guard/src` |
| L.20, L.29 | For the picture (ADR 0607): `life/looks.rs`, `preparing.rs` and `greetings.rs` in `crates/bach-core/src/wayland`; `preparing.rs` saves a settings file with the yes, the no and the mistake while the writer is held up. For the monitors (ADR 0608): the same files, `login.rs` in `crates/bach-config` and `driver/tests/saving.rs` |
| L.24 | `crates/bach-core/src/wayland/asleep.rs` and `guards.rs`; `crates/bach-guard/src/rules.rs` |
| L.36 | `crates/bach-core/src/wayland/lock_screen.rs`; `entry.rs` and `talk.rs` in `crates/bach-lock/src`; in the VM `xtask/src/guest/lock_screen.rs` |
| L.40, L.41 | `crates/bach-model/src/locker/tests.rs`; `crates/bach-core/src/wayland/stand_ins.rs`, `lockers.rs` and `guards.rs` |
| L.44 | `crates/bach-core/src/backend/logins.rs`; `crates/bach-core/src/wayland/life/elsewhere.rs` |
| L.46 | The devices with odd names: in the VM `xtask/src/guest/odd.rs`. The random keys and events have tests of their own (ADR 0462) |
| L.47 | `crates/bach-core/src/wayland/unheard.rs`. It names each kind of input that Bach takes and fails when `backend/tty.rs` or `backend/window.rs` takes one that it does not name. `crates/bach-core/src/wayland/untold.rs`: at the lock no app is told of more than before, and every interface that Bach offers is listed there with its version as one that lets no program type or point for the person. A new one, or a new version, fails the test until somebody has looked at it |
| L.48 | `crates/bach-core/src/wayland/unseen.rs`, drawn by the CPU and by the graphics card's code over a red desktop: no pixel may have any red. `sharp.rs` there has the wrong sizes. Captures at the lock: `sharing.rs` there |
| L.52 | `crates/bach-core/src/wayland/clipboard.rs` |
| L.53 | In the VM `xtask/src/guest/lock_screen.rs` |
| L.54 | `crates/bach-core/src/wayland/lockers.rs`, `gripped.rs`, `wm_keys.rs` and `keeping.rs` |

Each rule of the lock also gets planted bugs in `vm/planted-bugs.toml` or `crates/bach-test/planted-bugs.toml`: for example "the lock opens when the program ends", "an old yes opens after a sleep" and "a check that a sleep cut off is not counted".

By hand, on a real machine: the look on three screens, the finger, closing the lid, a real sleep and the first real login.

## Acceptance criteria

1. L.01 to L.58 pass, and each planted bug is caught.
2. Every row of `attacks.md` marked **Held** or **New** names a test that passes. A row marked **Theirs** names the version that brought the fix, and the package asks for at least that one. Every **Limit** is still one, and what is marked **Absent** is still not there.
3. The lock is shown within 0.3 seconds of the request on the test machine when nothing goes wrong. How long a slow graphics card can put it off is measured and written down.
4. A week of daily use with no manual recovery. `hyprlock` stays installed and configured until then.
5. Before the login screen replaces `tuigreet`, it has started and failed on purpose in the VM, and the text login came and let someone in each time.
6. The second programs work, and depend on no crate of Bach's.
7. A security review of the guard, the checker, the lock states and the login mode by the project's security agent, and the usual external review of every PR.

## Implementation plan

Each step is one or two PRs, useful by itself.

1. **The quit and restart keys do nothing while locked.** Done (ADR 0380).
2. **Bach locks by itself:** the lock key, `bachctl lock`, "asked" and "shown", the padlock, dark means locked, sleeps with and without a notice, logind's signals, the deadline without use, the other sessions. With it what needs no lock program of ours: the clipboard, the keyboard layout, `console-keys`, the signals, the memory file, `WAYLAND_DEBUG`.
3. **Bach keeps the lock program,** with `plain`: the pure rules, starting, restarting, giving up, its own place, who may ask, the emergency key, `lock take`, `lock check`, `status`. Nobody stands in yet, since there is no lock of ours.
4. **The guard and the checker:** `bach-guard`, PAM, the service files, `guarded 1`, preparing, opening without keys going over, and the second lock program in `xtask`. A stage for it: `cargo xtask lock-stage` opens Bach in a window, locked by a program of your choice, with a checker that knows a few words as passwords.
5. **`bach-lock`:** the look, the background, standing in for others. From here on it can be used daily.
6. **Fingerprint.**
7. **`bach --login`,** the guard at the login, the text login and `login 1`, with the second login program.
8. **`bach-login`,** the script and the look file. The stage for it is `cargo xtask login-stage` (ADR 0603).
9. **Installing it:** `login setup`, what to put where, tried in the VM with the real greetd.

Steps 2 and 3 work with `hyprlock` (without a grace time) or `swaylock` as the lock program, so the restarts and the locked sleep come before our own lock exists.

New dependencies, each for its ADR: `tiny-skia`, `cosmic-text`, a crate that wipes memory, one that reads JPEG files; `png` is used already. `tiny-skia` brings BSD licences, which `deny.toml` does not allow yet. CI needs the PAM headers.

## The questions and their answers

The text above follows the answers.

1. **May Bach start and restart the lock by itself?** Yes, and how often is a setting, down to never for someone who wants a crash to be final. This replaces the answer in M6, that a person restarts it by hand.
2. **Where does the finger count?** On the lock only, not at the login, where the password also opens the store of saved passwords. GNOME 51 decided the same this year.
3. **What about other consoles while the session is locked?** They stay reachable, because they are the way to rescue a session whose lock does not work. A setting blocks them (`console-keys no`). The price of keeping them: log out of text consoles you leave, and a stranger can guess the password there with only PAM's waits.
4. **Keep greetd under the login screen?** Yes.
5. **What draws the lock and the login?** Our own small drawing code over `tiny-skia` and `cosmic-text`. It gives exactly the chosen look, starts fast and has little that can break. GTK 4 and Slint were the other choices, see Alternatives considered.
6. **When does it lock?** After 5 minutes without use, which is a setting, with the screens off one minute later, whenever the screens go off for another reason, and always before a sleep.
