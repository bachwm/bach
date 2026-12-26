# 0375: A corrected copy of the Rust crate libseat

Status: Accepted

## Context

The seat (`seatd` or logind) tells Bach through the C library `libseat` when another console takes the display and when the display is Bach's again. Bach believes only the seat (ADR 0023, 0026). Smithay talks to that library through the Rust crate `libseat`.

On 2026-12-23 the VM test failed three times with every screen dark and nothing reported: twice no screen was lit within 8 seconds (after an announced sleep, and after `bachctl screens on` that followed a console switch), once none was lit in the rest of the run after a sleep that nobody announced. Bach went on running, counted no display error, and had no screen of its own. In the third run it also left the screen lit when it ended, which it does only when it thinks that the display belongs to someone else. The kernel switches the console away and back around every sleep, so all three came right after such a switch.

The C library 0.8.0, which Ubuntu 24.04 ships and the CI runners use, has a fault that does exactly this. When the seat's word arrives together with the answer to a request of the program, the library reads both, hands out the answer and leaves the word in its own buffer. Nothing wakes the program, because the connection holds nothing more to read. The word is found only when the program calls the library again. Bach makes such requests at the worst moment: at the pause it lets go of each keyboard and mouse, and the display can come back meanwhile. While it waits for the display it asks nothing more, so it waits for good. Version 0.9.1 repaired it (commit `30353e4`).

The fault was reproduced with that library and a small stand-in seat. The logs of the three runs do not hold the seat's own words, so that it was the cause there is concluded from their signs, not seen.

## Decision

- **The fix:** after each request that the crate makes once the seat is open, it calls the library's own `libseat_dispatch` with a wait of 0. That looks into the buffer and the connection, never waits, and hands each word it finds to the program in the usual way. Smithay puts it into its channel, which wakes Bach's loop. Opening and closing a device are the requests whose answer 0.8.0 waits for; 0.9.0, which still has the fault, waits also after a console switch and after the word that Bach has let go, so those two look as well. The answer of the request is kept as it was, and an error of the look is left for the next request to report.
- **Where:** `vendor/libseat` holds the crate `libseat` 0.2.4 as published, and the workspace's `[patch.crates-io]` makes Smithay use it. Its example and that example's dependency are left out. It is not a member of the workspace, like `vendor/wayland-backend` (ADR 0121). It is published under the MIT licence, which its `Cargo.toml` names; neither the crate nor its repository holds the text.
- **When it goes:** once every distribution that Bach supports has the C library 0.9.1 or newer.

Not chosen:

- **Demanding a newer C library.** Ubuntu 24.04 and Debian 12 have older ones, and Bach should run there.
- **Asking the seat something harmless when the kernel and the seat disagree for a second.** This was built first. Such a request waits for its answer on the main loop, for as long as the seat takes, and the screens would come back a second late.
- **A session of Bach's own in place of Smithay's.** It would need `unsafe` code in Bach and one more dependency.

## Consequences

- What the seat says together with an answer is heard at once, with old and new versions of the C library.
- Bach's own code does not change, and the main loop waits for nothing new.
- `crates/bach-core/tests/seat.rs` runs Smithay's session with the installed C library against a stand-in seat that says "the display is taken" together with the answer to a closed device or a console switch, and "it is yours again" together with the answer to a refused device or a pause. It first finds out whether the C library waits for the answer to a console switch, since 0.9.0 brought answers that 0.8.0 does not know. With the published crate it fails with 0.8.0 and with 0.9.0; with the copy it passes with 0.8.0, 0.9.0 and 0.9.3.
- Updating Smithay now means looking at the copy: if it needs a newer `libseat` crate, the copy is updated in the same PR.
- The VM test cannot bring the two messages together on purpose, so there is no planted VM bug.

## In plain words

When you switch to another text console and back, or the computer sleeps, a helper program tells Bach "the display is yours again". On Ubuntu 24.04 the library between the two sometimes receives that message together with another answer and forgets to pass it on. Bach then waited for ever, with all screens dark.

We now build with our own copy of the small piece of code that calls that library. After each question it asks, it also looks whether a message was left lying there, and passes it on. The look takes no time.
