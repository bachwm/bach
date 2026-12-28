# 0012: Configuration is strict, declarative KDL

Status: Accepted, partly superseded by 0043 (which parser reads the file, what of KDL 2 the file may use, and the limits) and by 0088 (the watcher has its own clock, remembers the file's bytes and not a hash, and takes saves one after the other); no rollback command (0658); and by 0656 (rule 5: Bach reads the file twice a second and watches no folder); and by 0709 (rule 2: older versions of the file are read from the beta on)

## Context

ADR 0011 gave Bach its first user settings (the grace period, a lid that keeps the panel lit, "keep refresh rate", the GPU that draws a screen, monitor aliases) and decided that hand-written settings live apart from the layouts Bach remembers. Bach needs a configuration format and rules for loading it before the first setting lands.

Roadmap invariant INV-07 says an invalid configuration can never become authoritative, INV-11 bounds every queue and cache, and AD-02 puts window management policy (layouts, workspaces, window rules) in an external window manager (M7). Bach's own configuration therefore covers the compositor: monitors and their aliases, the display-change settings of ADR 0011, input devices, and the few bindings the compositor itself owns, such as switching VT. A window manager has its own configuration.

The principle: the configuration describes what the user wants, within a validated contract, and the compositor owns all execution, state transitions, invariants, recovery and resources. That leaves far fewer ways to fail, and keeps Bach testable.

How others do it:

- **Hyprland** replaced its home-made syntax with an embedded Lua configuration in 0.55 (April 2026), because the old syntax had grown cluttered and unreliable, and Lua adds timers, events and callbacks that used to need plugins ([Hyprland][hypr-lua]).
- **awesome** configures itself in Lua. Its `--check` option only says the file is valid Lua; its documentation warns that a file that passes may still fail to load ([awesome][awesome-check]).
- **xmonad**'s configuration is a Haskell program compiled into the window manager, which lets users write their own layouts ([xmonad][xmonad]).
- **bspwm** has no configuration format: its `bspwmrc` is a shell script that sends commands to bspwm over a socket ([bspwm][bspwm]). An external program gets the power of a programming language without running inside the window manager.
- **niri** uses KDL with live reload. Its parser, knuffel, has had no release since April 2023 ([niri][niri-cargo], [knuffel][knuffel]).

KDL 2 ([spec][kdl2]) is a document language for configuration: a node has a name, arguments, properties (`key=value`) and an optional block of child nodes. Some of its rules work against a strict configuration: a property given twice silently takes the rightmost value, booleans are written `#true` and `#false`, the keywords `#inf`, `#-inf`, `#nan` and `#null` exist, and any value may carry a type annotation such as `(u8)5`. The reference Rust parser, the `kdl` crate (6.7, Apache-2.0, requires Rust 1.95), parses KDL 2 and keeps source positions; it pulls in `miette`, `num-traits` and `winnow`.

## Decision

1. **Configuration is data, never code.** The file describes desired settings. Bach embeds no scripting language and loads no plugins into the compositor. Users who want logic generate the file from any language they like. Behaviour that reacts at run time goes through external processes: the window manager protocol (M7) and a `bachctl` socket for commands and events. Both use bounded queues with backpressure, and Bach never waits on an external process from its event loop.

2. **The format is KDL 2 with Bach's strict profile.** The file stays standard KDL that any KDL editor can highlight; the strictness lives in Bach's reader.
   - KDL 2 only. Bach parses every file as KDL 2; syntax that only KDL 1 has, such as a bare `true` or `null`, fails with a message saying the file looks like KDL 1.
   - The first node is `version 1`. Bach reads every schema version it has shipped, and an unknown version is an error.
   - Every setting has exactly one form: a fixed set of arguments, properties and children. Any other form is an error.
   - Unknown node and property names are errors.
   - Nothing is overridden silently. A property given twice on one node is an error, despite KDL's rightmost-wins rule, and so is a setting given twice in one block. Only nodes meant to repeat may repeat, each repeating node has a key (an output's identity or alias), and two with the same key are an error.
   - Types are exact: a number where a number is expected, within its range, and a string where a string is expected. Type annotations, `#null`, `#inf`, `#-inf` and `#nan` are errors. Numbers are written in decimal, and a duration or size carries its unit in the setting's name (`grace-period-ms 3000`).
   - Switches are words, not booleans: `vrr off`, `vrr on`, later perhaps `vrr fullscreen`. `#true` and `#false` are not used.
   - Names are lowercase words joined by dashes.
   - Order means something only where a setting says so; elsewhere moving nodes around changes nothing.
   - Comments, `/-` to switch off a node, multi-line and raw strings are allowed.
   - The file is bounded, so a hostile file cannot exhaust memory or stack (INV-11). Bach reads at most a fixed number of bytes, then runs a linear pre-scan that rejects nesting deeper than a fixed limit, counting every block, including blocks switched off with `/-` and ignoring braces inside strings and comments. Only a file that passes reaches the KDL parser, which runs on a worker thread with a stack size Bach sets and has tested at that limit. The number of each repeating node is limited too. The limits are set when the reader is written.

