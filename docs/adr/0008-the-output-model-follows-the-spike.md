# 0008: The output model follows the pure model spike

Status: Accepted

## Context

ADRs 0002 and 0003 say the output lifecycle is a pure model behind a backend seam, driven by one coalesced reconcile pass per loop turn. Before M1 builds that model for real, a throwaway spike checked whether the shape holds up. The spike lives on the branch `spike/pure-model` (commit 17ce324) and is never merged.

The spike has three parts:

- A pure model in `bach-model`, about 750 lines with no dependencies. Events go in: a hotplug notice, a scan result, a command's completion, a display reset's completion, session paused, session resumed, about to sleep, woke from sleep. Commands come out: scan the hardware, reset the display, light a monitor on a CRTC in a given mode, switch a CRTC off. A CRTC is the part of the GPU that drives one screen, and there are fewer of them than connectors.
- A fake backend in `bach-test`. It carries out commands the way the kernel would, and it misbehaves on demand. It drops, repeats, reorders and replays notices. It fails commands. It can keep a command pending in the kernel, and while one is pending it refuses other commands on the same CRTC or connector as busy. After a VT switch it hands back the screens lit the way another session left them. It can also sleep, with or without announcing it first: while it sleeps, plugging and unplugging send no notices, and on wake the driver keeps only the screens that still fit what is plugged in.
- A rig that runs the model against the fake one loop turn at a time and checks the invariants after every turn. Seventeen scenario tests and one random test use it.

What was checked:

- 1,000 random runs of up to 200 steps each, about 100,000 steps in total, which is what T2.10 asks for. The hardware had 1 to 3 CRTCs and 1 to 4 connectors, and the runs took 9 seconds. Along the way they met about 2,700 VT switches, counting the one at the end of each run, 3,800 wake-ups from sleep, 1,900 sleeps announced beforehand, 3,700 requests to hold a command pending in the kernel, 240 commands that timed out and 10,000 stale events. At the end of every run the rig lets things settle, switches VT once more, and checks that as many screens are lit as the hardware allows. On the final version no run breaks an invariant. While sleep was being added, the runs found a real bug in the model within seconds: a wake-up during a VT switch resumed the session while another program owned the screens. Earlier they found one bug in the fake itself.
- To check that the tests have teeth, 30 bugs were planted in the model one at a time. They are listed at the end of this ADR, and `spike/plant-bugs.py` on the spike branch plants them. The random test catches 29 of them, each time with the failing run cut down to a short sequence of steps. The 30th, a confirmed switch-off that wipes an output's failure count, makes retries come too often rather than breaking a safety rule, and only a scenario catches it.
- Random runs catch a bug only if they happen to build the situation for it. A missing connector-ownership rule was caught in only 2 of 5 runs until the runs could swap the monitor on a connector in one step; now it is caught every time. An early version of the checks missed retrying a failed command without waiting, and a check for it was added. A later pass often missed an ignored change of preferred mode, because a VT switch or a wake-up later in the run usually relit the screen at the right mode anyway. That step is now three times as common, and the runs catch it. proptest saves a failing run and replays it first the next time, so the planting script deletes those saved runs before each bug: one bug's failing run must not help catch the next.
- A review of the first version found four gaps. Screens took CRTCs greedily. A VT switch trusted the display to be clean. A timed-out command was assumed finished. And a screen that never answered was retried at once, forever, holding up the other screens. The spike was extended for all four (rules 3, 4, 6 and 7 below).
- Its second review found two more, both in rule 6. Hearing only about the wake-up is too late, because answers from before the sleep can arrive before that notice. And after a reset the model could light screens from its old picture of what is plugged in. The spike now has a sleep gate and waits for a fresh scan. The numbers above are from that version.
- The scenarios are model-level counterparts of T1.03 (after startup and after a VT switch), T2.01, T2.03, T2.04, T2.06 to T2.09, and of the test ADR 0003 requires: with zero outputs, a lost connect notice is repaired by the next periodic rescan. They check what the model publishes and what the fake hardware drives. The acceptance checks themselves stay with M1 and M2: that the session survives, that rendering resumes, and that buffers are retired safely. The scenarios also cover a mode set that stays pending in the kernel, a display reset that fails, a switch-off that keeps failing, a screen that never answers next to a healthy one, waking up after the dock was unplugged during sleep, an answer from before the sleep that arrives before the wake-up, and a wake-up whose scan is lost while the reset succeeds.

