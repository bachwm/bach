# 0245: Apps hand over pictures of the graphics card, and Bach draws them

Status: Accepted

## Context

ADR 0244 taught Bach to take a picture that an app drew with the graphics card, and to wait until the card has finished it. Nobody was offered that yet, because Bach could not draw such a picture. This is the second part: draw them, and offer them on the real screens.

What is new here:

- **Whether Bach can use a picture is known only when it tries.** An app names a format and a layout that Bach offered, but the driver may still refuse the picture, for a reason only the driver knows.
- **Bach does not always draw with the graphics card.** `--draw cpu` and safe mode never do, Bach's window inside another session does not, and Bach goes back to the CPU when the graphics driver breaks twice (ADR 0111). The CPU cannot read such a picture in general: its layout is the card maker's secret.
- **An app can draw into a picture again while Bach shows it.** That breaks the rules of Wayland, but some apps do it, and any app can. The kernel then makes Bach's drawing wait for the app's. ADR 0111 gives a frame one second: after that Bach takes the driver for broken and draws with the CPU for good. ADR 0101 switches a screen off and on again when its frame is that late. One app with a mistake could cost every screen its fast drawing.

How long the kernel lets one app keep the card busy, read in the kernel's source (version 6.12): the driver for AMD cards ends a drawing after 10 seconds, the one for Intel cards after 2.5 seconds.

## Options considered

For an app that draws into a picture that is shown:

- **Ask before each frame whether the picture is finished, and leave it out if it is not.** On AMD cards Bach's own reading of a picture looks like somebody's writing, so a picture Bach drew a moment ago looks unfinished. Windows would flicker. Rejected.
- **Copy each picture once when it arrives.** Bach would then never read a picture again that the app may draw into. It costs a copy of each picture, which is what the direct way is there to avoid, and the copy itself can be made to wait. Rejected.
- **Give a frame that shows such pictures more time than the kernel gives the app.** The kernel then ends the app's drawing before Bach takes its own driver for broken. Chosen.

For the CPU:

- **Read the simple layouts (rows one after the other) with the CPU too.** It needs a mapping of the card's memory, and reading that is very slow on many cards. An app that has the direct way only for some layouts gains nothing over shared memory. Rejected for now.
- **Offer pictures of the card only while the card draws.** Chosen.

## Decision

1. **Bach offers pictures of the card with `--tty` while it draws with the graphics card and every lit screen is drawn by it.** The list of formats and layouts is what Bach's own drawing says it can read. Bach says so on one line, with how many there are. When drawing is built anew after a restart of the driver, or another card comes, the offer is made anew. An offer that cannot be made, for instance because no file can be opened, is tried again after 1 second, then after a pause that doubles up to a minute; Bach says so once.
2. **The offer ends when a screen is drawn by the CPU, or the card or its drawing goes.** An app that starts from then on uses shared memory, as every app did until now. Bach says that too. When every screen is drawn by the card again, the offer comes back.
3. **An app that asks "can you use this picture?" (`create`) gets the answer after Bach has tried it.** The question waits until the end of the same turn of the main loop. The renderer then takes the picture over, or refuses, and the app hears `created` or `failed`. A picture whose app left, or took its question back, before the answer is let go. Without the card's drawing every question is answered with `failed`. What the renderer kept of a picture is given back as soon as the picture is gone, also while nothing is drawn, for instance on another text console.
4. **A picture that an app hands over without asking (`create_immed`) is taken over when it is first drawn.** When the driver refuses it, the picture is left out of the frame and Bach says why, as for every picture a renderer refuses (ADR 0241). The app stays connected.
5. **Bach reads the picture where it lies.** Nothing is copied. An enlarged part of a picture still gets a copy with its own edge (ADR 0241), drawn by the card.
6. **A screen drawn by the CPU leaves these pictures out.** The rest of the window and all other windows are drawn.
7. **A frame that reads an app's picture of the card may take 12 seconds instead of 1.** What counts is what the frame really reads: a picture beside the screen, one the driver refused, or one of which Bach already has its own enlarged copy does not. That is more than the 10 seconds after which the kernel ends an app's drawing on AMD cards. The card carries out all of Bach's drawing in order, so a frame of another screen that is drawn while such a frame is not done waits behind it, and gets 12 seconds too. It passes that on to nobody: the next frame after the app's is done has one second again. As long as the drawing of such a frame is not done, the clock of ADR 0101 does not run for its screen either: it starts when the drawing is done. A frame that takes even longer is treated as before. Every other frame keeps its one second.

Rule 7 changes ADR 0111 (its rules 5 and 7) and ADR 0101 for frames that show pictures of the card. The rest of both stands.

## Consequences

- Apps that draw with the card (browsers, video players, games, kitty) no longer copy each picture out of the card and Bach no longer copies it in.
- An app that draws into its shown picture for seconds makes the picture on the screens of that card stand still for that time, at most 12 seconds, and nothing worse. Bach's own work goes on: keys and the pointer reach the apps, and what is plugged in is noticed.
- When Bach gives up drawing with the card, windows whose apps already hand over pictures of the card stay empty until the app starts again. Apps do not go back to shared memory by themselves. Trying the card's drawing again after a while would heal that, and is left for later.
- Bach's window inside another session, `--draw cpu` and safe mode do not offer it. Apps use shared memory there.
- NVIDIA's own driver does not tell the kernel when a picture is finished (ADR 0244). An app on it can show a picture that is half drawn. The newer protocol `linux-drm-syncobj` is left for later.
- Bach never hands an app's picture to the screen without drawing it first. A full-screen video could skip that step. It is left for later.
- Tests: `wayland/cards.rs` draws pictures of the card with the software driver on the machine that runs the tests, and compares single pixels: a picture, one that takes its place, a format without transparency, a screen drawn by the CPU, and questions answered, refused and left behind, what a frame counts as reading, and that pictures thrown away while nothing is drawn leave nothing with the card. `flip.rs` and `gpu.rs` for rule 7. In the VM, the run with `--draw gpu` starts an app with a picture that lies in the memory of the imaginary card (`crates/bach-core/examples/card-picture.rs` makes it), asks Bach whether it can use it, and must see `bachctl status` count it on a lit screen.
- One more `unsafe` call in `backend/gpu.rs`, only in test builds, added to the list of ADR 0111 (rule 2): `IsTexture` inside `with_context`, with which the tests ask whether a texture still exists. The context that owns the texture is current there; the call takes a number by value, no pointer, and changes nothing; a number whose texture is gone, or that never was one, is allowed and gives "no". The driver may use a number again, so a test asks before it makes another texture.
- Not checked: a real graphics card. The software driver has only the simple layout. Runs on real machines show the others.

## In plain words

Apps that draw with the graphics card, such as Chrome or kitty, can now hand Bach their picture directly. Before, each picture was copied out of the card by the app and back into it by Bach.

Bach offers this only while it draws with the card itself. If the graphics driver breaks and Bach goes back to the processor, new apps use the old way.

One kind of misbehaving app needed care: one that keeps drawing into a picture while Bach shows it. Bach's own frame then has to wait for the app. Until now Bach took one second of waiting for a broken driver and stopped using the card for good. With such pictures on the screen it now waits up to 12 seconds, because the kernel stops such an app after at most 10.
