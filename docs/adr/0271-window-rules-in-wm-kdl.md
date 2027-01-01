# 0271: Window rules in wm.kdl

Status: Accepted; 0311 adds a scratchpad to the places of rule 5; 0312 closes the gap about a still pointer in the consequences; 0314 added `swallow` and `swallowed`, which 0750 takes away

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) decided that `wm.kdl` has window rules: which windows, by app id, title and kind, with exclusions, and what they get. Every rule that fits applies in the file's order and the later one wins. What a rule says about a window's place counts when the window opens; what it says about looks counts at once. This ADR covers the first of the two. Looks come with their effects (W5). The match "is it an X11 app" waits for X11 apps (after ADR 0254), and "at startup" and "remember" come with the parts of W3 that know when the session began and where windows were left.

## Options considered

- **One line per rule, `window-rule ACTION, PATTERN`, as in Hyprland.** Short for one setting, but the pattern is repeated for each of them and a mistake in one copy goes unseen. Rejected.
- **A block per rule, with its patterns first and its settings after them.** It reads like the rest of `wm.kdl`. Chosen.
- **Regular expressions for the patterns.** They need a dependency, and in app ids such as `org.mozilla.firefox` every dot would mean any letter. Rejected for now in favour of `*` and `?`, which cover the rules of the Hyprland setups that we looked at.

## Decision

1. **A rule** is a `rule { … }` block, at most 256 in the file. It holds up to 32 `match` and `exclude` lines and at least one setting, each setting once:

   ```kdl
   rule {
       match app-id="mpv" title="*Picture*"
       match app-id="pip"
       exclude window=dialog
       float yes
       size width=480 height="25%"
       position right=20 bottom=20
       focus no
   }
   ```

2. **Which windows.** A `match` or `exclude` line has one or more of `app-id=`, `title=` and `window=dialog` or `window=main`. A dialog is a window that names a parent. A line fits when all it says is true. A rule fits a window when at least one `match` line fits, or it has none, and no `exclude` line does. A pattern is the whole text; `*` stands for any text, also none, `?` for any one character, and nothing else is special. Upper and lower case differ. A window without an app id or a title counts as having an empty one.
3. **All rules that fit count**, in the file's order, setting by setting: a later rule changes only the settings it gives.
4. **When.** The rules are looked at once, in the round in which a window is first placed, with the app id and title it has then. A window that is open is never moved by a title that changes or a file that is saved; new rules count for the next window. When `bach-wm` restarts, the windows it finds in its note (ADR 0238) stay as they were, and the others are new.
5. **Where.** `workspace N` or `monitor "NAME"`, one of the two in a rule; over several rules the later one counts. A monitor goes by the name `config.kdl` gives it or its own, as for the ties of workspaces (ADR 0247), and means the workspace it shows; a monitor that is not there or only held is passed over. The person goes along to the window unless the rule says `focus no`. A window with a parent always opens with its parent, whatever its rules say about the place, also when both open in the same round. One that a rule floats and does not pin joins a parent that the app names later (ADR 0231), also one that opens in the same round, unless the person moved it; a size and position from its rule go along.
6. **How.** `float yes` or `no` decides against what `bach-wm` would do by itself, and a parent or a fixed size told later does not change whether the window floats. `fullscreen` and `maximize` decide how the window opens, also against what the app asked for before; what the app or the person asks later counts as always. `pin yes` floats the window too, and opens it on the workspace its screen shows, or, while no screen is there, on the one the next screen shows. A dialog with `pin yes` whose parent is out of sight waits there with it and is pinned from the moment the person goes to that workspace.
7. **Size and position** count for a window that opens floating; a tiled one leaves them alone, also when it is floated by hand later. A size is a number or a share of the screen without its bars, border included; it is kept inside that area and within the least and greatest size the app gave. A position is `center`, or a distance from one edge each way, measured from the border; the way that is left out is in the middle. Without a position a dialog opens over its parent and another window in the middle, as before; a dialog that opens together with its parent stands over the place the parent gets. A window that opens on a workspace out of sight gets its size and position when that workspace is first shown, also when `bach-wm` restarts in between: its note keeps them.
8. **`focus no`**: a floating window opens under the floating one with the focus, though over all tiles, and a pinned one over those that are not pinned, as always. The new window does not change which workspace or screen the person looks at, also when the app comes with a token that the person's click made (ADR 0207). On a workspace with no other window the new window is the one with the focus there. One that opens fullscreen or maximized covers its workspace and has that workspace's focus.
9. **A dialog is always drawn over its parent**, also when the parent is pinned and the dialog is not, when a rule tiles or maximizes the dialog of a floating window, or when the person clicks the parent. Only a fullscreen window covers its dialogs, as it covers everything on its screen (ADR 0236). Without this a rule that pins only the main windows of an app would hide their dialogs behind them.

## Consequences

- `rules.rs` in `bach-wm-model` holds the patterns and how rules are joined; `Wm::place_new_windows` applies them, parents before their dialogs, and `Wm::stand_new_floats` gives floats their place. The note (ADR 0238) has two new parts: a `spot` line for a size and position that still wait, and `pin-waits` for a pin that does. An older `bach-wm` leaves both out. `bach-config` reads them and knows nothing of how they are applied. The random test changes the rules in the middle of its runs.
- When focus follows the mouse, a window with `focus no` that opens right under a still pointer, with nothing over it there, gets the focus from the pointer all the same. Bach tells which window is under the pointer and not whether the pointer moved. Telling the two apart is a small addition to the protocol that can come if this is missed.
- Which rules hit a window can be asked once `bach-wm` answers questions, the next part of W3. Until then an app id can be found with the app's own means or guessed from its `.desktop` file.

## In plain words

You can write in `wm.kdl` that a certain app always floats, opens on workspace 3 or on the big monitor, has a certain size and corner, or never takes the focus. Save the file, and the next window of that app obeys. Windows that are already open stay where they are.
