# 0380: The quit and restart keys do nothing while the session is locked

Status: Accepted; 0510 makes an exception from rule 4 for volume, brightness and media keys of the window manager

## Context

Ctrl+Alt+Backspace ends Bach (ADR 0007). Bach reads it before the seat, together with the console keys, and never asked whether the session is locked. ADR 0173 kept the console keys for Bach while locked and did not name the quit keys. When Bach was started from a text console, ending it leaves the shell it was started from, logged in, on the screen. So whoever stood at a locked machine could open it with three keys.

Ctrl+Alt+Shift+R starts the window manager anew, by ADR 0198 also while the session is locked, so that one that holds the keys can be replaced without unlocking. Since ADR 0196 no window manager holds a key while the session is locked, so that reason is gone. What is left can do harm. The key has no limit, and each new `bach-wm` starts the `autostart-always` programs of the settings once more (ADR 0275), of which some live on. Someone at a locked machine could fill its memory with them until the kernel ends a program to make room, and that can be Bach. GNOME's lock screen was opened that way once, with the key for screenshots (CVE-2014-7300).

Both were found by reading the code for RFC 0055.

## Decision

1. **While the session is locked, Ctrl+Alt+Backspace does not end Bach.** It goes to the lock program like every other key, as ADR 0173 rule 3 says for Bach's own keys. "Locked" counts from the moment a lock is asked for until the lock program unlocks, also while no lock program is there.
2. **While the session is locked, Ctrl+Alt+Shift+R starts nothing.** It goes to the lock program too. This replaces the end of ADR 0198 rule 7. `bachctl wm restart` still works, since only someone who is logged in can ask with it. A window manager that stops answering is still replaced by itself, locked or not.
3. **The console keys stay as they are.** Ctrl+Alt+F1 to F12 switch consoles also while locked. They are the way back into a session whose lock does not work. Whether that stays is an open question of RFC 0055.
4. **They are then the only keys of Bach that work while it is locked.** Super+Tab, Super+Shift+Q, Super+Shift+Right and Ctrl+Alt+Shift+Return, which would open a terminal, go to the lock program already, and the window manager's keys are off (ADR 0196).

## Consequences

- The way out of a session whose lock does not open is another console. Log in there and end the lock program if it still runs, since Bach refuses a second one beside it. Then start one that works with the session's `WAYLAND_DISPLAY`; it takes over (ADR 0173 rule 6). Or end Bach with `pkill -x bach-core`. `scripts/hands-on.md` says so.
- The VM test presses both on a keyboard of its own, made with the kernel's `uinput`, so `vm/kernel.config` has that option now. It first presses a key without a meaning until the test's lock program hears it, so a slow machine does not lose the first keys. The lock program says which keys it hears only when it is asked with `--tell-keys`, since someone may start it by hand and type a password into it. This adds to ADR 0174 rule 3: the test keeps at most nine of those lines. The lock program must hear each key of the two, down and up. After the quit keys Bach must go on, locked, with only the lock on each screen. After the restart key the same `bach-wm` must be in control. A planted VM bug takes each rule away.
- **`cargo xtask vm-test` now builds the kernel from `vm/kernel.config` as it stands.** Until now a kernel source that had been built before kept its old configuration, and the old kernel was kept under the new configuration's name. It removes the old configuration first, builds from the very bytes it names the kernel after, refuses a kernel that lacks a line of them, and uses no kernel that was kept before this check.
- A Bach that ends for another reason while locked, such as a crash, still leaves the shell it was started from. RFC 0055 answers that with a login screen.

## In plain words

Two keys of Bach did too much while the screen was locked. Ctrl+Alt+Backspace quit Bach, and then anyone could use the console Bach was started from. Ctrl+Alt+Shift+R restarted the window manager as often as someone liked, which could fill the memory until something broke. Now both do nothing while the screen is locked. If a lock ever refuses to open, press Ctrl+Alt+F4 and log in. From there end the lock program and start another one, or end Bach.
