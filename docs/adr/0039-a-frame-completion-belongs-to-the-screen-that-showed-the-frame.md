# 0039: A frame completion belongs to the screen that showed the frame

Status: Accepted

## Context

When Bach shows a frame on a screen, the kernel later says that the frame is done (a page-flip completion). Bach draws the next frame only after that. The kernel names the CRTC in the completion and nothing else: Smithay keeps the request's own tag for itself.

So far `bach-core --tty` gave each completion to whatever screen was on that CRTC at the moment it was read. ADR 0018 made that safe in the usual case: after every switch-off and reset, the adapter reads all queued completions before it lights anything again. But nothing in the code said whose frame a completion was. If a completion of an old screen came after that read, it would be taken for the first frame of the next screen on the same CRTC. The roadmap asks for exactly this: a connector that comes back must not inherit events from its previous life, and a timeout must never count as proof that a frame is done (T2.02, T2.05; ADR 0011's "a monitor replaced on the same connector while a flip is pending").

## Decision

- **Each screen Bach lights on a CRTC is a new life of that CRTC** (`flip::Frames`). When Bach shows a frame, the CRTC owes one completion, and the debt belongs to the screen's life.
- **A completion is a frame only for the life that owes it.** It is `Frame` when the screen that showed the frame is still there, `Stale` when that screen has been switched off since, and `Unasked` when nothing was owed. Only `Frame` lets the screen draw its next frame. The others are dropped.
- **A CRTC that still owes a completion of an earlier life is blocked.** Lighting it is answered "failed" with the reason. The debt ends only when its completion arrives, which is normally during the read after the switch-off (ADR 0018).
- **Nothing else pays a debt: not a timeout, not a switch-off, not a reset.** A frame whose completion is late is stalled, as before. A pause of the session (VT switch) and a reset end every screen's life but keep the debts. A reset is one blocking commit on the same open device, and the kernel's wait for an earlier frame inside that commit gives up after a timeout without failing the commit, so a reset that succeeds does not prove that an old completion can no longer come.
- **The model never sees a blocked CRTC.** The driver asks the display which CRTCs are blocked (`Display::blocked`) and leaves them out of each monitor's list of usable CRTCs before the model sees a look, so the model lights the monitor on another CRTC if it can. When a light is refused and its CRTC is blocked by then (it was blocked after the look), the driver raises a hotplug, so a new look without that CRTC follows. A CRTC whose debt is paid is usable again from the next look.
- The bookkeeping is plain code with no hardware in `crates/bach-core/src/flip.rs`, next to the pacer, so tests reach it without a screen.

## Consequences

- If the kernel lost a completion for good, that CRTC stays unused until Bach starts again. Monitors are lit on the other CRTCs. A monitor that can use only that one CRTC stays dark until then. This is the price of never guessing that an old frame is done. It should not happen: the kernel sends a pending completion when it switches a CRTC off.
- A completion is matched by its CRTC alone, because Smithay keeps the request's tag. So Bach relies on the kernel's promise of exactly one completion per frame shown. A completion that comes while nothing is owed is dropped (`Unasked`), but a duplicate that comes after the next frame was shown cannot be told apart from that frame's completion.
- Tests: in `flip`, a replaced monitor, a blocked CRTC next to a free one, a reset that does not pay a debt, and a pause. In the driver, a blocked CRTC is left out and the monitor is lit on the other one, and a light refused on a CRTC blocked after the look leads to a new look and a light on the other CRTC.
- The VM test cannot show a lost or late completion, because VKMS always delivers them in time, so no planted VM bug is added. The rules are tested in `flip`.
- The model is unchanged. ADR 0018's rule (read the queued completions before a CRTC is reused) still holds and is still what normally pays the debt.

## In plain words

After Bach puts a picture on a screen, the graphics card later says "done", and only then does Bach draw the next one. The card's "done" names the connection slot (the CRTC), not the monitor. If you swap the monitor quickly, a late "done" for the old monitor's picture could be mistaken for the new monitor's.

Now Bach remembers which monitor each "done" is owed by. A "done" for a monitor that is gone is thrown away. Bach also won't put a new monitor on a slot whose old "done" never came back. It uses another slot instead, and waits for that old "done" before it uses the slot again, rather than assume that the old picture has finished.
