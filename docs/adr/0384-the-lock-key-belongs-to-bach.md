# 0384: The lock key belongs to Bach

Status: Accepted

## Context

RFC 0055 wants a key that locks and that nothing can keep from Bach (rule 7, L.54). It is also the answer to a picture that only looks like the lock: whoever presses the key before typing the password gets the real one over it.

A key in `wm.kdl` cannot promise that. Bach's own keys could not either, until now. ADR 0196 looks for them where a key reaches the apps, and that has two gaps:

- **A key waits while the window manager holds a round open** or was told a key and has not answered yet. That is at most a second or two, but a busy window manager can bring one round after the other.
- **Some keyboard settings swallow a modifier.** With `grp:alt_shift_toggle` Alt and Shift together change the layout. The one that is pressed second is then a layout key for XKB and no longer Alt or Shift. So `Ctrl+Alt+Shift+Return` did nothing for everybody who changes layouts that way, and neither would a lock key.

## Decision

1. **The lock key is `Ctrl+Alt+Shift+l`, or the key that `key` in the `lock` block names.** It is there when the settings have such a block, and only then. It does the same as `bachctl lock` (ADR 0383): Bach locks at once and starts the lock program. Bach does it itself, with no other program in between.
2. **Bach looks for its own keys when a key arrives,** before it waits for a window manager and before XKB changes anything (`wayland/gripped.rs`). This goes for all three: the emergency key, the lock key and `Ctrl+Alt+Shift+R`. Nobody hears such a key, neither its press nor its end. The modifiers go to the app as before.
3. **What counts is what is held down.** Bach remembers the held keys of each keyboard, at most 128 on each of at most 64 keyboards. It asks the keymap what each key is on its own. So Alt stays Alt, whatever it does together with Shift, and the order of the presses does not matter. Exactly the modifiers of the key have to be held; the left and the right ones are the same, and they may be on different keyboards. Caps Lock and Num Lock do not matter. What is held is forgotten at a console switch and when the keyboard goes.
4. **It does not matter which layout is on.** Bach knows all layouts of the settings and asks for none of them which one is in use. A window manager that holds a round, or a lock that comes in between, can keep back a change of the layout, so Bach could be wrong about that.
   - **A letter counts at its place in every layout.** With `us,ru` the key works while Russian is on, at the place where `us` has the letter. When no layout has it, as with Hebrew and Russian alone, the place on a US keyboard counts. Return, digits and letters have such a place. With two Latin layouts both places of the letter lock. This is broader than ADR 0196, on purpose: for a key that locks it is better to work once too often.
   - **For the three keys with Ctrl+Alt+Shift a modifier counts when it is one in any layout.** Nothing is typed with those three together. When no key gives one of them any more, it sits where a US keyboard has it, and there it is nothing else. With `lv3:alt_switch` both Alt keys choose the third character. With `altwin:swap_alt_win,grp:win_switch` they are Super, and the Windows keys change the layout. The three keys work in both.
   - **For any other key a modifier counts only when it is that one in every layout,** and no key may be held that is a further modifier in any of them. With `us,pl` the right Alt key is Alt in the first layout and AltGr in the second. With `key "Alt+l"` only the left one locks, so typing `ł` never does.
   - One place can hold two of these keys, as with `us` and bépo, where the L of the one is the R of the other. Then the lock key wins over `Ctrl+Alt+Shift+R`, which has its other place still. In the rare case that it has none left, as with Portuguese Nativo beside Turkish F, the place where a US keyboard has the R starts the window manager anew, or the next letter to the right of it when that place locks too. `bachctl wm restart` does the same.
