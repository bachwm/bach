# 0148: bachctl checks a settings file and shows the settings in use

Status: Accepted

## Context

ADR 0012 rule 9 promised `bachctl config` commands: one that checks a file without a running compositor (`validate`), one that shows the settings in effect and where each comes from (`show`), `rollback`, and `fmt`. A mistake in the settings file is reported only when Bach reads it, and then Bach goes on with the settings it had (ADR 0088), so a person learns about a typo after saving. Which settings a monitor really has is spread over the file, the changes kept with bachctl (ADR 0145), a trial (ADR 0144) and Bach's guess of the scale (ADR 0057).

`bachctl` never links `bach-core` and so far linked nothing of ours (ADR 0047).

## Decision

1. **`bachctl config check [FILE]` reads the file with `bach-config` itself.** Without a file it checks the one Bach reads: `$XDG_CONFIG_HOME/bach/config.kdl`, or `~/.config/bach/config.kdl`. It needs no running Bach. It says `FILE: the settings are fine`, or lists every mistake as `FILE:LINE:COLUMN: message`, the same words Bach would say, and ends with a failure. Only a regular file is read, and at most one byte more than a settings file may have. The file is opened once, without waiting, and that opened file is what is checked and read, so a pipe put in its place is refused and never waited for. Only an answer of Bach that begins with `refused: ` ends `bachctl` with a failure; a file named so does not. The command is called `check`, shorter than ADR 0012's `validate`.

2. **`bachctl` may depend on `bach-config`.** It is pure and has no dependency, so bachctl still talks to Bach only through its socket and still never links `bach-core` (ADR 0047). `architecture/dependencies.toml` allows it.

3. **`bachctl config show` asks Bach which settings it uses now.** One request line, `config show` (ADR 0105). The answer says where the settings come from (the same words as in `bachctl status`), the grace period, and then one line for each monitor that has a place, with each setting it has and where that comes from:

   ```
   settings: from the settings file
   grace-period-ms 6000 (the built-in value)
   place 1 "big" ("DEL-U2720Q-7XYZ"): mode 2560x1440 (kept with bachctl), scale 1.5 (from the settings), turned left (on trial)
   place 2 "BOE-0A1B": scale 1.25 (Bach's guess)
   "DEL-P2414H-42XY", not here: screen off (kept with bachctl)
   ```

   - A change on trial wins over a kept one, which wins over the settings, as Bach applies them (ADR 0143). "From the settings" means the settings Bach uses, which may be the copy of the last ones that worked; the first line says which.
   - A scale nobody set is shown as Bach's guess. Another setting nobody set is left out: Bach then chooses (the monitor's best mode, upright, not flipped, arranged, lit, its own picture).
   - A kept change of a monitor that is not plugged in is listed after the monitors.
   - A grace period the file does not write is shown as the built-in value (ADR 0071, 0072); one the file writes is shown as from the settings, also when it equals a built-in value.
   - At most 32 monitors and 32 kept changes of absent monitors are listed.
   - A control character, which the settings file can carry escaped inside a monitor's name, is shown escaped (`\n`, `\u{1b}`), so each monitor keeps one line and nothing reaches the terminal as a command.

4. **Not in this record:** `bachctl config reload` and `rollback` (ADR 0149); `bachctl config fmt`, after M3.

## Consequences

- `bachctl`: `Ask::Check`, `settings_file`, `check`. `bach-core`: `control::Request::ConfigShow`, `control::settings_shown`, `Driver::settings_shown`, `adapter::wish_settings`.
- `config show` names monitors, as `bachctl status` does; the answer goes only to the person who asks on the socket, never to the black box.
- The VM test's bachctl run asks `bachctl config show` during the trial and after the keep: the mode must be shown on trial, then kept. One bug is planted: the answer leaves the monitors out.

## In plain words

Two new commands help with the settings file.

```
bachctl config check
```

checks your settings file before Bach reads it, so you can find a typo before you save. It works even when Bach is not running, and it tells you each mistake with its line, exactly as Bach would.

```
bachctl config show
```

asks the running Bach which settings each monitor has now, and where each comes from: your settings file, a change you kept with bachctl, a change on its 15-second trial, or Bach's own guess.
