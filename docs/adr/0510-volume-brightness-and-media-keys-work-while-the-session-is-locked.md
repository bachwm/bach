# 0510: Volume, brightness and media keys work while the session is locked

Status: Accepted

## Context

A person locks the laptop while music plays, or comes back to a dark room and a bright lock screen. The keys for volume, brightness and media do nothing then. ADR 0196 rule 11 lets no key of the window manager fire while the session is locked, so the commands that `wm.kdl` binds to them do not start. Other desktops keep these keys alive at their lock, and Hyprland and Sway have a word for it on a key line (`bindl` and `--locked`).

The rule has a good reason. Shortcuts that worked at a lock have opened one before: with GNOME's CVE-2019-3820 some of the desktop's shortcuts still did their work there, and with CVE-2014-7300 a held Print Screen key started so many pictures of the screen that the lock was killed for lack of memory. The record of attacks (RFC 0055, `attacks.md`) counted both as held because no binding works at all. An exception has to keep them held.

What was weighed:

- **Bach changes the volume and the brightness itself.** Then no command would run at the lock. But Bach would need its own part for each sound system and each kind of light, and people's own commands do more than that: they show a picture of the volume. Rejected.
- **Any key line can say that it works at the lock,** as in Hyprland and Sway. Then one word on the wrong line, such as the one that opens a terminal, would open the session to whoever is there. Rejected.
- **The keys work without being asked.** A command that was written for an open session would then run at the lock without the person having thought about it. Rejected.
- **A line has to say it, and only a fixed list of keys can.** Chosen.

## Decision

1. **A key line of `wm.kdl` can end with `while-locked=yes`:** `bind "XF86AudioMute" run "wpctl" "set-mute" "@DEFAULT_AUDIO_SINK@" "toggle" while-locked=yes`. Without it the key does nothing while locked, as before. It can stand beside `repeat=yes`.
2. **Only these 13 keys can have it,** alone or with modifiers: `XF86AudioLowerVolume`, `XF86AudioRaiseVolume`, `XF86AudioMute`, `XF86AudioMicMute`, `XF86AudioPlay`, `XF86AudioPause`, `XF86AudioStop`, `XF86AudioPrev`, `XF86AudioNext`, `XF86MonBrightnessUp`, `XF86MonBrightnessDown`, `XF86KbdBrightnessUp` and `XF86KbdBrightnessDown`. None of them types anything, so none can be a part of a password. The last two are new names for `wm.kdl`.
3. **Only `run` can have it.** The actions of the window manager itself, such as `close` or `workspace`, stay off while locked. A line that breaks rule 2 or 3 is a mistake in the file, with its line and column.
4. **Bach holds the list, not only the settings file.** In `bach-wm-v1` a window manager asks with `work_while_locked` on a key binding, and takes it back with `rest_while_locked`. For any other key the request has no effect. So no window manager can hear what is typed into a lock.
5. **At the lock a key counts as what it types at that moment,** in the layout that is on and with the modifiers that are held. In an open session a binding also matches by the key without Shift, by its place in another layout, and in a pinned layout (ADR 0196). None of that holds here: a key that types a letter of the password in any of those ways must never be taken for a volume key.
6. **The lock program does not hear such a key,** neither its press nor its end. It does not count as typing at the lock. Everything else goes to the lock program at once, as before, also while the window manager holds a round open.
7. **It works on dark, locked screens too,** and lights them, as every key does. Any other key that lights them still goes to nobody (ADR 0393).
8. **A press and its end go to the same place.** A key pressed at the desktop that is let go at the lock ends at the desktop, and the other way round. A repeat ends when the session is locked and when it opens. All keyboards count as one here, as they do for the apps: a key held on two of them is pressed once, and ends when the last one lets go or is unplugged. Until now such a key went on repeating, in an open session too.
9. **Bach's own keys come first:** the lock key, the emergency key and the console keys (ADR 0384).
10. **`bach-wm` lets at most 16 programs run at once that such keys started,** whether the session was locked at that moment or not. A key pressed beyond that starts nothing, and `bach-wm` says so once until there is room again. These programs also count among its 256 (ADR 0232). So a key that is held down cannot fill the memory.
11. **Without a window manager in control the keys do nothing at the lock.** Safe mode has no such keys in an open session either.

This changes ADR 0196 rule 11, ADR 0380 rule 4 and rule 3 of ADR 0233, which gets one more word.

## How the lock stays safe

An own look for ways to misuse this, since the rule it changes was there for safety:

- **To hear the password:** no key that types something can be bound for the lock, and Bach checks what the key types at the moment it is pressed (rules 4 and 5). A window manager that asks for a letter gets nothing.
- **To take a key away from the lock:** the 13 keys are the only ones a lock program can lose. A lock program that shows the volume by itself no longer hears the key when the person's settings take it.
- **To stop the lock:** no key waits for the window manager at the lock. One that hangs, or holds a round open for as long as it may, delays no key of a password.
- **To fill the memory or the list of processes by holding a key or by pressing many:** rule 10. What is counted are the programs that `bach-wm` started itself. A command that puts itself in the background ends for `bach-wm` at once and is not counted; the person who writes such a command has to know that.
- **To get into the session through the program that was started:** its windows are not drawn, and hear no key and no pointer, as for every app at the lock (ADR 0173). It runs with the rights of the person, so what it does by itself is up to the person who wrote the line. It should do nothing that a stranger may not do: `playerctl play-pause` is fine, a script that opens a menu or reads its input from a file that others can write is not.
- **What a stranger can do now that they could not do before:** change the volume, mute the microphone or switch it on, start or stop music, and make the screen dark or bright. The person decides that for each key.

## Consequences

- `bach-wm-v1` gets two requests at the end of `bach_wm_key_binding_v1`. An older window manager works as before.
- The random test of the key bindings locks and opens the session, and checks that only such keys fire while it is locked. Two planted bugs of the model take the rules away, two planted VM bugs take the keys away at the lock and on dark screens.
- The VM test runs `bach-wm` with such a line and a lock program that says what it hears: the command must run at the lock and on dark screens, the lock program must not hear the key, and a letter pressed beside it must reach the lock program.
- People who had such lines before have to add the word to each of them.
- A lock screen that wants to show the volume cannot learn it from the key. Nothing in RFC 0055 needs that.

## In plain words

You can now change the volume, the brightness and the music while the screen is locked. You say for each key that you want this, by adding `while-locked=yes` to its line in `wm.kdl`. It only works for volume, brightness and media keys, and only for lines that run a command. Nothing else changes at the lock: every key that types something still goes to the password field and nowhere else.
