# 0115: While a monitor switches, its card takes no other request

Status: Accepted; a screen that goes dark holds the card the same way since ADR 0116

## Context

ADR 0114 made Bach switch a screen on, or to another mode, with a non-blocking request. The kernel accepts that request at once and then works on it until the monitor has switched, which takes about a second for a 4K monitor behind a dock.

A run on a laptop on Dec 19 (Intel i915, the panel, a 4K monitor and an FHD monitor behind an MST dock) showed 33 "cannot show a frame: Device or resource busy" errors, always right after a screen was switched on: at the start, after each replug of the 4K and after the console switch. The run that morning, before ADR 0114, had none.

- The kernel answers a non-blocking request with EBUSY ("still busy") when a CRTC it touches has not finished the request before. On i915 a mode change often touches the other CRTCs too (shared clocks and buffers), so for that second the other screens' page flips were refused. Each refused screen waited a second before it tried again (ADR 0107), so its picture stood still for 1 to 2 seconds, and each refusal counted as a display error.
- The next switch-on was refused as well. ADR 0114 let the model turn again after at most 50 ms (`flip::HOLD`) even while a monitor was still switching, so at the start the 4K's switch-on came while the panel's was still running. It was refused three times in a row and put aside for a moment, and it lit only a second later.

Before ADR 0114 none of this could happen: every mode change blocked the whole loop until it was done, so nothing else reached the card meanwhile.

## Decision

- **A screen whose monitor is switching holds its card** from the moment its switch request is sent until its first frame's completion arrives, or until its 5 seconds (`flip::SWITCHING`, ADR 0114) are over, whichever is first (`Pacer::switch_ends`). A GPU-drawn first frame that is drawn but not yet handed over (ADR 0111) holds the card as well, for at most the second it may take (`gpu::PATIENCE`).
- **While the card is held, the model does not turn** (`flip::before_a_turn`, `Holding::ForASwitch`), so no other screen is lit, changed or tested meanwhile. Bach does not wait for it: the loop goes on, and the turn comes with the switch's completion, or when its time is over.
- **While the card is held, the other screens send no frames**, neither drawn by the CPU nor handed over from the GPU (`Card::switching_beside`). They keep showing their last picture and draw again at the next tick after the switch ends. The switching screen's own first frame is not held.
- **After a switch, the hold of ADR 0114 starts anew** for frames still on their way, with its own 50 ms, so the next request does not meet one of them either. When a turn is already due as the switch completes, no new frame is started before that turn has been looked at (`Holding::holds_frames`), so the turn does not wait for a frame Bach has just sent. The hold is recorded as soon as the turn that sends the switch ends, so it is there also when the completion comes with the very next event.
- **A monitor's link is checked once its switch has completed**, not right after the switch request is sent (`Screen::link_owed`, used in `Card::complete`). Setting a broken link up again (ADR 0037) is a request of its own that blocks; sent while the switch is still running it would wait for the monitor, which is what ADR 0114 removed. A completion that comes while another monitor switches (one that came after its 5 seconds) keeps the check owed. That screen draws nothing while the other monitor switches; the check is made with its next successful completion once the card is free, so a frame that is refused then brings no check with it.
- A switch whose completion never comes stops holding the card after its 5 seconds. From then on it is a stalled screen (ADR 0101), and the card takes requests again.

## Consequences

- Bach no longer sends the card anything the kernel would refuse as busy because of a switch, so the laptop's EBUSY errors, the failed tries of the 4K and their one-second waits go away. Not seen on real hardware yet: VKMS never answers EBUSY, so neither the VM test nor a planted VM bug can show this. The pure rules are tested in `flip.rs`; The next run on that laptop is the check.
- The other screens stand still while a monitor switches, as they did before ADR 0114. On i915 they mostly cannot show frames then anyway. A driver that could show them is held back for that time too. The main loop, and with it the apps, keeps running.
- Several screens are switched on one after another, each once the one before has switched. Lighting the laptop's three screens at the start takes about as long as before ADR 0114, without the frozen loop.
- The model's turns wait for a switch, at most 5 seconds. A plug or unplug in that time is handled once the switch is done.
- Switching a screen off still blocks (ADR 0114). The laptop run showed two such one-second stalls; making it non-blocking is left for later.

## In plain words

Bach now asks a monitor to switch on and goes on working. But Intel graphics are busy for that second: everything else Bach sent the graphics card then was refused, so the other screens froze and the next monitor failed to switch on. Now Bach sends nothing else to that card until the monitor has switched, and then goes on. The apps keep running all the time.