3. **Monitors are named by identity or alias, never by connector name.** An `output` node names a monitor by the identity string `bachctl` shows for it (ADR 0011 rule 1; for a monitor without an EDID, its port) or by an alias. An alias is unique and binds one or more identities. Two `output` nodes that can select the same monitor are an error, and the check is static: an alias stands for every identity it binds, connected or not. So with alias `work` bound to A and B, `output "work"` next to `output "B"` is rejected even when only A is plugged in, and by `bachctl config validate` with no compositor at all. A mapping made later with `bachctl` that would let two blocks select one monitor is refused, and at load a remembered mapping that conflicts with the file is ignored and reported, because the file wins. Precedence: the hand-written file wins over remembered state, which wins over built-in defaults.

4. **Loading is a transaction.** Every load, at startup or on reload, runs the same steps. On a worker thread: read the file (bounded), pre-scan it, parse it as KDL 2, map it to typed Rust settings with the strict reader, and check the settings against each other (conflicting aliases, overlapping `output` nodes, settings out of range together). These steps are pure and never look at hardware state. Then, on the event loop: plan the change against the running configuration and the current hardware state, and commit. A failure at any step leaves the running configuration untouched and reports every error found, each with file, line and column. A configuration becomes authoritative only whole.
   - Loads are serialized, latest wins. Each request (a save, `bachctl config reload`, `rollback`, startup) gets a generation number. At most one load runs on the worker and at most one waits; a newer request replaces the waiting one. A finished load is committed only if no newer request exists, so a slow parse of an older save can never overwrite a newer configuration (INV-05). The commit on the event loop changes memory only; recovery data is written afterwards, off the loop (rule 6).
   - Applying is idempotent: loading a configuration identical to the running one changes nothing, the recovery copies included, and creates nothing twice.
   - Hardware does not roll back atomically, so settings that touch screens become the new desired configuration and go through ADR 0008's reconciliation and ADR 0011's rules, including step-down and recovery; a fallback is never mistaken for the user's choice.

5. **Reload is live.** Bach watches the directory that holds the file, off the event loop, so a file replaced by renaming a temporary file over it, as editors do, or created after startup is noticed every time. If that directory, or a folder above it, does not exist yet, as on a fresh install, Bach watches the nearest folder that does exist and moves the watch down as folders appear; when a watched folder is removed or replaced it moves back up. ADR 0003's periodic timer also checks the path, so a missed watch event is repaired within one interval. Bach remembers a hash of the file's contents as it last read them, apart from the running configuration. Every watch event and every timer tick reads the file, bounded and off the loop, and starts a load only when its contents differ from that hash, so a rewrite that keeps the size and modification time is still seen. Rollback leaves that record alone, so a rolled-back configuration keeps running until the next save or explicit reload, and an unchanged broken file is reported once, not on every tick. It waits until changes have been quiet for 0.5 seconds and reads the path again; `bachctl config reload` does the same at once. A broken save keeps the old configuration and reports why. A file deleted while Bach runs also keeps the running configuration, and Bach reports it.

6. **A broken file never stops the session.** Bach keeps two recovery copies: the configuration running now, which is the last known good one, and the one accepted before it. The pair lives in memory, where each commit updates it, and is mirrored to one file in the state directory.
   - After every committed load the pair moves up by one.
   - Nothing is written on the event loop. The commit hands an unchangeable snapshot of the pair, tagged with its generation, to a single I/O worker. At most one write runs and one waits, and a newer snapshot replaces the waiting one. A write that fails or stalls is reported and never changes what runs; the next write sends the pair from memory, so the disk catches up with the real history.
   - The pair is one record in one file. It is written to a temporary file, flushed, renamed into place, and the folder is flushed, so the disk always holds the old pair or the new pair, never half of each.
   - At startup a missing file means built-in defaults. An invalid file falls back to the last known good copy, read with the same limits and checked by the same reader as the file. If that copy is missing, unreadable, from an unknown schema version or invalid, Bach uses the built-in defaults. Bach says which one it used.
   - Loads that fall back, and safe mode, never overwrite the recovery copies.
   - `bach-core --safe-mode` ignores the file and the remembered state and starts with built-in defaults, for a configuration that is valid but unusable.
   - A configuration, however malformed or hostile, never causes a panic.

7. **Two files.** The hand-written file is `$XDG_CONFIG_HOME/bach/config.kdl`. The compositor never writes it; only `bachctl config fmt`, run by the user, does. Remembered layouts, mappings made with `bachctl` and the last known good copy live in `$XDG_STATE_HOME/bach`, in a format Bach owns.

8. **One schema, in one pure crate.** A new crate, `bach-config`, turns text into typed settings or a list of errors. It does no I/O and depends only on `kdl` (default features off, `span` on, for source positions); errors are formatted by Bach, not by `miette`'s reporter. `bach-core` reads and watches the file and applies the result. Documentation, error messages and `bachctl config show` come from the same schema, so they never disagree.

