# 0540: GPL 3 for the programs, MIT for the interfaces

Status: Accepted, partly superseded by 0706 (rule 5: contributions are open and need no agreement)

## Context

Bach had no licence, so nobody but its author could use, change or pass on its code. RFC 0056 left the choice open. Every tool of Bach has to be replaceable by someone else's program, and a maker of laptops may want to ship Bach.

The choice is GPL 3 or later for the programs, MIT for what other programs build on, and a rule for contributions that lets the project's owner give separate licences.

## Options considered

- **MIT for everything,** as sway does. The most people could use the code, but a company could ship a changed Bach and keep the changes to itself. Rejected.
- **GPL for everything, the interfaces too.** Whoever copies the protocol file or an example into a program of their own would have to ask whether that program must be GPL as well. That works against RFC 0056. Rejected.
- **GPL for the programs, MIT for the interfaces.** Chosen.

## Decision

1. **Bach is under the GNU General Public License, version 3 or any later version,** unless this list says otherwise. The text is in `LICENSE`. The workspace's `Cargo.toml` names it, and every crate takes it from there. A test, `xtask/tests/licences.rs`, fails when a crate does not.
2. **What other programs build on is under the MIT licence:** `bach-wm-v1.xml`, `docs/interfaces.md`, `contracts.md` of RFC 0055 and the folder `examples` at the top of the repository. The text is in `LICENSE-MIT`. River's notice stays in the protocol file, with a copyright line for the changes below it. The examples inside the crates and the test programs in `xtask` are GPL.
3. **What comes from others keeps its licence.** `README.md` lists it. `vendor/libseat` gets the standard MIT text, because its crate names that licence but brings no text (ADR 0375); this is the one file there that is not from the crate. The patches for `xwayland-satellite` are under its Mozilla Public License 2.0.
4. **The logos in `share/bach/icons` are not covered by Bach's licence.** The page there said that all are in the public domain. That was wrong: Simple Icons names a licence of its own for 44 of them, and the page now lists these.
5. **`CONTRIBUTING.md` is a draft.** It says that a contributor lets the project's owner license the contribution under other terms too. No contribution from outside is taken before a lawyer has seen it.
6. **`deny.toml` stays as it is.** `private.ignore` leaves out Bach's own crates, which are never published to crates.io, so the GPL does not have to be on the list of allowed licences. A dependency under the GPL is therefore still refused. The three copies in `vendor` are not marked as private and are still checked. The licences on the list can all be used in a GPL 3 program.

## Consequences

- Whoever passes on Bach, changed or not, must pass on its source under the same licence. Programs that talk to Bach over a socket or Wayland can have any licence.
- The project's owner can give a separate licence for their own code. For code from others they need an agreement, which is what the draft rule is for.
- A package has to bring the licences of the libraries built into the programs, and of the font. That is work for the first package.
- Before Bach is given to others, some logos have to be settled: `vue`, whose licence forbids commercial use, `fedora` and `webpack`, which have terms of their own, and the eleven that Simple Icons no longer has (ADR 0438).
- Much of Bach was written with an AI. How far copyright covers such code is not settled, and that could weaken any licence.
- Nothing is published by this. The repository stays private while self-hosted runners are attached.
- Nobody with legal training has looked at any of this.

## In plain words

Anyone who gets Bach may use, change and sell it, but whoever passes it on must pass on the source too, with their changes. The pages and files that describe how to talk to Bach are free for any use, so a program that replaces one of Bach's tools can have any licence. Things we took from others keep the licence they came with.