5. **When the named key cannot be used on this keyboard, the usual one locks.** There are four reasons:
   - The keyboard has no such key, as with `key "Super+F13"` on a keymap without F13.
   - One of its modifiers is missing in a layout. With `us,pl` and `grp:lalt_toggle` the left Alt key changes the layout and the right one is AltGr in Polish, so nothing is left for `Alt+l`.
   - The same fingers stop Bach or change the console. With the option `altwin:swap_alt_win`, `Super+Ctrl+BackSpace` is pressed with the keys that say Ctrl, Alt and Backspace. Bach looks for that combination by the places of the keys, whatever the layout says (ADR 0163), and so it would end the session of somebody who wants to lock it. Bach compares the places each time the keymap changes.
   - Another of Bach's keys has the same place in some layout: `Ctrl+Alt+Shift+R`, `Ctrl+Alt+Shift+Return` or one of safe mode's three. With `us,fr` the A of the one is the Q of the other, so `Super+Shift+a` would take `Super+Shift+q`, which closes a window. This also counts when the modifiers have other names but the same fingers press them: where both Alt keys are Super and nothing is Alt, `Super+Ctrl+Shift+Return` is pressed like the emergency key.

   Bach says so once, and `bachctl status` shows the key that locks and why the named one does not. It looks again after each change of the `keyboard` block, and when that and the `lock` block change with one save it judges them together. The RFC wanted to refuse the whole file. But then a change of the layout alone could make the file useless, and Bach would go on with older settings, perhaps without a `lock` block. A lock key that is always there is worth more, and the usual one is always there.
6. **What the file refuses:** a key that types something and has none of `Ctrl`, `Alt` and `Super` with it; a key that Bach uses already, which are the console keys, the ones of rule 2, Ctrl+Alt+Backspace and safe mode's three; and `Mod`, which is a word of `wm.kdl`. F1 to F24, `Pause`, `Print` and the names that begin with `XF86` may stand alone.
7. **While the session is locked,** the lock key goes to nobody and changes nothing. It stays the key of that lock: a change of the `lock` block counts from the next lock on, for the key as for the program (ADR 0383), or from `bachctl lock take` on. A key pressed just before such a change locks with the block of its moment. The session also waits for the lock key to be let go before it opens, as for every other key (ADR 0381 rule 5). That counts what is really held, so also a key whose press nobody heard because the lock came first. With a guarded lock program it will end the finger until a right password; that comes with the guard. The emergency key does what ADR 0383 says, and `Ctrl+Alt+Shift+R` goes to the lock program, as before. Without a `lock` block all of this stays as it was: the lock key is an app's key like any other.
8. **`bachctl status` names the key** in the line about the lock, open or locked.

## Consequences

- `Ctrl+Alt+Shift+Return` and `Ctrl+Alt+Shift+R` now also work with `grp:alt_shift_toggle` and its like, and while a window manager is busy.
- A `bind` line in `wm.kdl` for the same key never fires. `bach-wm check` does not say so, since it reads only its own file.
- An app that wants the key, such as an editor with that shortcut, never hears it while a `lock` block is there. `key` chooses another one.
- On a keyboard whose Alt keys are Super and whose Windows keys are taken too, the lock key is also `Super+Ctrl+Shift+l`, and no app hears that.
- A keyboard on which a key is stuck, say Super, keeps the lock key from working, since exactly its modifiers count. `bachctl lock` is not affected.
- Whoever sits at the computer can lock it, as before. The key opens nothing.
- With the starter gone the key locks like `bachctl lock` does, and then only `bachctl lock take PROGRAM` brings a lock program in (ADR 0385). `bachctl status` says so before.
- Tests: the keymap rules with real keymaps, four options that change the layout, two that move a modifier, four sets that take one or two away, and none at all; AltGr; modifiers that only some layouts have; places that hold two of Bach's keys; the console keys, pressed through the code that acts on them (`gripped.rs`); the key over a real Wayland connection, in six settings and four orders of pressing, over two keyboards, after a console switch, with another key, with one that is missing, with a block that changes right after the press or while locked, and held down while the session is to open (`wayland/lockers.rs`); all three keys, a change of the layout and a key that stays down while a window manager holds its round (`wayland/wm_keys.rs`). The VM test changes layouts with Alt+Shift. It locks with the key, presses it again at the lock, and looks at every key the lock program heard. Three new planted VM bugs.
- Not tried: a real keyboard. The key is on the list of the hands-on guide.

## In plain words

`Ctrl+Alt+Shift+L` locks your session, or any other key you choose in the settings. It belongs to Bach, so no app and no window manager can catch it, not even one that hangs or fills the screen. If you ever doubt that the lock you see is the real one, press that key first: then it is. It works in every keyboard layout, also when you switch layouts with Alt+Shift. While fixing that, the key that starts a hanging window manager anew got the same treatment.
