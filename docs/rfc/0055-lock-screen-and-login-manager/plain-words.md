# RFC 0055 in plain words: lock screen and login manager

## What this is about

You want the lock screen and the login screen to feel like one polished thing, you want a lock that does not crash and leave you guessing, and you want it to be strict. This is the design for both. Only the first small step is built so far. You have answered the six questions it asked, which are at the end, and said that it shall be built.

Two more pages go with it: [the known attacks](attacks.md) and what Bach does about each, and [a guide](contracts.md) for anybody who wants to write a lock or login screen of their own for Bach.

## What you will see

- **Lock:** your own wallpaper, blurred, a large clock, and one glowing password field. Your finger works too.
- **Login:** the same picture if you turn that on, plus your name, the choice of session, and buttons for sleep, restart and power off.

## How the lock works

**Bach locks first and starts the lock program second.** Today a lock program has to start and then ask Bach to lock. Until then your desktop is open. When `hyprlock` crashed before it asked, nothing was locked at all.

In the new design Bach hides the desktop and stops sending keys to apps at once. It says "locked" once every screen really shows it. Only then does the program that draws the clock and the password field matter. So for example:

- You press `Ctrl+Alt+Shift+L`: Bach locks. That key is Bach's own, so it works also when the window manager does not, and you can choose another one. Pressed once more at the lock, it makes your finger wait for the password. That holds for Bach's own lock and others made for Bach, not for `hyprlock`, which decides about fingers itself.
- The lock program crashes: you see a small padlock for a moment, then the lock again. Bach starts it anew.
- It hangs: Bach notices within 15 seconds and starts a new one. `Ctrl+Alt+Shift+Return` does it at once. With `hyprlock` Bach cannot notice, so there only the key helps. When you allow no more restarts, the key does nothing either. Then log in on another console and run `bachctl lock take`, also while the frozen picture is still there.
- `hyprlock` crashes twice: Bach's own lock takes its place until you are back in, if you allowed that with `fallback yes`. Bach never puts a lock that may ask for less in the place of another one without your word.
- Nothing works, or it crashed more often than you allow: the machine stays locked, and the screen tells you what to do. You log in on another console and run `bachctl lock take`. Your apps are all still there.
- You close the lid: Bach locks before the machine sleeps, so your desktop does not flash up when it wakes. One rare case remains: if the graphics card refuses to go dark in time, the old picture can show for a moment. Nobody can type into it.
- Bach switches the screens off: it locks first. So a dark screen is not an open one, unless you set `after-minutes 0`, which switches locking by time off.
- You go to another console for an hour: when you come back, Bach is locked.

There is only one way from locked to open: a right password or finger.

## Who decides that a password is right

Not our code. Linux has a service for that, called PAM. Every login on your machine uses it. A tiny helper process asks PAM, gives one answer and ends. Only a clean "yes" counts. A crash, silence or anything odd is a "no".

The program you see cannot unlock anything. A second small process of Bach's, the guard, takes the answer to Bach, and Bach opens the session. So a crash or a mistake in what you see opens nothing. An answer from before a sleep does not count after it.

## How strict it is

- **Wrong passwords:** after each one there is a wait of 2 seconds, after five it is 30 seconds, after twenty 5 minutes. That allows about 300 tries a day. Crashing the lock, closing the lid or waiting changes nothing about the count.
- **Your finger is a convenience.** After three misses, after two days without a password, or when you press the lock key a second time, only the password opens. The second press is for the moment when someone could make you touch the reader. With `hyprlock` it does nothing, so switch the finger off in its own settings if you fear that. And only a reader that is built into your laptop counts. Otherwise a small device in a USB port could play a reader and say "yes, that is the owner". How the laptop is wired is told by its firmware; if it says nothing, there is no finger, and Bach tells you so.
- **Nothing you copied can be pasted at the lock.** Today Bach offers it there, so a stranger could read a password you copied last.
- **`bachctl lock check` looks at your machine** and names what makes the lock weak, such as an open text console or a program that may read every key.

We went through about sixty reports of locks, logins and readers that were broken elsewhere. Nine things came out that our design had missed, a review found three more, and a second look one more. They are at the top of [that page](attacks.md), and each has a rule and a test now.

## Your own program instead of ours