9. **Commands.** `bachctl config validate [FILE]` checks a file without a running compositor. `bachctl config show` prints the effective settings, each marked as default, hand-written or remembered. `bachctl config rollback` makes the configuration accepted before the running one run again: the two recovery copies swap, so a second rollback undoes the first, and with only one accepted configuration it says there is nothing to roll back to. It leaves the file alone, so the next save or restart tries the file again. `bachctl config fmt` rewrites a file in the one standard layout, only when run: it keeps every comment, checks the file first, writes it atomically, and leaves the original untouched if anything fails.

An example, illustrative only; each setting's exact name is fixed when it lands:

```kdl
version 1

grace-period-ms 3000
lid-closed-panel off

output "work-left" {
    monitor "DEL U2720Q 7XYZ123"
    scale 1.5
    position x=0 y=0
    vrr on
    keep refresh-rate
}
```

## Consequences

- The first PR that adds a setting (expected in M2, the grace period) creates `bach-config` with the strict profile and the version node, adds `kdl` to `architecture/dependencies.toml` under this ADR, and implements startup fallback, the last known good copy and safe mode. M3 adds outputs, aliases, live reload and `bachctl config show`, `rollback` and `fmt`, once `bachctl` exists.
- Tests: arbitrary input never panics the reader (property test); every rule of the strict profile has a test that a violating file is rejected with the right line; a KDL 1 file, an unknown version, a duplicated property, a duplicated setting and a wrong type are rejected; reading the output of `fmt` gives the same settings; loading the same file twice changes nothing; a broken save keeps the running configuration; an invalid file at startup falls back to the last known good copy, then to defaults, also when that copy is truncated or corrupt; an interrupted write at each step (temporary file, flush, rename); a failed write followed by another load or a rollback; recovery writes stalled while frames and configuration requests carry on; two valid configurations in a row and a rollback, which stays in force over several timer intervals until the next save; a rewrite that keeps the file's size and modification time; a KDL 1-only construct; nesting at and just past the limit, also inside a block switched off with `/-`; two loads finishing out of order, and a hotplug between parsing and commit; two atomic replacements of the file in a row, its first creation after startup with its folder missing too, and its folder removed and created again; overlapping `output` nodes with only part of an alias connected, and a `bachctl` mapping that would create an overlap; and output names: two monitors of one alias, an alias that looks like a suffixed name, a generated name that collides, and a held output whose monitor comes back while another took a similar name.
- Anything a user wants beyond the schema needs either a new setting or the socket. Bach accepts that cost instead of growing the format into a programming language: no variables, conditions, loops or expressions.
- The `bachctl` socket and the window manager protocol become compatibility contracts of their own, designed in M5 to M7.

## Open questions

1. **Default output names.** Decided: a monitor without an alias is named after its identity (`DEL-U2720Q-7XYZ`: maker, model and the end of the serial), not after its connector (`DP-5`). For a monitor with a unique identity the name stays the same across ports and reboots, so status bars and scripts keep working when a dock renumbers connectors. A monitor without a usable serial is named by maker and model, and one without an EDID is named after its port, so its name follows the port. When several monitors share a base name, the allocator of open question 2 adds numbered suffixes in the order the monitors appear, so their names can swap after a reboot; `bachctl` says when that is the case, and an alias fixes it.
2. **Two monitors of one alias at once, and alias edits.** Assumed: one allocator hands out every `wl_output` name, and it checks all outputs that exist, including outputs held through a blip, so a name is never given twice and a live output is never renamed. A monitor gets its alias, or its generated name, if that is free. Otherwise it gets the first free `<name>-2`, `<name>-3` and so on, skipping every name in use and every alias the file defines, so a second `desk` monitor never takes the name of a monitor whose alias is `desk-2`. An edited alias applies to outputs created after the reload.

## In plain words

Bach's settings file describes what you want, never how to do it. It is written in KDL, the format niri uses, but Bach reads it strictly: one way to write each setting, no unknown names, nothing set twice, exact types, and words like `on` and `off` instead of true and false. A file is checked completely before any of it takes effect, so a typo can never leave the desktop half-configured, and a broken file never stops you from logging in: Bach falls back to the last file that worked. Saving the file applies it. Anyone who wants scripting writes a program that talks to Bach from outside, so a crashing script never takes the desktop with it.

[hypr-lua]: https://hypr.land/news/26_lua/
[awesome-check]: https://awesomewm.org/apidoc/documentation/09-options.md.html
[xmonad]: https://xmonad.org/
[bspwm]: https://github.com/baskerville/bspwm/blob/master/README.md
[niri-cargo]: https://github.com/niri-wm/niri/blob/main/niri-config/Cargo.toml
[knuffel]: https://docs.rs/crate/knuffel/latest
[kdl2]: https://github.com/kdl-org/kdl/blob/main/draft-marchan-kdl2.md
