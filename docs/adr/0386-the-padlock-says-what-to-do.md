# 0386: The padlock says how to get back in when no lock program is left

Status: Accepted

## Context

A locked session whose lock program is gone shows a padlock (ADR 0382). Most of the time that lasts a moment, because Bach starts the lock program again (ADR 0383). When Bach has given up, or when the lock was set by a program that Bach did not start, nothing follows by itself. A person then sits in front of a padlock with no field for the password and no hint that all their apps are still there. `bachctl lock take` brings a lock program in from another console (ADR 0383, 0385), but only who has read the documents knows that. Others press the power button.

RFC 0055 asks for one line of text there. Bach draws no text today except numbers, and has no font: a font file could be missing or broken at just that moment.

## Decision

1. **Under the padlock stand three lines when no lock program is there and Bach will not start one:** "No lock program is running.", "Log in on another console (Ctrl+Alt+F3 or F4) and run:" and the command, which is the brightest. A console is named by its keys, because a person who needs this text may not know what a console is, and two of them, because Bach itself may run on one.
2. **The command is the one that works at that moment.** It is `bachctl lock take` when Bach has a program to start. When the settings name none, or the starter is gone, it is `bachctl lock take swaylock`, as in the status and in the answers of `bachctl` (ADR 0385 rule 8). It changes on the screen when that changes, for example when the settings are saved.
3. **The lines are there in two cases only:** Bach has given up, or the lock belongs to a program that Bach did not start and that went away. During a pause between two starts, while a program starts and while one holds the lock, there is only the padlock, or not even that. Nor are they there when `bachctl` cannot reach Bach, because its socket could not be made or was lost: then no such command would help.
4. **They are part of the padlock:** they come up with it, are drawn only in a frame in which nothing of a lock program is seen, turn and flip with the screen, and lie inside the copied picture on a mirror. A screen on which they have no room, such as one of 320 by 200, shows the padlock alone.
5. **The letters are Bach's own strokes in the code** (`padlock/letters.rs`): each letter is a few lines and arcs, painted with round, softened edges in the eight steps of brightness that the padlock has. Only the letters of these texts exist, and a test refuses a text with another one. So there is no file and no library that can fail, and the processor and the graphics card give the same picture.
6. **They are painted once and kept,** for the eight sizes and commands used last, since that takes a few milliseconds for a 4K screen. A frame then only fills rectangles.
7. **`bachctl status` says `padlock shown with help`** for a screen that shows them, by the same rule as `padlock shown`: from the moment the display has shown such a frame.

## Consequences

- The text is English, like all that Bach says. It is fixed. No name of a program, a person or a computer is in it, and nothing that somebody else wrote, so it tells a stranger only that a lock program is missing. The stranger still needs a login on the other console.
- `Ctrl+Alt+F3` and `F4` lead to a login on the distributions we know, where logind opens one on consoles 2 to 6 when somebody goes there.
- When the setting that blocks the console keys comes (RFC 0055, `console-keys no`), the second line has to say "over the network" in its place.
- What `swaylock` stands for is an example. When it is not installed, `bachctl` says so on the other console, and any other lock program will do.
- This changes RFC 0055, which had one line and the words "No lock program starts": three short lines can be read on a small screen, and "is running" is also true for a lock that Bach did not start.
- Tests: the place of the lines on six sizes of screens, none on a screen without room, every letter of the texts is drawn and has a shape of its own, the lines are painted once (`padlock.rs`, `padlock/letters.rs`); turned, flipped and on a mirror (`backend.rs`); the same with both renderers and gone in the first frame with a picture of a lock program (`wayland/covering.rs`); when they are there and with which command, checked at each step of every test of the lock's life (`wayland/lockers.rs`). The VM test looks for them on every lit screen wherever no lock program is left. One new planted VM bug, caught.
- Not tried: how the text looks on a real monitor. I looked at the pictures for four sizes, from 640 by 480 to 3840 by 2160.

## In plain words

When your lock program is broken for good, the screen used to show only a padlock. Now it also says what to do: log in on another console, with Ctrl+Alt+F3 or F4, and run one command, which it shows. Your apps are still running behind the lock, and the command gives you a working lock screen to type your password into.
