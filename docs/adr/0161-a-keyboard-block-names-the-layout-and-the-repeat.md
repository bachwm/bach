# 0161: A keyboard block names the layout and the repeat

Status: Accepted

## Context

M6 lets apps hear the keyboard. A person who types in more than one language, or uses another layout than the US one, must be able to say so, and the roadmap names keyboard layouts through XKB as an M6 feature. XKB is the keyboard description every Linux desktop uses: a layout (`us`, `ru`, `de`), a variant of it (`dvorak`, `phonetic`), options that change single keys or name the keys that switch layouts (`caps:escape`, `grp:alt_shift_toggle`), and a model of the physical keyboard (`pc105`). Bach's Wayland library compiles these names into the keymap it sends to apps.

Two more things are set for the whole keyboard: how long a key is held before it repeats, and how many times a second it repeats then. Every app repeats keys itself, from these two numbers that the compositor sends it.

The settings file has one form for each setting and refuses what it does not know (ADR 0012, 0043). This record is about what the file can say about the keyboard and what is refused when it is read. Using the block, building the keymap from it and what happens when XKB does not know a name, comes with the next PR and its own record.

## Decision

1. **One `keyboard` block, with no value of its own.**

   ```kdl
   keyboard {
       layout "us,ru"
       variant ",phonetic"
       options "grp:alt_shift_toggle,caps:escape"
       model "pc105"
       repeat-delay-ms 600
       repeat-rate 25
   }
   ```

   Every setting in it may be left out, and so may the block. What is left out is Bach's to choose; the next record says what it chooses.

2. **The XKB names are written as XKB writes them:** one text each, with the names split by commas, the form found in sway's and Hyprland's files and printed by `localectl`. People copy these lines more often than they type them.

3. **Each name is short and plain.** A name is 1 to 64 bytes of letters, digits, `_` and `-`, and an option may also hold `:`, as in `caps:escape`: the characters the names XKB ships are made of. A text is at most 256 bytes. No space, no other mark and nothing outside ASCII is accepted. XKB reads `+`, `:` and parentheses in a layout as an expression that names more layouts (`us+ru:2` is two, `fr(azerty)` is a layout and its variant), so they are refused there: a layout is written in `layout` and its variant in `variant`. So nothing in the file can reach the keymap compiler as anything but a plain name, and the counts below are the counts XKB sees.

4. **The counts are XKB's own.** `layout` names 1 to 4 layouts, the most XKB switches between. `variant` names at most one variant for each layout, by position, and a position may be empty for a layout without one (`",phonetic"`: no variant for `us`, `phonetic` for `ru`); it may not name more variants than there are layouts, counting one layout when `layout` is left out. `options` names 1 to 16 options. `model` names exactly one model. An empty name is refused everywhere but in `variant`.

5. **The repeat is two whole numbers.** `repeat-delay-ms` is from 100 to 5000 milliseconds. `repeat-rate` is from 0 to 100 keys a second, where 0 means that a held key is not repeated, as the Wayland protocol says.

6. **The reader does not know XKB.** It cannot tell whether `xx` is a layout XKB has. A file whose names are well formed is read, and what Bach does with a name XKB refuses belongs to the next record. So a layout XKB lacks does not make the whole file be refused, and the screens keep following the rest of the file.

7. **The block knows only these six settings, each once,** and the file has at most one `keyboard` block. Settings for mice, touchpads and touch screens come with their own steps of M6, in blocks of their own.

## Consequences

- `bach_config::Settings` gains `keyboard: Option<Keyboard>`. `bach-core` reads it from the next PR on; until then a `keyboard` block is read and checked but changes nothing.
- Tests in `crates/bach-config/src/tests.rs`: the block read whole, every name and count refused with the form shown, the repeat ranges at both ends, the block given twice, a value given to the block, and a variant for a layout that is not there.

## In plain words

The settings file can now say which keyboard layouts you use and how fast a held key repeats, in the same words other Linux desktops use, for example `layout "us,ru"` and `options "grp:alt_shift_toggle"` to switch between them with Alt+Shift. The file checks that the names are well formed and that there are no more than four layouts. It cannot know whether a layout really exists; what Bach does with an unknown one comes in the next step, together with the code that uses the block.
