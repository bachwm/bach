# 0108: Bach checks its output model while it runs, and starts it over when it finds a fault

Status: Accepted

## Context

ADR 0013 rule 3 decided what happens when Bach finds that its own picture of the screens contradicts itself: tests and debug builds stop, and a release build records the fault and resets the owner of the broken state through ADR 0008's reset, because keeping the session outranks a model whose picture is wrong. It was planned for M2 and never built. Until now the rules of the output model were checked only by the test rig (`crates/bach-test/src/rig.rs`), after every step of every test. The running program checked nothing: a bug that leaves two outputs holding one CRTC would have gone on to light screens from that state.

Such a fault is a bug in Bach, not a failure of the hardware. This ADR builds the check and the recovery for the output model, the one state that decides what is lit.

## Decision

1. **What is checked.** `Model::broken` in `crates/bach-model` looks at the model alone and names the first rule it finds broken:
   - no two live outputs on one connector, and no CRTC held by two outputs, whatever they are doing;
   - each output's state fits what it holds: a new one holds nothing, one being lit holds nothing and is the one in flight, an active one holds a lit CRTC, a recovering one holds a CRTC whose state is unknown, one on its way out still holds something or is in flight;
   - behind a closed gate (paused, asleep) or before the reset is confirmed nothing counts as lit or recovering and nothing is in flight; behind the gate nothing is asked of the display at all;
   - a change in flight belongs to an output that exists.

   These are the rules the model's own steps keep whatever it is told. Rules that depend on what the hardware answers (what is really lit, two connectors that report one monitor) stay in the test rig and are not checked while Bach runs: a check that the outside world can trip would restart the screens for something that is not Bach's fault.
2. **When.** After every event the driver gives the model, and after the model decided what to do in a turn, before any of it is carried out. The check walks the handful of outputs and allocates nothing while it finds nothing.
3. **A release build starts the model over.** It records what it found in the black box (kind `broken`), says on the console that the screens go dark for a moment, drops what the model had just decided, and tells the model `Event::Broken`. The model then does what it does for a replaced card: it forgets what was in flight and every output, and owes the display a reset. Nothing is lit before that reset is confirmed and a fresh look at the monitors is in, and the numbers of commands and scans go on counting, so an answer from before the fault fits nothing.
   - ADR 0013 rule 3 says the broken owner's CRTCs stay held "as unknown". Here the outputs are forgotten instead: they are the state that is wrong, and keeping them could keep the fault. What that wording was to guarantee still holds, since the reset switches every CRTC off before anything is lit again.
   - The owner is the output model of the card, which is the whole card. Bach drives one card today; with several, each has its own model and only the faulty one starts over.
   - Apps stay connected. Places, names and the remembered arrangements hang on the monitors, not on the model's outputs, so every screen comes back where it was.
4. **A debug build stops.** It stops cleanly, gives the console back, and ends with a failure that says what it found. A clean stop and not a panic: the lead-up is in the black box either way, and the machine stays usable. In the model's tests the rig counts a finding as a problem at every step.
5. **Bounded.** A fault found again within one rescan interval of the last new start waits before its reset: 100 ms, doubling, and after the quick retries once per rescan interval, the pace of ADR 0008 rule 7. A fault found long after the last new start is mended at once again. A fault found while a reset is already owed neither puts that reset off nor hastens it. Until that reset is due the model asks nothing of the card: no reset and no fresh look at the monitors either. Otherwise a fault that every look at the monitors brings back would have Bach look, find the fault and write it down again as fast as the card answers, all through the wait.
6. **Visible.** `bachctl status` gets a line saying how often Bach started over and what it found last (ADR 0013 rule 6). The line is there only after the first time.

## Consequences

- Tests. Model: each rule is broken on purpose in a unit test and found; the rig runs the check after every step of the scenarios and of the random runs, where it must find nothing, so a check that cries wolf fails the tests; `Event::Broken` is one of the random steps. Scenarios: every output is forgotten and the reset comes before any lighting; an answer to a change from before the fault changes nothing; repeated faults wait longer each time, up to once per rescan interval; a fault long after the last one is mended at once; a fault while the reset is owed does not delay it, and one during the wait neither hastens the reset nor delays it; nothing is asked of the card before the wait is over; a fault while switched away waits for the way back. Driver, with a finding planted through its check: every screen is lit again after one reset, the black box and the status say so; a look asked for before the fault changes nothing; a fault that every look brings back is looked for again only when each wait is over; what the model decided in the turn of the finding is not carried out; a debug build stops, does nothing more and says what it found.
- The VM test runs a debug build, so it can only show the stop: a planted VM bug makes the check find a fault where there is none, and Bach must end with a failure. The release path is shown by the driver's tests, not in a VM.
- The model keeps three more numbers (how many faults in a row, since when it runs whole, from when it may look at the monitors again). Its events gain `Broken`.
- Not checked yet: the driver's own bookkeeping (places, the desktop), the frames owed per CRTC, and the Wayland side. Each can get its own check with the same policy when it has rules worth checking at run time.
- ADR 0013's consequences named this check for M2; it arrives in M4.

## In plain words

Bach keeps a small table of the screens: which monitor is on which socket, which part of the graphics card drives it, whether it is lit. If a bug in Bach ever made that table contradict itself, for example two monitors written down as driven by the same part of the card, Bach would until now have carried on from the wrong table.

Now Bach looks the table over after every step. If it finds a contradiction, it writes down what it found, throws the table away, switches all screens off and builds the table again from what is really plugged in. That takes a moment in which the screens are dark; the apps keep running and every monitor gets its old place back. If the same thing happens again right away, Bach waits a little longer each time before it starts over, so the screens never flash in a fast loop. `bachctl status` says how often this happened and what was found.

A build made for development does something else: it stops with a message, so that we notice the bug and fix it.
