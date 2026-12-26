# 0140: A lit screen changes its mode in place

Status: Accepted; rule 7 replaced by ADR 0114, and the blobs of rule 8 are Bach's own since ADR 0114

## Context

Since ADR 0088 a `mode` line that changes in the settings file takes hold while Bach runs, by switching the screen off and setting it up again. That works, but the screen is gone for a moment: it loses its output instance in the model, later the apps on it will be told that their output went away, and a mode that does not fit leaves the screen dark until the model has stepped down. The change in place is built with step 6, once the VM can test it. ADR 0088 rule 7 names it as the next PR.

The output model has been ready for it since ADR 0054: when a monitor that is lit gets another first mode, the model sends `Enable` with the new mode for the lit instance. Done publishes the screen at the new mode, refused makes it step down, and failed keeps it published at the old mode and tries again later.

Three things stood in the way in `bach-core`:

- For the model a monitor with another list of modes is another monitor (ADR 0025), and since ADR 0087 Bach puts the mode the settings want first in the list it tells. So a changed `mode` line made a new monitor.
- `Card::light` answered "still in use" for a lit screen that was asked another mode.
- Smithay swaps the kernel's copy of the mode (the blob) itself when a lit surface changes its mode, and leaves some of them behind when the change fails. ADR 0104 rule 5 says that whoever builds this must look after them.

## Decision

1. **A lit monitor stays the same monitor when only the order the settings give its modes changes.** For every socket Bach remembers two lists: the modes as the hardware gave them, and the order it told the model last. A monitor is a new one when the hardware's list differs, as before (ADR 0025, 0037). It is also a new one when the told order differs and the monitor is not lit: a screen that is dark, failing or put aside still starts afresh, with nothing counted against it, when its block asks another mode (ADR 0088 rule 7, last bullet). A lit monitor keeps its number, and with it what the model counted: a lit screen whose changes keep failing goes on backing off.

2. **The output model is not changed.** It sees the same monitor with another first mode and sends `Enable` for the lit instance.

3. **Bach tests first, with a test of its own.** The test of ADR 0055 is asked for the new mode on the lit screen: same connector, same CRTC, the screen's own plane, a buffer of the new size in the pixel format the screen draws in. It changes nothing, and Bach reads the kernel's answer: "does not fit" is a refusal, so the model steps down (ADR 0054); anything else is a failure. What the test handed to the kernel is taken back as in ADR 0055.

4. **Then the change, in one step.** Bach asks Smithay for the mode (`use_mode`, which tests once more by itself), makes buffers of the new size, draws a frame and commits the mode together with that frame. The buffers of the old size are kept until the commit is done, because taking away the buffer a screen shows would switch its picture off.

5. **A change that fails leaves the screen as it was.** When Smithay cannot be asked, nothing was changed. When the commit fails, Bach asks Smithay for the old mode again and takes the old buffers back. In both cases the answer is "failed", the screen goes on showing its old mode, and the model tries again later.

6. **A screen that can be put neither forward nor back is set up again.** When asking for the old mode fails as well, Smithay's surface holds a mode the screen does not show. Bach draws nothing more on it, treats it as lost, and one second later reports it to the model as a screen whose frame does not complete (ADR 0101), which switches it off and sets it up again. The line it prints and the reason `bachctl status` gives say what happened, not that a frame is late.

7. **A frame on its way is waited for; a late one is not.** A commit that changes the mode waits in the kernel until the frame before it is done, as a switch-off does today. Normally that is less than one refresh. The commit asks for no completion of its own: the earlier frame's completion still comes and starts the next frame, and when no frame was on its way the next tick draws. A screen whose frame is already overdue, whether or not the next tick has noticed it yet, and for as long as Bach goes on waiting for that frame, is not changed in place: the answer is "still in use", and ADR 0101 decides what happens to it.

8. **No mode is left with the kernel, and no guess is kept** (ADR 0104). Before each `use_mode` Bach works out the number of the blob Smithay will make. After a change that worked, Smithay has destroyed the old blob, and the screen asks the kernel for the number of the new one (ADR 0104 rule 5). After a change that failed, Bach destroys what Smithay made for the new mode and for the way back, at once, while the numbers are sure (ADR 0104 rule 4); the screen keeps the number the kernel gave it before. One case is left, the same as in ADR 0104 rule 3: when another program made a blob between Bach's guess and Smithay's, the guess names the other program's blob, destroying it frees nothing, and the one blob Smithay made for the mode that failed stays until Bach ends. Smithay then still names a blob that is gone. That is safe: Smithay hands that number to the kernel only after another `use_mode`, which replaces it, and Bach drops its screens before Smithay resets them (ADR 0104 rule 6).

9. **A change in place is not a new screen.** "Screens lit since the start" does not count it.

10. **A card without the atomic API** takes the same steps without Bach's own test and without blobs, as ADR 0055 and 0104 say for new screens.

11. **Not in this record:** other screens stepping down so that a new mode fits; changes made through `bachctl` and their 15 seconds; telling apps that their output's mode changed.

ADR 0088 rule 7 said that a changed `mode` sets the lit screen up again, off and on. That sentence is replaced by this record, and ADR 0088's status line says so.

## Consequences

- `bach-core`: the new module `backend/remode.rs` holds the order of the steps (`change`) over a small trait, and `backend/tty.rs` carries each step out. `adapter::Directory` remembers both lists and is told which connectors are lit. `DumbSurface` remembers its pixel format and has `show_the_pending_mode`. `trial::lit_screen` is ADR 0055's test on a plane that is in use. `flip::Pacer` knows a screen that is lost.
- The steps are tested against a stand-in for the kernel and for Smithay that gives out the lowest free number, lets a program destroy only its own blobs, and treats blobs as Smithay does at the pinned revision: a change that works leaves exactly the blob the screen shows; mode after mode piles nothing up; a refusal by Bach's own test asks nothing else; a change that fails at any step, with or without a blob left by Smithay, leaves the screen at its old mode and nothing behind; a screen that cannot be put back is lost and leaves nothing once it is off.
- VKMS never refuses and never fails a mode, so rules 5 and 6 and the refusal of rule 3 are tested only against stand-ins.
- The VM test's run that saves the settings file while Bach runs has one more save: it asks 800 by 600 of the screen that stays lit. The kernel must then run that mode, the card must hold no more blobs than before, the kept copy must hold that file, and Bach's last line must give the screen's new size and count two screens lit since the start, not three. Two planted VM bugs check that this catches a lit monitor that becomes a new one, and a lit screen that keeps its mode.
- A change of mode blocks the event loop for as long as the kernel takes to set the mode, as every lighting and every switch-off does.
- A person who saves a mode that the monitor shows badly now gets that picture without the screen going dark first. The cure is the same: save again.

## In plain words

When you change a monitor's resolution in the settings file, Bach used to switch that screen off and set it up from nothing. Now it changes the resolution of the running screen.

Bach is careful about it. It first asks the graphics card whether the new mode would work, without changing anything. If the card says no, the screen simply stays as it is and Bach tries the next lower mode. If the card says yes, Bach changes the mode and the picture in one step. If that step fails after all, Bach puts the old mode back. Only if even that fails does it fall back to the old way: off, and set up again.

Example: a 4K monitor runs at 3840x2160 and you save `mode "2560x1440"`. The picture changes size once. The screen never goes dark for longer than the monitor itself needs to switch.
