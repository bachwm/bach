# 0398: A lock starts in the first keyboard layout

Status: Accepted

## Context

Who writes in two languages often locks the session while the second layout is on. The password then has to be typed in that one, and it looks wrong for no visible reason. So RFC 0055 has a lock begin in the first layout.

When all parts of the lock ran together for the first time, in the VM, the right password did not open the session. The test has an English and a Russian layout, and Alt+Shift changes between them, as many people have it. The lock key is Ctrl+Alt+Shift+l. So pressing it changed the layout as well, and the password arrived in Russian letters.

## Decision

1. **When a lock begins, Bach turns the keyboard to the first layout of the settings,** whoever asked for the lock and whichever lock program shows it.
2. **During the lock the person changes the layout as always.** The lock program is told, as every app is.
3. **The opening brings back the layout from before the lock.** When keys are held as the lock begins, such as those of the lock key, that is the layout from before the first of them went down.
4. **Keys that are held as the lock begins do not change the layout when they are let go.** Since version 1.11 `libxkbcommon` knows layouts that change only when Alt+Shift are let go, so that these two keys can still be part of other shortcuts. A lock can begin in between. So until the next key goes down, Bach sets the first layout again with every key that is let go.
5. **The lock key, pressed again while the session is locked, and the emergency key lead back to the first layout too.** Their own keys may just have changed it.
6. **When the keyboard settings change during a lock, the first of the new layouts counts,** at once and after the opening. The old one may not be there any more.

## Consequences

- A password that can only be typed in the second layout needs one change of layout at each lock. The lock screen shows which layout is on.
- There is no setting for this. The first layout is the one the settings file names first.
- The login screen will do the same.
- Tests (`wayland/layouts.rs`): the first layout at the lock and the old one after the opening, over a real connection; the lock key with three ways to change the layout that its own keys contain, from each of three layouts, also pressed again while locked, and the emergency key; a layout that is on only while a key is held; one that changes as the keys are let go; settings that change during a lock; and that without a lock nothing but its own keys changes the layout.
- A planted VM bug leaves the layout as it was. The VM test then says that the right password did not open the session.

## In plain words

If you write in English and in Russian, your password used to depend on which of the two you used last. Now the lock always begins in your first layout, and when you are back in, the one you worked with is on again. This also settles a trap that the test machine found: the lock key itself can change the layout, because it contains Alt+Shift.
