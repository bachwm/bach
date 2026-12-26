# 0104: Bach gives back the mode that Smithay leaves with the kernel

Status: Superseded by 0114 (Bach makes and frees the mode records of its screens itself)

## Context

On a card with the atomic API a program hands a mode to the kernel as a blob: a small piece of data the kernel keeps under a number, for the program that made it, until that program destroys it or closes the card. Smithay makes one for every screen surface it creates (`AtomicDrmSurface::new`) and never destroys it: switching the surface off only forgets the number, and dropping the surface only switches it off. That is so at the pinned revision 96e0fa2 and on Smithay's `master` of 2026-12-18.

Bach keeps the card open for the whole session and makes a new surface every time it sets a screen up: after a replug, a VT switch, a wake-up, a stall (ADR 0101), and at every retry of a screen that keeps failing, which goes on every few seconds for as long as the monitor is plugged in (ADR 0102). Each of those leaves about 200 bytes with the kernel that nobody can reach any more. A review found this.

Smithay keeps the number to itself, so Bach has three ways out:

- carry a copy of Smithay with a fix, as ADR 0048 does for `drm-ffi`. Smithay's source is 4.7 MB; every later update of it would have to be redone by hand;
- depend on a fork, which is another repository to keep;
- find the number without Smithay and destroy the blob itself.

The number can be found. Once a screen shows its first frame, the kernel names the blob of its mode in the CRTC's `MODE_ID` property. Before that, the kernel gives every new object the lowest free number, so a blob made and destroyed at once tells which number the next one gets.

## Decision

1. **Bach destroys the blob itself**, on cards with the atomic API (`backend/blob.rs`). Every screen carries the number of its mode's blob, and dropping the screen destroys the blob, whatever drops it: a switch-off, a reset, the session going to another VT, the card going away.
2. **A lit screen's number is what the kernel says.** After the first frame is accepted, Bach reads the CRTC's `MODE_ID` and keeps that number. If it cannot be read, Bach keeps no number, says so in a remark, and that one blob stays until the card is closed.
3. **A lighting that fails before its first frame is covered by a guess.** Right before it asks Smithay for the surface, Bach makes a blob of the same mode, notes its number and destroys it. If the lighting then fails, Bach destroys that number once the surface is gone. This cannot hit anything else: the kernel lets a program destroy only its own blobs; the number was free when the surface was made; and between then and the failure nothing on Bach's loop but that surface makes a blob. When something else took the number in between, the guess frees nothing and that one blob stays.
4. **The guess is never kept.** Once the first frame is shown, only the kernel's answer counts (rule 2). A number that was right once can later belong to the mode of another screen, and destroying the blob of a lit screen would make its next frame fail.
5. **Whoever lets Smithay change the mode of a lit surface** (`use_mode`, which the in-place mode change of M3 will need) makes the screen ask the kernel again (`ModeBlob::learn`) after the change is shown, because Smithay then swaps the blob itself.
6. **Bach drops its screens before it lets Smithay reset the display.** Smithay's reset of the whole card visits every surface that still stands and swaps its blob for a new one (`AtomicDrmSurface::reset_state`), which nobody could find afterwards: the CRTC is off by then and names no mode. So `Card::reset` first drops every screen, which switches it off and destroys its blob by rule 1, and only then asks Smithay to switch everything off. A reset that fails after that leaves Bach without screens, which is what the display is then: not known.
7. **This is a stopgap.** The fault is Smithay's and should be reported there; when the pinned Smithay destroys its blobs, `backend/blob.rs` goes.

## Consequences

- A lighting costs three more small calls to the kernel (make, destroy, read the CRTC's properties) and a drop costs one. They are of the same kind as the reading of the link status that follows every lighting, and none waits for the screen.
- Smithay also makes a blob of the CRTC's old mode when the CRTC is lit while the surface is created. Bach creates a surface only on a CRTC that is off, so that blob does not arise.
- The rules are tested against a stand-in for the kernel that gives out the lowest free number and refuses to destroy what belongs to another program: a lit screen leaves nothing, a failed lighting leaves nothing, a wrong guess frees nothing of another program or of a lit screen, and a guess is not kept.
- The VM test counts the blobs the card holds during its first run, by asking the kernel for every number up to 4096. Whenever the same screens are lit as at an earlier step, the card must not hold more than it did then. Two planted VM bugs check that this catches a blob that is never destroyed and a screen nobody looks after.
- A reset now switches each screen off by itself before it switches the whole card off, one more change of the display per lit screen. It happens when the machine goes to sleep, after a wake-up nobody announced, and when the output model is started over; a VT switch and a lost card had dropped the screens before already.
- The VM test has a run in which a stand-in logind announces a sleep that never comes and then the wake-up. Bach resets the display with its screen lit and lights it again; the card must then hold no more blobs than before. A third planted VM bug resets the display while the screens still stand.
- The count of blobs takes only "there is no such blob" for an unused number. Any other failure of the question fails the count, so a kernel that cannot answer is not taken for a card without blobs.
- VKMS never fails a lighting, so rule 3 is checked only against the stand-in kernel.

## In plain words

Every time Bach sets a screen up, the library underneath (Smithay) hands the screen's mode (its resolution and refresh rate) to the kernel as a small note. When the screen is switched off again, Smithay forgets the note but never throws it away. One note is tiny, but a monitor with a bad cable is set up again every few seconds, for days, so the pile would only grow until Bach ends.

Now Bach throws the note away itself. For a screen that was lit it asks the kernel which note the screen uses, and removes that one when the screen goes. For a screen that never got as far as showing a picture, Bach works out beforehand which number the note will get, and removes that number if the attempt fails. It never removes a note it is not sure about; in that rare case one note stays, as before.

The proper fix belongs in Smithay. Once Smithay has it, this part of Bach can go.
