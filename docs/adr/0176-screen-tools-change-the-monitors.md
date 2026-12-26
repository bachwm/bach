# 0176: Screen tools change the monitors

Status: Accepted, partly superseded by 0654 (rule 4: the checks and the record are those of every change of a monitor)

## Context

ADR 0175 lets tools like `wlr-randr` and `kanshi` see Bach's monitors through `wlr-output-management-unstable-v1` and answers every change they ask for with `failed`. A change from such a tool is the same 15-second trial as a `bachctl output` change (ADR 0144). A tool asks for a whole arrangement at once: for every head it either disables it or enables it, optionally with a mode, a position, a transform, a scale and adaptive sync. `bachctl output` changes one setting of one monitor; the driver checks it (`refuses`), records it in `Commanded` and lays the commanded settings over the file's.

## Decision

1. **A configured head keeps what the tool set on it**: a mode the head told (or a custom mode), a position, a transform, read as a turn and a flip, a scale exactly as it came on the wire (in 256ths, so that no rounding hides a scale Bach does not offer) and adaptive sync. Each is set at most once (`already_set`); a mode of another head is `invalid_mode`, a custom mode without a width or height `invalid_custom_mode`, a transform outside the eight `invalid_transform`, a scale not above 0 or above 10 `invalid_scale`.
2. **`apply` and `test` on the serial last told hand the arrangement to the backend** as one request: every head's connector name with what the tool wished for it, or nothing for a disabled head. The server keeps at most one such request, with the serial it was asked on, until the backend takes it; a second that comes before is answered `failed`. A configuration destroyed before its answer is not answered.
3. **With `--tty`, Bach takes the request after each dispatch, before its next turn**. It first tells the tools the monitors as they are now; when that changes the heads, as a monitor replaced on the same connector in the same dispatch does, the request was asked on older screens and is answered `cancelled`. Otherwise Bach turns each head's wish into settings, keeping only what differs from what the head shows: a disabled head that is lit gets `screen off`, an enabled head that is dark gets `screen on`, then the mode, the position, the turn, the flip and the scale where they differ. A scale that is not a step of a quarter from 1 to 3, even one that equals what the head shows, adaptive sync switched on, or a head whose monitor is no longer plugged in fails the request.
4. **The driver checks every setting of every monitor first** with the checks of `bachctl output` (`Driver::command_all`); a monitor with nothing to change is not checked for a name it shares with another. One refused setting, or more monitors than `Commanded` keeps, fails the whole request and changes nothing, for `test` as for `apply`. `test` stops after those checks and answers `succeeded`. A request with nothing to change answers `succeeded` and looks at nothing. `apply` then records every setting into one trial, lays the settings over the file once, and answers `succeeded`; each change is said and written into the black box as a screen tool's.
5. **A screen tool's change is a trial like any other**: put back after 15 seconds unless `bachctl keep` keeps it, `bachctl revert` puts it back at once, and a trial already running goes on with the new settings under a fresh clock. The tool hears the new arrangement as changed heads under a new serial, as ADR 0175 rule 4 says, and hears it again when the trial is put back.
6. **What Bach cannot know is not promised**: `succeeded` means Bach took the settings, not that the display shows them; positions that do not fit together and switching off the last screen follow ADR 0086, as they do for `bachctl output`.

This replaces ADR 0175 rule 5.

## Consequences

- `wayland/heads.rs` keeps the wishes (`HeadWish`, `HeadAsk`, `ScreensAsked`) and turns them into settings (`settings_wished`); `backend/tty.rs` hands them to `Driver::command_all` (`screen_tools_ask`).
- Tests: in `wayland/screen_tools.rs`, a tool's wishes reach Bach as it set them, a setting set twice or a mode of another head is an error, only what differs becomes a setting, every transform maps back to Bach's turn and flip, a scale off the quarter steps is refused even when it rounds to the head's scale, a request waits for Bach's answer while a second one fails, and a request asked just before a monitor is replaced on its connector is cancelled. In `adapter/driver.rs`, a tool changes two monitors in one trial or, when one setting is refused, none; a request with nothing to change looks at nothing; a monitor changes beside two that share a name, which cannot; and when `Commanded` is full both `test` and `apply` fail.
- The VM test does not run a screen tool yet.

## In plain words

Screen tools like `wlr-randr` and `kanshi` can now change Bach's monitors: switch one on or off, give it another mode, move it, turn it or scale it, several monitors at once. The change works like `bachctl output`: Bach puts it back after 15 seconds unless you run `bachctl keep`. If any part of the change cannot be done, nothing changes and the tool is told it failed.
