# 0273: Questions to bach-wm

Status: Accepted

## Context

`bach-wm msg` (ADR 0272) has `bach-wm` do things. A person who writes a window rule has to know the app id and the title of a window, and whether the rule fits it. A script has to know which workspace is shown or where a window stands. `bach-wm` alone knows all of that.

## Options considered

- **The shape of i3's or sway's answers**, a tree of containers. `bach-wm` has no such tree, so the answers would look right and be wrong in the details. Rejected, as in ADR 0272.
- **JSON only.** One form to keep, but a person who only wants an app id would have to read it or pipe it into another tool. Rejected.
- **Plain lines for a person, and JSON when asked.** Chosen.
- For writing JSON: **the `serde_json` crate**, or **a small writer of our own**. The answers are written and never read by `bach-wm`, and need six kinds of values. Our own is 100 lines and no dependency. Chosen; it can give way to the crate when `bach-wm` has to read JSON.

## Decision

1. **Six questions**, each one word: `bach-wm msg windows`, `workspaces`, `monitors`, `mode`, `settings` and `rules`. `--json` before or after the word asks for JSON. No question has the name of an action but `mode`: alone it asks, with a name after it it changes the mode. A settings file may call a mode `--json`; `msg mode --json` then enters it, and `msg --json mode` still asks.
2. **What is told.**
   - `windows`: each window's number, app id, title, parent, workspace and monitor, whether it is shown, focused, floating, fullscreen, fake fullscreen, maximized, pinned or asks for attention, and where it stands on the desktop with its border. A window that is not shown has no place.
   - `workspaces`: number, monitor, shown, focused, asks for attention, layout, count of windows.
   - `monitors`: the name from `config.kdl`, the monitor's own name, its place on the desktop, the part the bars leave free, the workspace it shows, whether it has the focus and whether it was unplugged a moment ago and is kept.
   - `mode`: the name of the key mode.
   - `settings`: where the settings come from and what they are, in the words of the file. When the file was refused, at the start or on a save, every mistake is told again with its line, and `kept` says whether the settings from before are used or the built-in ones.
   - `rules`: each window with what a `match` line can see of it, and the lines of the rules that fit; without a rule in the file it still lists the windows, because a first rule needs their app ids. It goes by the window as it is now. A rule counts when a window opens (ADR 0271), so a window whose title changed later may not have opened by the rules it is told with.
3. **The window's number** is the one Bach gives it (ADR 0237). No other window gets it while Bach runs, also not after `bach-wm` restarts.
4. **The JSON is one line**, and its names and meanings stay: a later version may add names, and a script should pass over those it does not know. What a value cannot say is `null`. The plain lines are for people and can change.
5. **What an app says about itself is only text.** A title is quoted in the plain lines, and control characters of any answer are escaped or replaced, so a title cannot move the cursor of the terminal it is read in or add a line of its own.
6. **An answer is what `bach-wm` decided in one manage round.** It is copied after that round's layout is made, so what an app or a bar asked at the start of the round is told together with the places that follow from it, and every command before the question has been done. A place is where the window is about to stand: the app may still have to redraw.
7. **The main loop only copies.** The thread of the client finds the rules that fit and writes the text, so many rules or a long answer do not hold up a round.
8. **An answer is at most 16 MiB.** Both ends know that number. Writing stops there, and the client is told that the answer is too long instead of getting a part of it.

## Consequences

- `state.rs` in `bach-wm-model` makes the copy (`Wm::state`, `Wm::ruled`), `tell.rs` in `bach-wm` turns it into lines or JSON, `json.rs` writes the JSON. The stream of changes that follows tells the same state in the same names.
- `config::load` and the thread that reads the file again say where the settings stand (`Standing`), and each rule keeps the line it was written on.
- Any program of the same user can read the titles of all windows this way, which can hold private text. Such a program can already read the person's files; one in a sandbox does not reach the socket (ADR 0272).
- Tests: every answer in both forms, all states of the file, titles made to break the output, the state against the model, and a test with Bach's real server that asks after commands and after a broken save.

## In plain words

You can ask `bach-wm` what it knows. `bach-wm msg windows` lists your windows with their app ids and titles, which is what you need to write a rule. `bach-wm msg rules` then shows which rules fit which window, by their line in the file. `bach-wm msg settings` says whether your file is used and, if not, what is wrong with it. Scripts add `--json` to get the same facts in a form that programs read.