Bach's own lock and login get nothing that another program cannot get. Whoever wants another look names a program in the settings. It draws, reads keys and hands over what was typed. Bach still locks, counts, checks and opens, so a stranger's lock screen is as safe as ours, as long as it does not give away what you type.

A lock program that already exists, such as `hyprlock`, works too. It then decides by itself when to unlock, as it does today. It must have no grace time, or a restart would open the lock on any key.

## How the login works

`greetd`, the small login service you already use, stays. It is the only part that runs as root. Today it starts `tuigreet`; instead it will start Bach in a special mode that can do nothing but show the login. When that fails, a plain text login comes by itself. If `greetd` or the password setup itself is broken, you log in on console 2, and one command brings `tuigreet` back as it was.

The text login is a small one of our own, and not `tuigreet`. In `tuigreet` anyone at your keyboard can press F2, type a command and walk away. It then runs as you when you log in. Ours never runs what is typed. It asks after the password what to start, and takes only a number: one of the sessions that the system lists, or your own shell.

If the machine sleeps halfway through a login, the password has to be typed again. If it sleeps in the short moment after the right password, the login comes again, or your Bach comes up locked when it had begun to start. Another desktop or a text shell that had begun would come up open.

The login screen shows your wallpaper only if you turn that on, because anyone at the machine can then see it, blurred. Otherwise it shows a plain soft gradient.

The login also helps the lock. When Bach is started by it and ever crashes while locked, you land at the login. When Bach was started from a text console, a crash leaves that console open to anyone.

## What it protects against, and what it does not

It keeps out **people** at your keyboard, also when they plug something in or close and open the lid.

It does not keep out **programs that already run as you**. Such a program can read your files anyway. No lock screen on Linux changes that.

It also does not help when someone opens the machine or starts it from another disk. Disk encryption does that.

**One hole stays on purpose:** a text console where you stay logged in is open to anyone who presses `Ctrl+Alt+F2`, locked or not. `bachctl status` names such consoles, and `console-keys no` switches those keys off while Bach is locked. **Another one Bach can only ask about:** a second desktop of yours on another console. Bach asks it to lock too, and tells you when it did not. Two more are closed since December 23: `Ctrl+Alt+Backspace` quit Bach while it was locked, and `Ctrl+Alt+Shift+R` restarted the window manager as often as anyone liked.

## Other Linux distributions

The first version is for Arch. Debian, Fedora, NixOS and others differ in how passwords are checked, how the login user is called and whether they have systemd at all. The RFC lists these differences. For now it only makes sure that nothing we build blocks them.

## The order of work

1. The two keys that did too much at the lock. Done.
2. Bach locks by itself: by key, after some minutes, when the screens go dark, before sleep.
3. Bach keeps the lock program alive. **From here your `hyprlock` already gets better.** Started: `bachctl lock` locks first, starts it and starts it again after a crash. `docs/interfaces.md` says how to set that up.
4. The guard that checks passwords.
5. Our own lock with its own look, then the finger.
6. The login screen, last, tried in a virtual machine before it touches yours.

Your `hyprlock` and `tuigreet` stay as they are until ours have proven themselves.

## Your answers

All six on December 23:

1. **Bach starts and restarts the lock by itself,** as often as a setting says. `restarts 5` is the default. With `restarts 0` a crash is final, and you rescue the session from another console.
2. **The finger works at the lock only.** At the login your password also opens your store of saved passwords, which a finger cannot.
3. **`Ctrl+Alt+F2` and the like stay usable while locked,** because that is the way to rescue a session whose lock is broken. `console-keys no` switches them off. The price of keeping them: log out of text consoles you leave, and a stranger can try passwords there, where only the system's own waits slow them down.
4. **`greetd` stays underneath.**
5. **Our own small drawing code** draws the two screens. No toolkit.
6. **It locks after 5 minutes without use,** which you can change, with the screens off one minute later. It also locks before every sleep and before the screens go off for another reason. On a dock with the lid closed, dark screens can let the laptop fall asleep. That was so before after ten minutes, and it comes sooner now; the session is locked then, and a setting avoids it (ADR 0393).

## When it is done

The RFC lists 58 tests, most of them without real hardware. On top of those come a week of your daily use, a security review, a second lock and login program written only from the guide, and a login screen that was broken on purpose and gave way to the text login each time.
