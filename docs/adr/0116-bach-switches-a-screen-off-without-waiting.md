# 0116: Bach switches a screen off without waiting for the monitor

Status: Accepted

## Context

ADR 0114 kept switching a screen off as one blocking request, so the next request for that CRTC could not meet the kernel's "still busy". On a laptop (Intel i915, Dec 19) the watchdog then said twice, each time the 4K monitor was unplugged, that Bach's main loop stood still for 1.0 to 1.2 seconds "while switching a screen off". Apps freeze for that long. The runs before ADR 0114 showed the same.

ADR 0115 since gave Bach what makes a non-blocking switch-off safe: while a monitor switches, its card takes no other request, and the model does not turn.

## Decision

- **Switching a screen off does not wait**: one request with `ALLOW_MODESET | NONBLOCK | PAGE_FLIP_EVENT` (`kms::SWITCH_OFF`). The kernel sends a completion when the CRTC is off, as it does for a frame.
- **The CRTC owes that completion** (ADR 0039): Bach marks it as owing for the life that just ended, so it is not used again before the completion arrives, and a completion that comes later is taken for no screen's frame.
- **Until then the card is held as for a switch-on** (ADR 0115, `Card::leaving`): the model does not turn and no screen sends a frame, until the completion arrives or 5 seconds (`flip::SWITCHING`) are over. After that the card takes requests again, and the CRTC stays unused until its completion comes or the card is replaced (ADR 0039, 0041): a display reset does not pay that debt. The bookkeeping is `flip::Leaving`.
- **Three switch-offs still wait**, and ask for no completion (`kms::SWITCH_OFF_NOW`):
  - a screen whose mode Bach never set, such as a GPU screen whose first frame never reached the kernel: its CRTC may already be off, and the kernel refuses to promise a completion for a CRTC that is off and stays off;
  - a screen whose frame is still on its way, since the kernel refuses a non-blocking request on its CRTC until that frame is done;
  - a GPU-drawn screen that goes dark to change its mode (ADR 0111), since its CRTC is lit again at once.
- A pause, a card that goes or comes, a display reset and the end of a run stop holding the card for what goes dark, as they forget the screens. The CRTC's debt is not forgotten with it: only its completion or a new card pays it.
- A card that takes only legacy requests keeps Smithay's surface, which waits as before.

## Consequences

- Unplugging a monitor no longer stops Bach's main loop for a second on that laptop. Not measured on real hardware yet; VKMS answers at once. The next run there tells.
- The other screens stand still while a monitor goes dark, as they do while one switches on (ADR 0115).
- The model's next step after a switch-off waits for its completion, at most 5 seconds.
- A screen that blinks when another is unplugged is not caused by this: the driver may reset its other outputs when shared resources change.

## In plain words

When a monitor was unplugged, Bach waited about a second for the graphics card to switch that output off, and every app froze for that second. Now Bach sends the request and goes on working. Until the card says it's done, Bach sends it nothing else, the same as when a monitor switches on.
