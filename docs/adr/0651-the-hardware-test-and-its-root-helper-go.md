# 0651: The hardware test and its root helper go

Status: Accepted

Supersedes 0016, 0031, 0033, 0034, 0035 and 0036.

## Context

`cargo xtask hw-test light-every-screen` lit every screen of a real machine for 20 seconds and said `passed` or `failed`. It gave Bach a login session of its own, held the machine through a record on disk, and had a program with root rights put the console back when Bach hung.

It has two forms. The unattended one should have run every night on the CI machine's real screen. That was never set up, and its workflow is switched off. The one by hand ran once, on a laptop. Every later run on that machine started `bach --tty` directly, or `scripts/hotplug.sh`.

That is about 8,000 lines of Rust and shell with their tests, and two long pages of steps for a person. Its own tests failed in CI twice for a reason that nobody found.

## Decision

1. **The command, the helper `bach-hw-helper`, the scripts and the workflow for the CI machine, their tests and their pages go.**
2. **Runs on real hardware are started by a person,** from a text console: `scripts/hotplug.sh`, which gives a verdict, `scripts/hands-on.sh --tty`, or `bach --tty --for SECONDS`, which ends by itself.
3. **No workflow takes over a real screen or runs on the CI machine itself instead of in its containers, and the CI machine holds no token that can write to GitHub.** This part of ADR 0036 stands.

## Considered

- **Keeping the form by hand.** It needs the record, the helper and the cleanup as well, which are nearly all of the code.
- **Keeping the code unused.** It is compiled, linted and tested in each run of CI, and read by whoever changes `xtask`.

## Consequences

- When Bach hangs in a run by hand, nothing puts the console back. Ctrl+Alt+F-keys, ssh from another machine or a restart do.
- Bach has no program any more that acts as root through `sudo`.
- A machine that was set up for the test still has the helper and its line for `sudo`. They are removed by hand, once.
- When a nightly test on real hardware is wanted, it is built anew and smaller.

## In plain words

There was a command that tested Bach on real screens. It was made to run every night on the CI machine, but that never started, and by hand it ran once. To be safe it needed a helper program with administrator rights and thousands of lines around it. All of it goes. Testing on a real machine stays possible, with the script for plugging and unplugging or with Bach itself.
