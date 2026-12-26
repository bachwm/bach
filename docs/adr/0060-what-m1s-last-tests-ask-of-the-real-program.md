# 0060: What M1's last tests ask of the real program

Status: Accepted

## Context

Three tests of the roadmap's M1 list had no test of the real program behind them.

- T1.02, start without monitors: the process remains healthy. The model has a test for it. The real program was never started with nothing to show.
- T1.04, GPU initialization fails: a controlled failure and a diagnostic. Since ADR 0041 a missing graphics card is no failure: Bach waits for one. So the list's sentence needs a reading that fits Bach as it is.
- T1.06, terminate normally: owned resources released. Nothing looked at the machine after Bach had ended.

The roadmap's exit criteria for M1 also name "measurable resource ownership". So "released" has to be something a test can read from the kernel, not a belief.

## Decision

- **T1.04 is read as two cases.**
  - *Bach cannot start at all.* The one thing Bach cannot go on without is its seat, the service that hands it the screens and the keyboard. Where no seat answers, Bach must end by itself with exit code 1 and a line that says so. It must not hang, crash or claim success.
  - *Bach can start, but there is no graphics card.* That is not a failure (ADR 0041). Bach must say that it waits for one, keep running, and take the card when it comes.
- **T1.02 is tested at the start of the real program, behind the missing card.** The VM test starts Bach with no card and nothing plugged in. Then the card appears with no screen: Bach must take it, light nothing and keep running. Then one screen is plugged in and must be lit. The run ends by a stop signal and must report no stalled screen and no display error.
- **T1.06: after Bach has ended, the test reads four things, and all four must be as if Bach had never run.**
  - No screen is lit, by the kernel's own state.
  - No program holds the graphics card, by the kernel's list of its clients.
  - The console is back in text mode.
  - Bach's Wayland socket and its lock file are gone from the runtime folder.
  The test allows five seconds for this. It reads them after every Bach that the VM test starts, in both VMs, whatever ended that Bach: a stop signal, the hang-up signal, the time limit, or the failed start.
- **The two Bachs that sleep get three of the four readings.** Before a VM sleeps, its root folder moves into memory (ADR 0021), and only a handful of programs move with it. The console's mode is read by a line of Python, which does not. So after the two sleep sessions the test reads the lit screens, the holders of the card and the Wayland socket, and not the console. The console is read after every Bach before that.
- **The start with nothing waits until Bach has looked for a card.** Bach opens its Wayland socket right after its first look for a card. The test waits for that socket before it lets the card appear. Otherwise a slow start could find the card already there, say nothing about waiting, and fail the test without a fault.
- **The test also checks its own probe.** While the first Bach draws, the console must be in graphics mode. A probe that always answered "text" would otherwise pass forever.
- **Four planted bugs keep these checks honest** (ADR 0024): Bach gives up without a card; Bach waits but does not say so; a failed start claims success; the Wayland socket stays behind.

## Consequences

- Three of the four things read after the end cannot be broken by a planted bug in Bach today. When a process ends, the kernel and seatd give back the screens, the card and the console by themselves. They are checked anyway, for the one way they can break: a program that Bach started and that inherited the card's descriptor would keep the card and the screens after Bach is gone. Bach starts no program now (ADR 0032). When it does (M5 on), this check is what notices a leaked descriptor.
- The console's mode after a sleep stays unread. Moving Python and its library into memory for one reading that seatd, not Bach, is responsible for was judged not worth it.
- "Released" is measured in the VM only. On real hardware the same four readings need root (the kernel's client list) and belong to the hardware test's verdict, which reads nothing as root (ADR 0035). That is left for the hardware scenarios of M2.
- A seat that goes away while Bach runs is not covered here. It is a different case from a seat that never answers.
- The first VM gets one more Bach session and one refused start, about ten seconds with KVM. Each sleep session waits a moment longer at its end.
- The roadmap's M1 test table gets a column that names the test behind each line, as M2's has.

## In plain words

M1's list had three lines that only the model's tests covered, or nothing. Now the real program is tested for them in the VM.

"The graphics card cannot be set up" became two cases, because Bach no longer treats a missing card as fatal. Without a seat, the service that hands out screens and keyboard, Bach cannot work at all: it must say so and end with a failure. Without a card it must say that it waits, keep running, and use the card when it appears. The test then adds a card with no screen, then a screen.

"Resources released" became four readings after Bach has ended: no screen lit, nobody holds the card, the console is a text console again, and the socket for apps is gone. Example: if Bach one day starts a helper program and that helper keeps the card open by accident, the screens stay lit after Bach ends, and this test says so.