What was not checked: real hardware, more than one GPU, connectors that come and go (DisplayPort MST hubs), GPU loss, buffers, apps and performance.

## Decision

The real model in M1 and M2 keeps the spike's shape:

1. **Three pictures.** The model keeps what the last scan saw, what it wants, and what the hardware has confirmed. For now, what it wants is every connected monitor at its preferred mode, side by side. An event only means "look again". One reconcile pass per loop turn closes the gap.
2. **One change at a time.** At most one hardware change and one scan are outstanding. A display reset counts as a change. This is ADR 0003's rule that reconfigurations never overlap, and it removes whole classes of races.
3. **Every resource has one holder, and CRTCs are matched, not grabbed.** A CRTC is held by at most one output instance. A connector is too: a new monitor on a connector waits until the old monitor's CRTC is switched off. Monitors that hold nothing get CRTCs through a maximum matching, as in ADR 0007, so after startup or a VT switch as many screens light as the hardware allows. The matching leaves out every CRTC that is held, including by a monitor being retired, so a monitor that cannot be switched off holds up only its own connector. A working screen is never moved to make room for another.
4. **An output holds nothing, a lit CRTC, or an unknown one, and only a confirmed switch-off releases a CRTC.** A command that never answers leaves its CRTC unknown, because the commit may still be pending in the kernel. The model then switches that CRTC off, and it treats the CRTC as free only once that switch-off is confirmed. This puts three rules on the adapter in `bach-core`:
   - It ties each kernel commit to the command that caused it, and reports a kernel event only under that command's id, never under a newer one.
   - It reports a command done only once the kernel has finished it. It never queues a commit on a CRTC or connector while an earlier one there is still pending. Instead it reports the new command as failed (the kernel's "busy"), so the model keeps holding the CRTC and retries later.
   - If it cannot tell whether an earlier commit has finished, it reports failure, never success.

   M2 applies the same rule to buffers: a timeout alone never proves the GPU is done with one.
5. **Stale is decided by identity, not by time.** Every command and every answer carries the command's id, and every output command also carries the output instance. An answer that is not for the command in flight changes nothing at all. The rig checks this by comparing the whole model before and after such an answer. ADR 0007 learned the same lesson on the CI machine, where kernel timestamps could not be trusted.
6. **Getting the seat back, or waking up, gives neither a clean display nor a current picture.** At startup, after every VT switch and after every wake from system sleep, the model throws away its picture of the hardware and sends a scan and a reset command. In the adapter the reset is ADR 0007's resume: switch every connector off and read the queued completions. The model lights and publishes nothing until two answers are in, in whichever order they arrive: the confirmed reset, and a scan sent after the startup, the resume or the wake-up, that is, after the gate below opened. The scan goes out at once and does not wait for the reset. An answer to a scan sent before the gate opened is ignored. A failed reset is retried with backoff, and the screens stay dark and unpublished meanwhile. Only a confirmed reset clears what the model holds.
   - **The gate.** A VT switch away or a coming sleep closes a gate. While it is closed the model sends nothing and publishes nothing, and it forgets what it had in flight, so any answer that arrives later changes nothing. It keeps what it holds, because a CRTC that was lit may still be lit. The gate opens only when the machine is awake and the session has the seat, so a wake-up during a VT switch away changes nothing: the resume does the reset.
   - **Sleep closes the gate before the machine sleeps.** Before it does any display work, the adapter subscribes to logind and takes a delay inhibitor for sleep. When logind announces the sleep (`PrepareForSleep(true)`), the adapter tells the model, then releases the inhibitor so the machine can sleep. A released inhibitor does not cover the next sleep, so the adapter takes a new one after every wake-up. The gate opens again on logind's wake-up notice (`PrepareForSleep(false)`).
   - **The inhibitor narrows the window but does not close it.** logind delays sleep only for a bounded time. If the inhibitor cannot be taken, the delay runs out, or the first notice is missed, the adapter logs a diagnostic and the wake-up notice alone still closes the gate, rescans and resets. An answer from before the sleep that arrives ahead of the wake-up notice can then still be taken.
   - Sleep needs all this because monitors can change while the machine sleeps with no notice at all, and on wake the driver restores the old setup whether or not it still fits.
7. **Retries are bounded, and one stuck screen does not hold up the others.** A command that fails or times out counts as a failure. After a failure an output, or the reset, waits 100 ms, doubling each time up to the rescan interval. After 4 quick retries it retries once per rescan interval. Only a lit screen clears an output's count, so a screen that never answers keeps backing off instead of starting over after each switch-off. While one output waits, the others go ahead. A confirmed reset starts every count again. This isolation holds only after a reset has succeeded: the reset covers every screen, so while it keeps failing, every screen stays dark.
8. **The model tells the loop when to wake.** `wake_at` gives the next deadline: a rescan, a timeout or a retry. The adapter sets one timer for it. The rig advances its clock with the same call, so a wrong deadline shows up as a run that never settles.
9. **The fake misbehaves only the way hardware does.** The kernel carries out commands in the order they are sent, though a commit can stay pending. Only the notices about them can be lost, repeated, late or out of order. Pause and resume keep their order between them, but can cross hardware notices. The fake reports ground truth, such as a CRTC or connector used twice, or touched by another output while a command on it is pending. It never decides what the model should do, so it does not copy production logic. To check that as many screens are lit as possible, the rig tries every assignment by brute force instead of reusing the model's matching.
10. **proptest** becomes a test-only dependency of `bach-test` when M1 brings in the real model. It generates the random runs and cuts a failure down to the shortest sequence that still fails.

## Consequences

- M1 rebuilds the model from this shape in small reviewed PRs instead of merging the spike. The adapter in `bach-core` then maps scan, reset, light and switch off onto DRM (connector and CRTC reads, atomic commits) under rule 4's contract, and turns the results into events.
- M1's tests must include a command that stays pending in the kernel, not only one whose notice is lost, a display reset that fails, a screen that never answers next to a healthy one, an answer from before a sleep, and a lost scan after a wake-up. The adapter's tests must sleep twice in a row, so an inhibitor taken only once fails them.
- The spike found open questions for M1 to M3:
  - **Apps would see screens blink on a VT switch or a wake-up.** The published outputs drop and come back one by one after the reset. The layer that apps see (the session layer in roadmap section 3.1) has to ride through that.
  - **A quick replug can go unseen.** If a monitor is unplugged and plugged back between two scans, the model never sees it gone and keeps the old instance. Real hardware may need a fresh mode set then. M2 has to find a hardware signal for it, such as the connector's link-status property.
  - **Lighting several monitors takes several round trips**, because changes go one at a time. That is fine for now. M3's transactional configuration can batch them into one atomic commit.
  - **A reset that never succeeds keeps every screen dark.** If one CRTC has a commit stuck in the kernel, every reset can fail, and a healthy second screen never lights again. Backoff keeps the retries rare but does not fix it. M4 has to design a bounded escalation or recovery per device.
  - **Moving a working screen** to light another one that only fits its CRTC is left out. M3 decides whether a short blink on a working screen is worth it.
  - **Monitor identity** is a plain number in the spike. Real EDIDs can be missing, or shared by identical monitors (M3).
- M1 plants the bugs below again whenever the model changes shape, and adds new ones for new rules.

## Planted bugs

Each bug was planted alone. The random test caught all but the last one with the check shown.

| Planted bug | Caught by |
|---|---|
| Accept any answer for the right output, even for an old command | a stale answer changed the model (INV-05) |
| Accept an old scan result | a stale answer changed the model (INV-05) |
| Keep the command in flight when the gate closes | a stale answer changed the model (INV-05) |
| Skip connector ownership | the fake: a connector still driven by another CRTC (INV-02) |
| Plan over CRTCs that working screens hold | two outputs hold one CRTC (INV-02) |
| Plan over CRTCs that retiring monitors still hold | two outputs hold one CRTC (INV-02) |
| A timeout frees the CRTC | after settling, the hardware drives a screen the model does not publish |
| Forget a timed-out mode set | after settling, the hardware drives a screen the model does not publish |
| Light screens before the reset is done | a published screen on a CRTC that is off (INV-08) |
| Trust the screens another session left | a command before the display was reset |
| Take a failed reset as done | a command before the display was reset |
| Ignore waking up | after settling, the model still waits behind its gate |
| Wake up with a rescan but no reset | a command before the display was reset |
| Let a wake-up resume a paused session | commands while the session is paused (INV-12) |
| Ignore the notice that the machine is about to sleep | a stale answer changed the model (INV-05) |
| Keep working while the machine sleeps | commands while the machine sleeps (INV-12) |
| Relight from the picture taken before the sleep | a command from an old picture of the hardware |
| Keep holds across a VT switch | an output's lifecycle state does not match what it holds |
| Keep publishing outputs that are retiring | a published screen on a CRTC that is off (INV-08) |
| Revive retiring outputs on resume | two live outputs on one connector (INV-15) |
| Never forget retired outputs | more outputs than monitors after settling (INV-11) |
| Retry a failed command without waiting | retried too soon after a failure (INV-11) |
| Retry at once after a timeout | retried too soon after a failure (INV-11) |
| No periodic rescan | after settling, the model's view differs from what is plugged in |
| No scan timeout | after settling, the model's view differs from what is plugged in |
| No command timeout | after settling, a screen is dark although a CRTC is idle |
| Grab the first free CRTC instead of matching | after a VT switch, fewer screens are lit than the hardware allows |
| Treat any monitor on a connector as the same one | after settling, a connector shows the wrong monitor |
| Ignore a change of preferred mode | after settling, a screen is not at its preferred mode |
| Let a confirmed switch-off wipe the failure count | only the scenario with a screen that never answers: too many commands in a minute (INV-11) |

## In plain words

We built a quick, throwaway version of the part of Bach that decides what the screens should be doing. Then we attacked it with fake hardware that lies: it loses messages, repeats them, delivers them late or in the wrong order, refuses commands, and sometimes sits on a command without finishing it. About 100,000 random steps broke none of our rules. When we broke the decision logic on purpose in 30 different ways, the random tests caught 29 and cut each failure down to a short sequence of steps. A targeted test caught the last one. So the approach works, and M1 builds the real model the same way.

Sleep works in two steps. Just before the machine sleeps, the model closes a gate: it stops touching the screens, and any answer that arrives late is ignored. When the machine wakes up, the model looks at what is plugged in and resets the display, and it lights nothing until both have come back. That covers pulling the dock, or swapping one monitor for another, while the laptop sleeps.

Reviews caught six things. Screens could end up dark that a smarter choice of CRTC would have lit. Coming back from a VT switch, the model trusted the display to be clean. It treated a command that timed out as finished, when the kernel might still be working on it. A screen that never answered was retried at once, over and over, so the other screens never got their turn. Answers from before a sleep could slip in before the wake-up. And after a wake-up the model could light screens from its old picture of what was plugged in. All six are fixed in the spike and are now rules for the real model.

The spike also turned up six questions to answer later. The main ones: apps shouldn't see screens vanish during a VT switch or a wake-up, a very quick unplug and replug can go unnoticed, and if the display reset keeps failing, every screen stays dark.
