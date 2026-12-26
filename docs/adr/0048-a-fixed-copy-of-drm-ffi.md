# 0048: A fixed copy of drm-ffi

Status: Accepted

## Context

On the CI machine, a "Planted VM bugs" job (2026-12-18 01:03Z) saw `bach-core` abort in its `bach-scan` thread right after a plug was pulled and put back: `Vec::set_len requires that new_len <= capacity()`. The cause is in `drm-ffi` 0.9.1, which `drm` 0.14.1 and Smithay use; upstream `develop` is the same on 2026-12-18. To list the card's hardware, read an object's properties, a property's values, a blob, the planes and a few more, it asks the kernel twice: once for the count, then again for the items, in room made for that count. It then sets the vector's length to the count of the *second* answer (`map_set!`) without checking that it fits. The kernel copies only what fits but always reports the real count, so when the list grows between the two questions the vector is told it holds more than it has room for.

The review of the fix found two more holes of the same race. A count that fits the vector's room can still be more than the kernel was asked to fill: several calls ask for the first answer's count while the vector may have more room, so the extra items would be zeroes taken for data; and a blob is copied only when the room offered is exactly its size, so a blob that shrank comes back as the new, shorter length of nothing written. And two calls (an object's properties and a connector's) fill two vectors, the property numbers and their values, through one shared count that was the first vector's room: if the second vector has less room, the kernel writes past it during the call, before any check afterwards can help. In a debug build Rust's own check aborts the process; in a release build it is silent misuse of memory.

Bach hits it from the `bach-scan` thread, which lists the hardware for every connector of every look. That list includes the framebuffers this process holds, and the main thread adds one whenever it lights a screen. On real hardware an MST dock adding a connector between the two questions does the same, also inside Smithay's own calls on the main thread, and a blob number given again to a longer blob does it to a blob read.

Reported upstream as https://github.com/Smithay/drm-rs/issues/256 (2026-12-18).

Two ways were weighed. Bach could ask those questions itself with its own checked `ioctl` calls; that covers Bach's own calls only, needs Bach's first `unsafe` code, and leaves Smithay's calls open. Or Bach can build against a fixed copy of the library, which covers every caller. The fixed copy was chosen.

## Decision

- **Where:** `vendor/drm-ffi` holds `drm-ffi` 0.9.1 as published, with its licence, and the workspace's `[patch.crates-io]` makes every user of `drm-ffi` in the build (`drm`, Smithay, Bach) use it. It is a workspace member so its tests run in the quick gate; it keeps its own code style and lints, and `architecture/dependencies.toml` allows it `drm-sys` and `rustix`, as published. The `use_bindgen` feature is removed (nothing uses it, and it would bring `bindgen`, whose licence Bach does not allow).
- **The fix:**
  - `map_set!` takes, besides the answer, the count the kernel was asked to fill, and refuses an answer larger than that count or than the vector's capacity: the function returns an error ("the answer changed while it was read; ask again") and the vector's length is left alone. A shorter answer is taken, as before.
  - A blob is set with `map_set_exact!`, which also refuses an answer smaller than the room offered, since the kernel then wrote nothing.
  - Where two vectors share one count, the count offered is the smaller of their two rooms (`shared_room`).
  - Each caller in `src/mode.rs` and `src/lib.rs` keeps a copy of what it asked before the second question and hands it to `map_set!`. Every caller already treats an error from these calls as a failed question; in Bach that is a failed look, which is asked again (ADR 0018).
  - `map_reserve_inner` zeroes the vector from its length up to its whole capacity, not only up to the count it was asked for, so no length `map_set!` can set shows memory the kernel did not write.
- **Nothing else changes** in the copy. Tests in `src/utils.rs` check the rules without a device: a count past the capacity or past what was asked is refused and leaves the vector empty, also when the vector has room to spare; a shorter list is taken; a blob that grew or shrank is refused; room beyond what was asked for is zeroed; a question without a vector takes any count; and two vectors of 8 and 4 slots are offered 4.
- **When it goes:** once a released `drm-ffi` carries a fix (#256), the copy and the patch line are removed in a PR of their own, and this ADR is superseded.

## Consequences

- No call into `drm-ffi`, Bach's or Smithay's, can be made to set a length past the vector's room any more. The worst a growing list can do is one failed question.
- Bach needs no `unsafe` of its own for this.
- Updating `drm`, Smithay or `drm-ffi` now means looking at the copy: if the new release needs a newer `drm-ffi`, the copy is updated (or dropped, if the fix is in) in the same PR. `cargo update` alone will not move it.
- The race itself cannot be shown on purpose in the VM or a unit test (it needs the kernel to change between two system calls), so there is no planted bug for it; the VM test runs every look through the fixed copy.

## In plain words

Bach asks the graphics driver questions like "which screens and sockets do you have?". The library we use asks such a question twice, first "how many?" and then "give me the list", and believed the second count even when it no longer fit the room made for the first. If a screen was lit or a socket appeared in between, Bach crashed. That is what the test machine saw. We now build with our own copy of that library with a small fix: Bach remembers how much room it offered, and if the answer no longer matches it, the question fails and is simply asked again. Where one count is used for two lists, the library now offers only the room both lists have. The fix covers Smithay too. We reported the bug to the library's authors, and when their fixed version comes out we drop our copy.
