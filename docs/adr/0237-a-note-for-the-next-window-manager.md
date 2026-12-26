# 0237: A note Bach keeps for the next window manager, and window numbers that stay

Status: Accepted

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) asked that a restart of the window manager bring the layout back as it was: the same workspaces, the same windows on them, the same splits. A new window manager is told every window as it stands (ADR 0194), but not which workspace each was on or how the tiles were split, and it cannot tell one `bach_wm_window_v1` from the last run's, since those objects are made anew for each window manager. Bach keeps a note for it, rather than a file the window manager writes itself or no memory at all: a note survives a crash at any moment, needs no file, and goes with Bach's own lifetime, which is exactly as long as the windows' numbers mean anything.

## Decision

1. **Window numbers.** Each `bach_wm_window_v1` is told `identifier(hi, lo)` right after the `window` event: Bach's own number for the window, `hi * 2^32 + lo`. Bach never gives a number to another window while it runs, so the same window has the same number for every window manager.
2. **Writing the note.** `bach_wm_v1.write_note(part)` adds bytes to a draft and `keep_note` makes the draft the note, in place of the one before; keeping an empty draft leaves no note. Both may come at any time while in control: they are not wishes and belong to no round. A draft longer than 64 KiB drops the window manager with the new error `note_too_long` (11), and the note kept before it stays.
3. **Reading it.** A window manager that takes control is told the note after the `seat` event and before its first `manage_start`, as `note(part)` events of at most 4,000 bytes each, so each fits a Wayland message, then `note_end`, which comes also when there is no note.
4. **Who keeps it.** Bach keeps one note while it runs, for whichever window manager comes next: the configured one started again, one restarted with `bachctl wm restart`, or one taken by hand with `bachctl wm take`. A draft that was not kept is thrown away when its window manager goes. Bach never writes the note to disk, never reads it, and does not keep it across its own restart, after which no window has its old number anyway.

## Consequences

- `bach-model` gets `Note` (`note.rs`) and `Why::Note`. The test window manager `cargo xtask wayland-wm` ignores the new events.
- bach-wm writes and reads its layout through the note in the next PR (W1c-2b, ADR 0238). Until then it ignores it.
- The note is the window manager's own business: a window manager could keep anything there, but it is only as private as the person's own session, like the window manager itself.

## In plain words

When the window manager is restarted, Bach now hands the new one a small note that the old one left: up to 64 KiB of whatever it wrote. bach-wm will use it to write down which window sits on which workspace and how the screen is split, so after a restart everything is back where it was. Each window also gets a number that stays the same for every window manager, so the note can say "window 12 is on workspace 3". The note lives only while Bach runs.
