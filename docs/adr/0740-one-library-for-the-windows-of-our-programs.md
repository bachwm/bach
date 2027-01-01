# 0740: One library for the windows of our programs

Status: Accepted. Supersedes in part 0656 (rule 1: keys are now in the same crate as the pictures of a window).

## Context

Three crates held what our programs with a window share: `bach-look` the font and the shapes, `bach-window` the pictures shared with Bach and the wait for it, `bach-keys` what a key types. The code between them, which asks for a mouse and a keyboard and keeps what they say, was written again in each program. In `bach-logout` and `bach-screenshot` it was the same 66 lines, and most of the code that hears Wayland's events was the same too.

Programs for Bach shall be able to live in repositories of their own, such as the screenshot tool. Such a program needs all three crates, and with `bach-keys` came `bach-secret` and `bach-locale`, which have nothing to do with a window. The one that was tried carried a copy of the code instead, and a copy ages by itself.

## Decision

1. **One crate, `bach-kit`, in place of the three.** Its modules are `look`, `window` and `keys`, as they were, and `hands`: the mouse and the keyboard of a program, what they are over, and the shape of the pointer. `bach-logout` and `bach-screenshot` use `hands` from the start. `bach-lock`, `bach-settings` and `bach-wm` keep their own code for that until it is moved in steps of its own.
2. **`bach-kit` uses no other crate of Bach.** `architecture/dependencies.toml` says so and `cargo xtask check-deps` checks it. Which programs use it stands there too.
3. **It stays in this repository for now.** A change of it and of the programs that use it is then one pull request. A program elsewhere takes it from a tag of Bach. It can get a repository of its own once two programs elsewhere use it and a release of Bach went by without a change that breaks them. Because of rule 2 its code can move as it is. Its `Cargo.toml` then has to name the versions and the lints that it takes from this workspace today.
4. **It has no promise to others yet.** It changes with any release. What another program can rely on is still only what `docs/interfaces.md` lists, and nothing that Bach offers needs this library.
5. **Passwords, settings files and texts stay out.** They are in `bach-secret`, `bach-file` and `bach-locale`. Buttons, switches and lists come in when two programs need the same one.
6. **Keys are in it, and letters are not kept.** ADR 0656 kept keys apart from the pictures so that the shared code never sees a password. The lock always used both crates in one process, so the border between them kept nothing from anyone. What counts is what the code does: it hands each letter to its caller, remembers none, and writes to no file and no log. Text that it puts together from several keys, such as an é, is wiped after it was handed over.
7. **The wiping comes from the crate `zeroize`.** `bach-secret` does it with `unsafe` code of its own, and `bach-kit` may not use that crate (rule 2). `zeroize` is small, needs no other crate and is made for this.

## Consequences

- A program elsewhere names one crate and gets nothing of Bach besides.
- The fonts are in `crates/bach-kit/font`.
- The order in which the language is looked for (`LC_ALL`, `LC_CTYPE`, `LANG`) stands in `bach-kit` and in `bach-locale`. These are five lines, fixed by POSIX.
- A change of `bach-kit` can touch the lock. It is reviewed as such when it touches `keys`.

## In plain words

Our programs draw their windows and listen to the mouse and the keyboard with the same code. Until now it was in three small libraries, and a part of it was copied from program to program. Now it is one library.

It knows nothing about the rest of Bach. So a program that lives in its own repository, such as a screenshot tool, can use it like ours do. Nothing looks or behaves differently.
