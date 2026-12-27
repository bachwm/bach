# RFC 0055 in plain words: lock screen and login manager

## What this is about

Bach keeps the session locked even if the lock screen crashes. The login screen uses the same design for checking passwords. This page explains the design. The [RFC status](rfc.md#status) tracks implementation, and the [contracts](contracts.md) describe what replacement programs can use.

Two more pages go with it: [the known attacks](attacks.md) and what Bach does about each, and [a guide](contracts.md) for anybody who wants to write a lock or login screen of their own for Bach.

## What you will see

- **Lock:** your own wallpaper, blurred, a large clock, and one glowing password field.
- **Login:** the same picture if you turn that on, plus your name, the choice of session, and buttons for sleep, restart and power off.

## How the lock works

With no lock block, Bach enables automatic locking only for local accounts with a password. Check `bachctl status` for your session. The [configuration template](../../../share/bach/templates/config.kdl) explains how to change this.

**When you ask Bach to lock, it locks first and starts the lock program second.** Starting a separate lock program yourself leaves the desktop open until that program asks Bach to lock.

Bach hides the desktop and stops sending keys to apps immediately. It reports that the session is locked once every screen shows the lock.

- Press `Ctrl+Alt+Shift+L` to lock. Bach handles this shortcut even when the window manager is down. You can choose a different shortcut.
- The lock program crashes: you see a small padlock for a moment, then the lock again. Bach starts it anew.
- It hangs: Bach notices within 15 seconds and starts a new one. `Ctrl+Alt+Shift+Return` does it at once. With `hyprlock` Bach cannot notice, so there only the key helps. When you allow no more restarts, the key does nothing either. Then log in on another console and run `bachctl lock take`, also while the frozen picture is still there.
- `hyprlock` crashes twice: Bach's own lock takes its place until you are back in, if you allowed that with `fallback yes`. Bach never puts a lock that may ask for less in the place of another one without your word.
- Nothing works, or it crashed more often than you allow: the machine stays locked, and the screen tells you what to do. You log in on another console and run `bachctl lock take`. Your apps are all still there.
- You close the lid: Bach locks before the machine sleeps, so your desktop does not flash up when it wakes. One rare case remains: if the graphics card refuses to go dark in time, the old picture can show for a moment. Nobody can type into it.
- With automatic locking enabled and a nonzero `after-minutes`, Bach locks before switching the screens off. A dark screen alone does not tell you whether the session is locked.
- You go to another console for an hour: when you come back, Bach is locked.

Bach’s own lock requires a password. A replacement using the `plain` contract decides for itself when to unlock.

## Who decides that a password is right

Bach checks passwords through PAM, the authentication framework configured by your distribution. A separate process handles each attempt. Only a successful check counts.

With `guarded 1`, the program drawing the lock cannot unlock the session. The guard reports the result to Bach. A result from before sleep cannot unlock the session after wake-up.

## How strict it is

- **Wrong passwords:** after each one there is a wait of 2 seconds, after five it is 30 seconds, after twenty 5 minutes. That allows about 300 tries a day. Crashing the lock, closing the lid or waiting changes nothing about the count.
- **Planned fingerprint support.** The design accepts only a built-in reader identified by the machine’s firmware. It requires a password after three failed scans, after two days without a password or when you press the lock key again. A lock that checks credentials itself sets its own rules.
- **The lock program cannot read or change either clipboard.** Clipboard helpers can still clear copied text while the session is locked (ADR 0457).
- **`bachctl lock check` looks at your machine** and names what makes the lock weak, such as an open text console or a program that may read every key.

The [review of lock and login failures](attacks.md) covers 13 scenarios and links the design rules to tests. The tables distinguish implemented protections from plans and limits.

## Your own program instead of ours

You can choose a different lock screen. With `guarded 1`, Bach still controls password checks and unlocks. Choose a program you trust, because it sees what you type.

A lock program that already exists, such as `hyprlock`, works too. It then decides by itself when to unlock, as it does today. It must have no grace time, or a restart would open the lock on any key.

## How the login works

If you choose Bach’s login screen, `greetd` starts Bach in login mode. The design provides a text login if the graphical login fails. Keep a separate console available for recovery if the login service or password setup fails.

After authentication, Bach’s text login lets you choose a listed session or your shell by number. It does not run a command entered by someone before you logged in.

If the machine sleeps halfway through a login, the password has to be typed again. If it sleeps in the short moment after the right password, the login comes again, or your Bach comes up locked when it had begun to start. Another desktop or a text shell that had begun would come up open.

The login screen shows your wallpaper only if you turn that on, because anyone at the machine can then see it, blurred. Otherwise it shows a plain soft gradient.

The login also helps the lock. When Bach is started by it and ever crashes while locked, you land at the login. When Bach was started from a text console, a crash leaves that console open to anyone.

## What it protects against, and what it does not

The lock protects the Bach session when someone else has physical access to your keyboard.

It does not keep out **programs that already run as you**. Such a program can read your files anyway. No lock screen on Linux changes that.

The lock cannot protect files read from another operating system. Disk encryption can protect data on a powered-off machine.

**Other sessions have their own locks.** A text console you leave signed in can remain accessible through keys such as `Ctrl+Alt+F2`. Check `bachctl status` for open consoles. Set `console-keys no` to disable those shortcuts while locked. Bach asks other desktops to lock and reports when they do not.

## Other Linux distributions

The packaging and login setup depend on the distribution. See the [installation guide](../../install.md) for tested configurations and limitations.

## Implementation

The [implementation plan](rfc.md) covers automatic locking, recovery, password checks, the lock screen and login. See [the interfaces](../../interfaces.md) for how to configure a replacement lock.

## Design decisions

The RFC records six decisions from December 23, 2026.

1. **Bach starts and restarts the lock by itself,** as often as a setting says. `restarts 5` is the default. With `restarts 0` a crash is final, and you rescue the session from another console.
2. **The design reserves fingerprint checks for unlocking.** At the login your password also opens your store of saved passwords, which a finger cannot.
3. **`Ctrl+Alt+F2` and the like stay usable while locked,** because that is the way to rescue a session whose lock is broken. `console-keys no` switches them off. The price of keeping them: log out of text consoles you leave, and a stranger can try passwords there, where only the system's own waits slow them down.
4. **`greetd` stays underneath.**
5. **Our own small drawing code** draws the two screens. No toolkit.
6. **The default idle timeout is five minutes.** With automatic locking enabled, the screens normally turn off one minute after locking. A docked laptop with its lid closed may then go to sleep (ADR 0393).

## How to check the design

The RFC calls for automated tests, a week of daily use, a security review and independent implementations of the lock and login contracts. It also calls for checking that a failed graphical login falls back to text.
