# 0399: The lock screen can be tried on a stage

Status: Accepted, rule 7 superseded by 0660 (`--plain` is gone)

## Context

A lock screen has to be seen, typed into and broken on purpose before anybody trusts it with a session. In the session that a person works in, each mistake of it would shut that person out. Until now it ran only in the VM test, where nobody sees it. RFC 0055 plans a stage for this, for our own lock screen and for programs of other people: Bach in a window, locked, with a password that everybody knows.

What is tried there should be what runs later. So the stage must not be a second lock beside the real one. And no installed program may have a way to open a lock with a word that everybody knows.

## Decision

1. **`cargo xtask lock-stage [--plain] [PROGRAM ARGS]` builds the stage from the checkout and starts it.** The stage is an example program of `bach-core`, `lock-stage`. Without a program it takes `bach-lock`. The installed `bach-core` has no flag for it, and its starter starts only the file named `bach-guard`, as before.
2. **It runs the code of a real lock:** Bach's Wayland server, the starter, the rules by which a lock program is started, started again and given up on, the guard's line, and the drawing of a locked screen with Bach's own padlock. Its own are only the window and where the screens stand in it. The window itself is shared with plain `bach-core` (`backend/window.rs`).
3. **The guard has the real rules and another checker.** `bach-guard` is now a library with a thin program. Its example `stage-guard` runs the same guard and hands it a checker that knows words: `bach` is right, `slow` is right after 5 seconds, `talk` says two lines first, `broken` cannot be checked, and everything else is wrong. The person's real password is never checked there: a wrong one would count against the account, which many systems close after three, and nobody should learn to type it into a window.
4. **It begins with one screen that is as large as the window and shown dot for dot.** F1 to F3 plug that one, one on its side and a 4K one with the scale 2 in and out. The screens then stand side by side, made smaller. F4 kills the lock program, or asks for it anew when none runs. These four keys reach no lock program. Once the stage is open, any other key locks it again. Keys that were pressed before it locked for the first time count for nothing, and the mouse counts only on a screen.
5. **It leaves the person's session alone.** A lock program that overlooks the connection it is given looks for a compositor by its usual name in the runtime folder, and there it would find the person's own and lock that. So every program that the stage starts gets a runtime folder of its own, empty and only for its owner, which is removed at the end. F4 never uses a process number, which could belong to somebody else's program by then: the starter, which holds the program, kills it when it is asked. The stage opens no Wayland socket and no control socket, says nothing to logind, writes no black box, and reads only the `keyboard` block of the settings. A lock program may still use its own files, as at a real lock: `bach-lock` reads `lock.kdl` and prepares its background.
6. **It locks once the lock program has said that it is prepared,** as Bach asks for at its start (ADR 0392). When its starter goes away, nothing can be started any more, so the stage ends and says why.
7. **`--plain` is for lock programs that check the password themselves,** such as `swaylock`. The stage says that these may ask for the real one.

## Consequences

- `lock_stage` is public in `bach-core`'s library, beside what a host of its server needs (ADR 0130). Only the example calls it.
- The starter can be asked to kill a program at once, and to give its programs another runtime folder. Only the stage asks for either.
- When Bach has given up on the lock program, the padlock stands there without the lines of ADR 0386. They name `bachctl` and another console, and the stage has neither. The stage says at its start that F4 brings the program back, and says it again when Bach gives up.
- The stage draws all the time, 60 times a second while its window is seen, and apps cannot hand it pictures of the graphics card. So it says nothing about speed, and a lock program that draws only with the graphics card cannot be tried there.
- It does not show what needs the real machine: PAM, a sleep, another console, real plugs. The VM test covers the first three with imaginary screens.
- No test in CI opens the stage, because a window needs a desktop. Tests cover where the screens stand and how large, the pointer, the four keys, the keys that come too early, the words, the folder and the kill, and the drawing with Mesa's software driver: that each screen is drawn where it stands, that a locked one shows nothing else, and that the lock counts as shown only once every screen that is plugged in has shown it. The stage was tried by hand in an X server without a monitor, with `bach-lock`, with the second lock program of ADR 0391 and with `swaylock`.

## In plain words

You can now try the lock screen without locking yourself out. `cargo xtask lock-stage` opens a window, and in it is a small Bach that is locked. The password there is `bach`. Type it wrong, plug screens in and out with F2 and F3, crash the lock screen with F4 and see that it stays locked and comes back. Your own session stays open the whole time. Whoever writes another lock screen for Bach can try it the same way.
