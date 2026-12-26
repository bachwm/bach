# 0233: wm.kdl, bach-wm's settings file

Status: Accepted; what rule 6 says about reading the file once is replaced by 0270, which also lowers the 512 key lines of rule 3 to 400; 0510 adds `while-locked=yes` to the key lines

## Context

W1a of `bach-wm` has i3's default keys, gaps and focus built in (ADR 0231). The design (Dec 17 to 20, 2026) decided that `bach-wm` has its own file, `~/.config/bach/wm.kdl`, read by the same strict reader as `config.kdl` (ADR 0012, 0043), and a `bach-wm check` command. The keys a file gives could change i3's defaults or replace them. They change them, so that a short file is enough.

## Decision

1. **The file** is `$XDG_CONFIG_HOME/bach/wm.kdl`, or `~/.config/bach/wm.kdl` when `XDG_CONFIG_HOME` is not a full path. It is read by `bach-config`'s `wm` module, with the parser of `config.kdl` and its rules: `version 1` first, every setting at most once, an unknown setting, word, key name or property is an error with its line and column, at most 256 kB.
2. **Settings**: `modifier super|alt|ctrl` (what `Mod` means, also for the mouse; Super when left out), `terminal "program" "arguments"…` (what Mod+Enter runs; else ADR 0232 rule 3), `gaps inner=N outer=N` (0 to 200 each; 5 and 10 when left out), `focus follows-mouse|click`, `layout dwindle|master` (ADR 0234), `no-default-keys`, one `keys { }` block for the default mode and one `mode "name" { }` block for each other mode (at most 32).
3. **Key lines**: `bind "KEYS" ACTION ARGUMENTS [repeat=yes]` and `unbind "KEYS"`, at most 512 in the file. `KEYS` is modifiers and one key name joined with `+`: the modifiers `Mod`, `Super`, `Shift`, `Ctrl` and `Alt`, each at most once, and the key a lower-case letter, a digit, F1 to F24 or one of a fixed list of XKB names (`Return`, `space`, `semicolon`, `Left`, `XF86AudioMute` and others). A key stands at most once in a block, with `Mod` read as the file's modifier wherever that line stands (so `Mod+h` and `Super+h` are the same key when the modifier is Super), and `repeat` at most once on a line. A key that Bach keeps for itself, and never gives to a window manager, cannot be bound: Ctrl+Alt with BackSpace or F1 to F12, and Ctrl+Alt+Shift with Return or r without Super (ADR 0196 rule 10, 0198), so no mode can depend on one to be left. The actions are `run`, `close`, `focus`, `move`, `workspace`, `send-to-workspace`, `fullscreen`, `float`, `focus-layer`, `flip-split`, `layout`, `swap-master` (ADR 0234), `mode` and `resize`.
4. **Keys change the defaults.** `bach-wm` starts from i3's keys (ADR 0231 rule 6) with the file's modifier and terminal. In each block, in order, a `bind` replaces the default with the same keys in that mode or adds one, and an `unbind` removes one; an `unbind` of a key the mode does not have is an error. A `mode` block for a mode that does not exist makes it, also when it is empty. `no-default-keys` starts from no keys at all. The mouse's move and resize stay on Mod with the left and right button.
5. **Every mode leads back**: from every mode, keys must lead back to the default mode, directly or through other modes (two modes that only go to each other trap the user and are refused), and a key may only go to a mode that exists; otherwise the file is refused.
6. **A file with any error is not used.** `bach-wm` starts with the built-in settings and says each error, with the file's path, line and column, on its standard error; the errors found once the keys are put together (an `unbind` of a missing key, a key to a missing mode, a mode with no way back) have the line of the key or of the mode's block too. All errors are told together, those of the settings and those of the keys, in the order of their lines, at most 32, as for `config.kdl` (ADR 0043); a key check may then also tell what follows from a line already refused. With no file it starts with the built-in settings and says nothing. The file is read once, when `bach-wm` starts; reading it again on save is W3.
7. **`bach-wm check [FILE]`** reads FILE, or the file of rule 1, without Bach, says `fine` or each error on its standard output, and ends with 0 when the file can be used and 1 when not. A missing file of rule 1 is fine; a missing FILE is not.

## Consequences

- `crates/bach-config/src/wm.rs` with its tests; `bach-config` keeps no dependency.
- `crates/bach-wm/src/config.rs` turns the file into `bach-wm-model`'s settings; `Bindings` in `bach-wm-model` learns `bind`, `unbind`, `buttons_only` and `broken`.
- `bach-wm` depends on `bach-config` (`architecture/dependencies.toml`).
- The layout, border and window-rule settings come with the W1b and W3 work that uses them, each in its own ADR.

## In plain words

You can now write your own keys for bach-wm in `~/.config/bach/wm.kdl`, for example `bind "Mod+h" focus left`. Anything you do not write keeps i3's default. If the file has a mistake, bach-wm still starts with the defaults and tells you the line, and `bach-wm check` tells you before you restart.
