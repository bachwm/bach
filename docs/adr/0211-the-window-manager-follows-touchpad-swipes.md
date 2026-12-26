# 0211: The window manager follows touchpad swipes

Status: Accepted, partly superseded by 0317 (a swipe is also told right before a key or button binding, and with its steps) and 0531 (a swipe that nobody bound reaches the app under the pointer)

## Context

M7 step 8 gives the window manager the "swipes" part of ADR 0190. bach-wm wants a three-finger swipe between workspaces that follows the fingers (`docs/bach-wm-roadmap.md`, W4). A touchpad's driver, libinput, recognises three or four fingers moving together as a swipe: it reports a start with the number of fingers, each step of the movement, and an end, cancelled when a finger was lifted early or added. Two fingers are scrolling, not a swipe. Bach did not use these reports at all, and it offers apps no touchpad gestures yet (`pointer-gestures`, for pinch zoom in a browser).

River has no swipes. Like every other thing the window manager hears, a swipe must come at the start of a manage round, never during an open one (ADR 0192, 0203).

## Decision

1. **The window manager binds a swipe by its fingers** with `get_swipe_binding` on `bach_wm_seat_v1`, which gives a `bach_wm_swipe_binding_v1`, for 3 or 4 fingers and at most one binding for each. Other fingers or a second binding for as many is `invalid_swipe`, and the window manager is let go (ADR 0193).
2. **A binding is disabled until enabled.** `enable` and `disable` are manage wishes and take effect when the manage round ends, like key and button bindings (ADR 0196, 0197).
3. **A swipe of an enabled binding's fingers goes only to the window manager**: `began`, then `moved` with the whole distance since the start, in the units the pointer moves in, and `ended`, with 1 when cancelled. Each is told at the start of the next manage round, before `manage_start`, once however often it changed, and Bach starts a manage round when there is news. Input does not wait for it.
4. **One swipe runs at a time, and it belongs to the touchpad that began it.** Another touchpad's swipe neither starts, moves nor ends it. A swipe whose fingers have no enabled binding reaches nobody, because Bach offers apps no gestures yet. A binding disabled during its swipe still hears that swipe to its end; a binding destroyed during it takes the swipe with it, and nothing more is told. A swipe may begin while the end of the last one still waits to be told; at most 4 ended swipes wait, and the next round tells each in the order they came, before the one that runs.
5. **No swipe starts while the session is locked or a drag of the window manager runs.** A lock, a console switch and the unplugging of its touchpad end the swipe that runs, told as cancelled, since libinput's own end may then never reach Bach.
6. **When the window manager goes, its bindings and its swipe go.** Safe mode has no swipes.
7. **Only with `--tty`**, where Bach reads the touchpads itself; the nested window gets no gestures from its host. A swipe counts as use of the seat, like a pointer movement (ADR 0169).

## Consequences

- `bach-model`: `swipes.rs` (`Swipes`: the bindings, the one swipe that runs with its touchpad, its distance in steps of 1/256, the at most 4 ended swipes not yet told, and what is told), `Why::Swipe`. Planted bugs check each rule.
- `bach-core`: `protocol/bach-wm-v1.xml` (`get_swipe_binding`, `bach_wm_swipe_binding_v1`, the error `invalid_swipe`), `wayland/wm/swipes.rs`, the swipe reports of libinput in `backend/tty.rs`, and the lock in `wayland/lock.rs`. Wire tests in `wayland/wm_swipes.rs` and `wayland/locking.rs`, which hand Bach swipes as libinput would.
- The VM test makes no swipes: its devices have no touchpad. A swipe on the laptop's touchpad belongs in the hands-on guide once bach-wm uses it.
- Gestures for apps (`pointer-gestures`), pinches and holds stay for later; a bound swipe would still go to the window manager first.

## In plain words

The window manager can now follow a three- or four-finger swipe on the touchpad, so that workspaces can slide with the fingers. It says which swipes it wants, and those go only to it. Bach tells it how far the fingers have moved, once per round. A lock stops a swipe that is running.
