# 0171: Copy and paste

Status: Accepted; since 0255 apps can drag things, instead of rule 4; since 0376 programs outside a sandbox can also use the clipboard without the keyboard, through protocols of their own, beside rule 1

## Context

M6 step 6 asks for copy, paste and drag-and-drop, with one rule from the plan: only the app you are working in may set or read the clipboard, so that an app in the background cannot snoop it. Wayland has two clipboards: the ordinary one (`wl_data_device_manager`, Ctrl+C and Ctrl+V) and the primary selection (`zwp_primary_selection_device_manager_v1`), where selecting text copies it and a middle click pastes it. Smithay carries both out: a copy names the kinds of data it has (`text/plain`, `image/png`), and the app that pastes is handed a pipe to the app that copied, so the data never passes through Bach.

Smithay already refuses a copy from an app whose surface does not have the keyboard, and offers what was copied only to the app with the keyboard, when it gets it. Two things are Bach's to add: telling Smithay which app has the keyboard, and the allowance (ADR 0120), since an app could name kinds of data without end and each name is kept by Bach.

## Decision

1. **Only the app with the keyboard sets or reads a clipboard.** Each time the keyboard goes to another surface (ADR 0160 rule 8, ADR 0165), both clipboards are offered to that surface's app, and only to it. A copy from any other app is ignored. This holds for both clipboards. An app that asks for a clipboard device while it has the keyboard is offered the clipboard on that device at once, as it would have been when it got the keyboard; an app without the keyboard is offered nothing. Smithay offers the clipboard only to all of an app's devices at once (its way to offer to one device is not public), so a device the app already had hears the same clipboard again; that is an ordinary new selection to the app, and the late device costs one of the app's devices (rule 3). An offer the app with the keyboard was given stays readable after the keyboard moves on, as in wlroots-based desktops: the app can still read what it was shown while it had the keyboard, but it is not offered anything copied after that.
2. **A copy names at most 64 kinds of data, each in at most 256 bytes.** An app that names more in one copy, or a longer name, is let go and told why, as for any allowance. Real names, like `text/plain;charset=utf-8`, are far shorter.
3. **Each clipboard device and each copy counts as one of the app's devices,** and each clipboard manager as a door (ADR 0120, 0162).
4. **Drag-and-drop is refused for now:** a drag an app starts is cancelled at once, as Smithay does by default. It needs Bach to draw the dragged icon under the pointer and to keep the pointer for the drag; it follows as its own step.
5. **An app keeps at most 4,096 offers and other objects that Bach made for it.** Each time an app gets the keyboard, and each time a new copy is made while it has it, Smithay gives it one offer object for each clipboard device it holds, and each offer keeps the copy it offers, with its names, until the app destroys it. Smithay makes them without asking Bach's code, so the limit is a fourth fix in Bach's copy of `wayland-backend` (ADR 0121): an app that keeps more than 4,096 objects that the server made is disconnected with `no_memory`. Apps destroy offers they are done with, so an ordinary app never comes near it. With 64 names of 256 bytes, one app can still make Bach keep about 64 MB this way before it is let go.

## Consequences

- `crates/bach-core/src/wayland/clip.rs` holds both clipboards, counts what each copy names, and tells Smithay about each change of the keyboard (`SeatHandler::focus_changed`). `held.rs` gains the reason `Kinds`, and its word for a device now names copies too.
- The registry now offers `wl_data_device_manager` and `zwp_primary_selection_device_manager_v1`.
- Tests in `crates/bach-core/src/wayland/clipboard.rs` with real apps: a copy offered to the next app that takes the keyboard, a copy from an app without the keyboard ignored, a clipboard device asked for late offered the clipboard only to the app with the keyboard (for both clipboards), and an app let go for naming too many kinds of data, for a name that is too long, and for keeping one offer more than 4,096, after a destroyed offer freed its place for another.
- `vendor/wayland-backend` gains fix 4 (ADR 0121).

## In plain words

Copy and paste now work between apps, both with Ctrl+C and Ctrl+V and by selecting text and pasting it with the middle mouse button. Only the app you are typing in can put something on the clipboard or see what is on it, so an app in the background cannot read what you copied. Dragging things between apps comes later.
