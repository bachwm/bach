# 0142: Bach asks the kernel about two screens at once

Status: Accepted

## Context

ADR 0141 gave the output model a question: would this new monitor fit if that lit screen ran a lower mode? The model asks it of the display, one lit screen and one rung at a time, and lowers a screen only after a yes. Until now `bach-core` answered "cannot tell" to every such question, so nothing changed on real screens.

The kernel can answer it. A test-only commit changes nothing and is judged for the card as a whole (ADR 0055). Bach already has two such tests: one for a new screen (ADR 0055) and one for a lit screen that is to change its mode (ADR 0140). Each names one screen. The new question names two, and it has to be one request: a hub's room is shared, so two tests one after the other would each say yes to a pair that does not fit together.

This record decides how that one request is built, what its answers mean, and what Bach says about the outcome.

## Decision

1. **One test-only request names both screens.** It holds the new monitor on the free CRTC the model chose, at the mode the model asks about, and the lit screen on its own CRTC at the lower mode. Nothing else is named, so every other screen counts as it is. The request allows a mode change and is test-only, as in ADR 0055 rule 1.

2. **Each screen is tested the way it would really be shown.**
   - The lit screen: on the plane it uses now, in the pixel format it uses now, with a picture of the lower mode's size. That is the test of ADR 0140.
   - The new monitor: on a primary plane Bach claims for the moment of the test, with a picture of its mode's size, in each pixel format Bach can draw in, in turn. That is the test of ADR 0055.

3. **The test leaves nothing behind, whatever its answer.** It hands up to six things to the kernel: a mode, a buffer and a framebuffer for each screen. The lit screen's three are made first and taken back last; the new monitor's three are made and taken back inside, once for each format tried. Everything is taken back before the answer is given. What cannot be taken back is kept in the same list as for the other tests, and while that list is not empty no test hands the kernel anything more (ADR 0055 rule 2).

4. **The answers are those of ADR 0055.** "Invalid", "no space" and "out of range" from the kernel, in every format tried, mean: the pair does not fit. A pass in any format means: it fits. Everything else means: cannot tell. That includes a buffer that cannot be made, a property that cannot be read, anything left with the kernel, and a mode the monitor no longer offers.

5. **Cannot tell, without asking the kernel, when the question does not match the card.**
   - The card has no atomic mode setting. Such a card has no test (ADR 0055 rule 6), and two screens cannot be asked about at all.
   - The lit screen is not what the model thinks: Bach has no screen at that connector and CRTC, or the screen is given up, lost (ADR 0140) or overdue with a frame (ADR 0101).
   - Both screens are named on one CRTC.

6. **A no is not an error and is not said.** A search asks many questions and most answers are no. Bach says nothing for a no, raises no doubt about who owns the display, and counts no error.

7. **Cannot tell is said once.** Bach says, as a remark, which monitor could not be asked about beside which screen and why. While the reason stays the same it is not said again, because the model asks again every rescan interval (ADR 0141 rule 8). A yes or a no in between lets it be said anew.

8. **Bach says when a screen gave way, and `bachctl status` keeps saying it.**
   - When the lit screen has changed to the lower mode after a yes, Bach says once which screen now runs which mode, and for which monitor.
   - `bachctl status` shows for that screen, beside "stepped down from", the reason: it stepped down so that the other connector fits beside it. The reason stays while the other monitor is lit and goes when the screen runs its best mode again, when either monitor is gone and when the card is replaced.
   - A dark monitor every lit screen was asked about in vain (ADR 0141 rule 8) is shown as: the display takes none of its modes, and no lit screen makes room for it by stepping down. A monitor that is dark with no other screen lit is shown as before.
   - The black box records the remarks; they name connectors by number, never a monitor (ADR 0058).

## Consequences

- `bach-core`: `backend/trial.rs` gets `beside` (the lit screen's three things around another test) and `beside_a_lower_screen` (the kernel's side). The request for one screen is now built by `Part::set`, used once or twice. `Display::fits_beside` is the driver's way to it; `Card` in `tty.rs` finds the lit screen's plane and format.
- The driver answers `Command::Test` with what the display said. It remembers which screen gave way for which monitor, for the status only. `control::Showing::NoRoom` is new.
- A screen that the GPU draws (ADR 0111) is asked about the same way: the test puts a buffer of its format on its plane, which says whether the mode fits, not how the GPU draws. When such a screen gives way it is set up anew in the lower mode rather than changed in place (ADR 0111), so it goes dark for a moment once. A screen the CPU draws changes in place (ADR 0140). When setting it up anew fails after it was switched off, the change fails (not refused, since the old screen is gone) and Bach then reports the screen lost, so the model switches it off and sets it up again (ADR 0101), as it does for a CPU screen that lost both modes.
- ADR 0141's line "`bach-core` answers every `Command::Test` with cannot tell" ends with this record. Its rules stand.
- Tests: the two-screen test with a stand-in card (what is handed over, in which order, that all of it is taken back, that a leftover fails the test and stops the next), the driver with a stand-in display (a screen gives way and the status says so; the reason goes; no room; cannot tell said once; a mode that is gone), and the status text.
- Not tested by any machine here: the request itself against a kernel that refuses. VKMS never refuses a mode and has no shared link, so the VM test cannot make Bach ask the question, and no planted VM bug can be caught there. The first real answer comes from a dock that is full, on real hardware.
- Known limits:
  - A driver that says "invalid" to the request for a reason of its own makes every question a no (ADR 0055 rule 8). Then nothing changes: no screen is lowered on a no.
  - A driver that passes the test and then refuses the real change costs the lit screen nothing, and one that passes and then refuses the new monitor costs the lit screen one blink (ADR 0141 rule 9).
  - The test claims a plane for a moment. On a card whose planes are all taken the answer is "cannot tell".

## In plain words

The last PR taught Bach to think about making room: "would the new monitor fit if this lit screen ran one step lower?" Until now the real graphics card always answered "I cannot tell", so nothing happened.

Now Bach asks the kernel for real:

- One question names both screens together: the new one, and the lit one at its lower mode. The kernel judges the whole card, so a dock that is full says no.
- The question changes nothing on any screen. Bach takes back everything it handed over for it.
- Yes: the lit screen changes once and the new monitor lights. Bach says so, and `bachctl status` shows why that screen runs a lower mode.
- No: nothing changes. If every lit screen was asked in vain, `bachctl status` says that nobody could make room.
- Cannot tell: nothing changes, Bach says why once, and asks again later.

Example: a full dock with a 4K monitor at 60. You plug in a 1080p monitor. `bachctl status` then shows the 4K monitor at 30, "it stepped down so that connector 8 fits beside it", and the new monitor lit.

The imaginary screens of the VM test never run out of room, so this cannot be shown there. It needs a look on a real dock.
