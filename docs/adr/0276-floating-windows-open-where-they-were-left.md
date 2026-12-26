# 0276: Floating windows open where they were left

Status: Accepted

## Context

A calculator, a music player or a small video window is put into its corner by hand and should open there the next time, also after a reboot. A rule can give a fixed size and position (ADR 0271), but the person then has to work out the numbers.

## Options considered

- **Remember every floating window.** Nothing to set, but most dialogs belong over their parent, and one that was pushed aside once would then open there for good. Rejected.
- **A name for each remembered place in the rule** (`remember "video"`), so that an app can have several. More to write, and a rule for all floating windows could not use it. Not now; the word `yes` leaves room for it.
- **`remember yes` in a rule, with one place for each app.** Chosen.

## Decision

1. **`remember yes`** in a rule (ADR 0271): a window that the rule fits and that opens floating opens with the size and at the place where the last such window of its app was left. It goes before `size` and `position` of the rules, which count until there is such a place. With `remember yes` in a rule without a `match` line all floating windows are remembered. The rules decide this once, when the window opens (ADR 0271 rule 4), with the app id it has then: a title that changes or a file that is saved changes nothing for an open window, and `bach-wm` keeps the decision in its note (ADR 0238) for its next start.
2. **A place is kept for each app id, and for its dialogs apart from its main windows.** Two kinds of floating main windows of one app share one place. An app id that is empty, longer than 128 bytes or has control characters is not remembered.
3. **What counts is what the person did by hand**: moving or resizing with the keys or the mouse, once the drag has ended. It counts at once, so a window that opens in the same round already uses it. A click or a key that moves nothing does not count, and where `bach-wm` put a window by itself is not a place to remember. What is done to a window while it is maximized or fullscreen does not count either.
4. **The place is a distance from the corner of the screen's free area**, so it is the same place on every monitor and under a bar. On a smaller screen the window is kept in sight as every floating window is. The rule says nothing about the workspace or the monitor: the window opens where the person is, or where `workspace` or `monitor` send it.
5. **The file** is `$XDG_STATE_HOME/bach-wm/places`, beside the homes of the workspaces (ADR 0248) and written in the same way: from a thread of its own, whole or not at all, for its owner alone. It holds the 256 places that changed last. A line that makes no sense in it is passed over. **A file that is there but cannot be read, or that has another first line, is left as it is**: `bach-wm` says so, remembers nothing from it and writes nothing into it. When the file is gone, the next `bach-wm` begins a new one. So a newer file survives an older `bach-wm`. The same now holds for `homes`, which ADR 0248 rule 6 let `bach-wm` replace.
6. **Two sessions of one person keep each other's places.** The thread that writes takes a lock (`places.lock`, held only for the write, waited for at most a second and then tried again like any failed write), reads the file as it is now, puts in only what was moved in its own session since its last write that succeeded, in that order, and replaces the file. Each move has a number, so one that goes back to the old place counts too. For one app the later writer wins. A running `bach-wm` hears of the other's places when it starts the next time. `homes` is written in the same way. Only where the file system says that it knows no locks, the file is written without one; a lock that fails in another way is a failed write.

## Consequences

- `places.rs` in `bach-wm-model` holds the places and their text, `Wm::remember_place` notes one after each move by hand. `homes.rs` in `bach-wm` is now `kept.rs` and writes both files, each with a thread.
- The file says which apps the person used with such a rule, as the shell's history says more.
- Tests: places kept and read back, a full file, broken lines, a file of another kind, the same place with and without a border, on another screen and in a new `bach-wm`, a drag, a click that moves nothing, a screen that moves during a drag, a title and rules that change while the window is open, a maximized window, two writers at once, a lock that is held or is no file, and two tests with Bach's real server: one resizes a window, ends everything and opens it again, the other leaves a newer file alone.

## In plain words

Put `remember yes` into a rule, move the window where you like it, and the next one of that app opens there with the same size, also after a reboot. `bach-wm` only remembers what you did by hand.
