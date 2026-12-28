# RFC 0056 in plain words: interfaces for other programs

## What this is about

Bach’s window manager, lock screen, login screen and settings window use [documented interfaces](../../interfaces.md). You can write a replacement specifically for Bach.

The RFC describes the rules for those interfaces and the four steps that implemented them.

## The rule

**A tool of ours gets nothing from Bach that a replacement cannot get.** If our settings window needs something new, it is first written down as an interface for everyone. Our window is then its first user.

One page in the repository lists every interface and says what it promises: stable, still changing, or no promise at all.

## The new way to ask Bach things

`bachctl` already talks to Bach over a socket, a file that programs can connect to. What Bach answers there is text for people. The same socket gets a second way of talking, for programs. Answers are JSON, a text format nearly every language can read.

A program can:

- read the state: the monitors, their modes, each setting and where it comes from, and whether the session is locked;
- listen, and hear the latest state whenever it differs from the last one heard (changes in between may be skipped);
- change monitors as a trial of 15 seconds, and keep or undo it.

For example, a settings window written by someone else shows your monitors, tries a new mode, counts down, and has a "Keep" button. If another program changed something in the meantime, the change or the "Keep" is refused, instead of keeping something you never saw.

## What others can rely on

- Within a version, things are only added. Nothing changes its meaning or goes away.
- A change that would break programs gets a new version number. From release 1.0 on, Bach then speaks the old one for at least six months more. During the public alpha an old version may stop working, with a clear message.
- Bach refuses a version it does not speak before anything changes.
- Your settings file is treated more carefully: Bach goes on reading every version of it, in the public alpha too.
- A lock program is checked when you choose it. One that does not fit is not taken, and the one before stays. The screen always locks at once, whatever program is chosen. If that program turns out not to work, another one takes over when there is one. Until then the session stays locked, and you can start a lock program from another console.

## Who may use it

Any program that you run yourself, and no other user of the machine. That is today's rule for `bachctl`. Such a program can already read your files and change your settings, so finer permissions would protect little. Flatpak apps normally cannot see the socket.

The state and watch replies omit keystrokes, screen images and window titles. Separate requests for [capturable windows](../../interfaces.md#the-windows) and [open windows at logout](../../interfaces.md#logging-out) can return window titles and app names.

**While the session is locked, monitors can still be changed,** as today. Someone at your keyboard reaches only the lock. A program that was already running can arrange the monitors after you plug in the dock, and you can repair a dark screen from another console. The session stays locked.

## What the four steps delivered

1. The rule and the page of interfaces.
2. Reading the state.
3. Listening.
4. Changing monitors, with a small sample program written only from the documentation.

The settings window uses these interfaces. Moving login setup out of `bach-wm` and stabilising the window manager protocol are separate projects.

## The licence

ADR 0540 records the terms: GPL 3 or later for Bach's programs, and MIT for the parts that other programs build on.
