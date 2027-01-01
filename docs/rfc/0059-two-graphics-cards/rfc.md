# RFC 0059: Screens on more than one graphics card

## Status

Accepted. Nothing of it is built yet. The questions that were open are settled, see the end.

On a laptop with two graphics chips, Bach lights only the monitors that hang on one of them. This RFC says how Bach will light all of them, which other ways there are and why they were not taken, and what comes after it.

ADR 0751 to 0759 are set aside for its steps. It changes ADR 0011 rule 7 and ADR 0041, and it takes the place of RFC 0029, "Multi-GPU resource ownership", that the [roadmap](../../bach-roadmap.md) had planned.

What stands here was read, not tried. Read were Bach's code at 0.3.0 and the source code of mutter 51.0, KWin 6.7.4, wlroots 0.20.2, Weston 16.0.2, Aquamarine 0.16.0 (the part of Hyprland that talks to the hardware), niri 26.04, cosmic-comp 1.12.0, Mesa 26.3.3, Linux 7.3.11, NVIDIA's open kernel driver 620.85.02 and greetd 0.10.3. The bug reports are linked. Guesses are called guesses.

## Summary

1. **Bach drives every graphics card that a monitor hangs on,** not only one.
2. **One card draws every screen.** That is the card of the built-in panel, or else a card with a monitor. A setting can name another. Who draws is asked for each screen, so another way of choosing can be tried later without changing the rest.
3. **A screen on another card gets a copy of the finished picture.** Only the part that changed is copied. First the processor does it, later the other card itself.
4. **Each other card is served by a thread of its own.** When that card sleeps, hangs or takes seconds to answer, nothing else waits for it.
5. **A locked session covers every screen,** also while the card that draws restarts or is gone. One case is left in which no program can help: a card's driver hangs inside the kernel, or refuses everything. The monitors on that card then keep their last picture, and Bach's lock screen says so.
6. **A laptop without an outer monitor stays as it is.** Bach leaves the second chip alone, and it sleeps.
7. **It is built in three steps.** After the second one every monitor lights. The third one is measured on a laptop with two chips and kept only if it is better.
8. **The largest unknown is not Bach's alone.** On many laptops a monitor on the NVIDIA chip shows only about half of the pictures, in every desktop that works this way. Step 2 already measures whether Bach has that too, and there are two ways out.

### Words

- **Card:** whatever the kernel lists as a graphics device with sockets for monitors. That can be the graphics part of the processor, the second chip of a laptop, or a card in a slot or a box outside. A chip without sockets is none of Bach's business, and apps use it as they do today.
- **Drawing card:** the one card that puts windows, pointer and effects together into the picture of a screen.
- **Showing card:** a card with lit screens that another card draws.
- **Seat:** the service of the system that hands the cards to the session in front of the screens, and takes them away from the others.
- **Main loop:** the one line of work in which Bach hears apps, keys and cards, one after the other. While it waits for something, the whole desktop stands still.
- **Thread:** work that runs beside the main loop. It can wait without stopping anything else.
- **Graphics library:** the part of a card's driver that runs inside Bach itself. Bach draws and copies through it. The other part runs inside the kernel, and that one switches the monitors.

## Problem statement

An example. A laptop has an Intel chip in its processor and an NVIDIA chip beside it. The built-in panel hangs on the Intel chip, and the HDMI and USB-C sockets hang on the NVIDIA chip. Other desktops drive both chips. In Bach the outer monitors stay dark, because Bach takes the Intel chip at its start and says of the other one that it "drives one card at a time and stays with" the first (ADR 0041). The same happens on a desktop computer with one monitor in the graphics card and one in the mainboard.

ADR 0011 rule 7 already says what should hold: each card has a hardware life of its own, under one layout for the whole desktop. ADR 0041 and ADR 0111 left the drawing for a second card open until there was a computer to try it on.

Three things make it hard:

- **Cards do not share their memory.** What one card drew lies in a layout that, as a rule, only cards of the same maker can read.
- **Trouble must stay where it is.** Bach exists so that a change in the monitors or the graphics hardware does not cost the session. Two cards that wait for each other would bring that trouble back.
- **The second chip has to sleep.** A laptop's strong chip that is kept awake for nothing empties the battery.

## Goals

- G1. Every monitor that the kernel offers lights, whichever card it hangs on, and can do what every monitor can: scale, turn, mirror, profiles, lock, recording.
- G2. Trouble with a showing card leaves the screens of every other card alone, also when its driver does not answer.
- G3. A computer with one card, and a laptop without an outer monitor, work as before. Nothing is slower and no chip stays awake.
- G4. A monitor on a second card is smooth. The numbers stand under "Acceptance criteria".
- G5. Bach's main loop never waits for the driver of a showing card. The one exception is the moment in which the seat hands that card out or takes it back.
- G6. A locked session shows nothing of the desktop on any screen. "The lock" names the one case in which no program can do that.
- G7. Virtual screens and remote sessions come after this, and nothing here has to be undone for them.
- G8. Little code: one way for all second cards, and one way to fall back on.

## Non-goals

- **Choosing the card that an app draws with.** `prime-run` and `DRI_PRIME=1` go on working as they do today: the picture of such an app reaches Bach in a form that the drawing card can read.
- **Changing the drawing card while Bach runs,** except when it is lost.
- **Showing an app's picture without drawing it first** (direct scanout), which is what games want. Bach does this on no card yet. See "What comes after".
- **Switching the built-in panel from one chip to the other** (a MUX switch). The setup of the firmware does that before Bach starts. NVIDIA's [notes on Wayland](https://download.nvidia.com/XFree86/Linux-x86_64/610.43.02/README/wayland-issues.html) say that no Wayland compositor supports doing it by itself.
- **Surviving a fault inside the kernel.** When a graphics driver stops the whole computer, Bach stops with it.
- **A promise for graphics cards in a box outside, and for docks that send pictures over USB (DisplayLink).** To Bach they are cards that come and go, so this design is meant to hold for them. Nobody has tried.

## Existing implementations and prior art

| | Who draws a screen | How the picture gets to the other card | When the drawing card goes |
|---|---|---|---|
| GNOME (mutter 51.0) | One card draws all ([its own description](https://github.com/GNOME/mutter/blob/main/doc/multi-gpu.md)): the one with the built-in panel, else the one the firmware started with | The showing card copies. Else it shows the memory of the drawing card. Else the drawing card or the processor writes into plain memory of the showing card | No other card takes over: it is chosen once, at the start |
| KDE (KWin 6.7.4) | One card draws all. [From 6.9 on](https://zamundaaa.github.io/wayland/2026/12/18/fixing-multi-gpu-2.html), due in February 2027, each card draws its own screens | The showing card copies, with Vulkan, else with OpenGL. Else the processor | KWin ends |
| COSMIC (1.12.0) | Chosen for each frame: the screen's own card when it can read the window in front, else the main card | The showing card copies | Another main card is picked |
| niri (26.04) | One card draws all | The showing card copies | It runs on and draws nothing until the card is back |
| Hyprland (Aquamarine 0.16.0) | One card draws all | The showing card copies. With NVIDIA drawing, "slow cpu copying" | Not supported |
| sway (wlroots 0.20.2) | One card draws all | The showing card copies the whole picture each time | The screens of the other cards go with it |
| Weston (16.0.2) | One card draws all | No copy: the other cards show its memory | Its code has no case for it |
| macOS on Intel | With an outer monitor the strong chip drives everything, [the built-in panel too](https://developer.apple.com/documentation/metal/assessing-multi-gpu-and-multi-display-setups-on-an-intel-based-mac) | Not needed, since the panel can be switched to either chip | |

Two things stand out. One drawing card with a copy by the showing card is the common way, and GNOME has had it since 2017. And it takes years to get right: GNOME's release notes name more than 20 later repairs and improvements of it. So the simplest form that works is worth a lot.

## What the drivers can and cannot do

These facts shaped the design. Each one says what Bach does about it.

**1. A monitor on the NVIDIA chip may show only half of the pictures.** It happens when the other chip draws and the NVIDIA chip only copies and shows. Users report it for GNOME, KDE and COSMIC ([NVIDIA's forum](https://forums.developer.nvidia.com/t/nvidia-please-get-it-together-with-external-monitors-on-wayland/301684), [KDE](https://bugs.kde.org/show_bug.cgi?id=452219), [COSMIC](https://github.com/pop-os/cosmic-comp/issues/1915)), and [NVIDIA's own report](https://github.com/NVIDIA/open-gpu-kernel-modules/issues/650) has been open since June 2024. NVIDIA's engineers explained it there: a chip with so little to do runs in a low power state. The word "this picture is on the screen" then arrives late, and the desktop just misses the next refresh. What they could reproduce themselves they call repaired in the drivers 575 and 580. People went on reporting it there in 2026. In September one wrote that it was gone, and others did not agree. In November somebody saw it in niri: 30 pictures a second in a window, and 60 when the window filled the screen. So the trouble is real, and its cause today is not known for sure. Four things have helped people: the NVIDIA chip draws everything, it is busy for another reason, the desktop draws one picture ahead, or the monitor waits for the picture (a variable refresh rate, which Bach cannot do yet). Drawing ahead brought a user of KDE from under 40 to over 50 pictures a second on a monitor of 60 Hz.
*Bach:* starts to draw as soon as the last picture is shown, while KDE starts late on purpose to save delay. So Bach leaves the chip more time. Whether that is enough is not known. Bach notes the time of each stage of a frame, so that the cause can be told.

**2. A call into a driver can take seconds.** A chip that sleeps has to wake up first, and whoever opens it waits. One user of KDE saw the desktop [stand still for about 12 seconds](https://forum.manjaro.org/t/kwin-wayland-main-thread-hangs-12s-on-amd-hybrid-gpu-rog-g14-kwin-trying-to-open-d3cold-dgpu/186640) and traced it to KWin opening the sleeping AMD chip. NVIDIA's driver holds some requests for up to 3 seconds for each of its screens when its own notice does not come, and Bach's first request to a card is one of those. NVIDIA's OpenGL also waits at moments where other drivers do not ([KDE](https://bugs.kde.org/show_bug.cgi?id=452219), [GNOME](https://phoronix.com/news/gnome-mutter-50.rc)).
*Bach:* makes no call into the driver of a showing card on its main loop. A thread for each showing card does it.

**3. NVIDIA's OpenGL cannot draw into a plain picture,** the only kind that every other card can read ([a KWin developer](https://zamundaaa.github.io/wayland/2026/12/18/fixing-multi-gpu-2.html), sixth footnote). So "Intel draws, NVIDIA copies" works, and "NVIDIA draws, Intel copies" does not without a detour.
*Bach:* asks each card what it can do and goes by the answer, not by the maker. In that direction the processor carries the picture over. A faster way is listed under "What comes after".

**4. Most cards with memory of their own cannot show what lies elsewhere.** AMD's driver refuses such a picture for them ("Cannot create framebuffer from imported dma_buf"). NVIDIA's takes it and then refuses the frame. AMD's built-in chip shows only pictures of another AMD chip. Intel's built-in chip takes them from anywhere when their layout suits.
*Bach:* always copies into memory of the showing card. That also keeps the last picture on the screen while the drawing card is in trouble.

**5. Only the plain layout is common to all makers, and even that has a catch.** The length of a row must suit both cards, and the kernel's rules for sharing leave [such limits out](https://docs.kernel.org/userspace-api/dma-buf-alloc-exchange.html). AMD's driver makes plain pictures with rows in steps of 256 bytes. A monitor with 3440 pixels in a row has 13,760 bytes, which is no such step.
*Bach:* makes the rows of a shared picture as long as the next step of 256 bytes, never passes on a picture whose layout is not named, and tries the real size before it relies on it.

**6. Small mistakes here have frozen other desktops.** KWin 6.7.0 let go of pictures too early, and NVIDIA's chip [stopped with a memory fault](https://bugs.kde.org/show_bug.cgi?id=521727). KWin 6.6.0 to 6.6.4 tried copies in a format the card does not take, and the monitor [crawled](https://bugs.kde.org/show_bug.cgi?id=517987). GNOME found that taking over the shared picture anew for each frame was [the dearest part of the copy](https://gitlab.gnome.org/GNOME/mutter/-/merge_requests/4027). Some drivers accept a picture and then show black.
*Bach:* keeps the shared picture for as long as the screen has its mode, and writes to no picture that a card may still read. The first copy on each screen is a test picture in the true size and format, and Bach checks some of its dots.

**7. Pulling the plug can stop the kernel.** NVIDIA's driver [crashed](https://forums.developer.nvidia.com/t/kernel-null-pointer-dereference-in-nvidia-modeset-during-thunderbolt-dock-disconnect/359280) when a dock with two monitors was unplugged, and the whole computer stood still. Newer drivers have that repaired. With driver 610 a monitor that was unplugged and plugged in again [no longer finished its pictures](https://forum.manjaro.org/t/nvidia-610-57-04-regression-external-hdmi-display-becomes-non-interactive-after-hotplug-on-amd-nvidia-prime-laptop/189750) on a laptop.
*Bach:* can do nothing about the first. The second is a screen that stalls, which Bach has rules for (ADR 0101). They now count for each card alone.

**8. It is easy to keep the second chip awake.** With AMD's driver and with nouveau every request wakes it, and so does every look at its sockets. Bach looks every 5 seconds. NVIDIA's driver lets the chip sleep once none of its screens is lit and no picture in its memory is open to the processor. It can do so from Turing on, and Turing itself needs [an option of the driver](https://download.nvidia.com/XFree86/Linux-x86_64/610.43.02/README/dynamicpowermanagement.html). One user of GNOME saw the chip [stay awake until the next start](https://forums.developer.nvidia.com/t/wayland-on-hybrid-laptop-gpu-will-not-suspend-after-unplugging-hdmi/346106) after the monitor was unplugged.
*Bach:* has a second card open only while a monitor hangs on it. Before and after that it reads what the kernel knows about its sockets from `/sys`, which wakes nothing.

**9. A chip that sleeps may not notice a new monitor.** "When it's powered down, hotplug interrupts won't work because the entire GPU is powered off", says [the maintainer of AMD's driver](https://lists.freedesktop.org/archives/amd-gfx/2021-May/062945.html). On some laptops the firmware tells the kernel, which then wakes the chip. On others nothing happens: [a monitor in the HDMI socket](https://discuss.cachyos.org/t/amd-hybrid-graphics-hdmi-hot-plug-does-not-wake-suspended-rx-6800s-on-asus-g14/34811) stays dark in KDE until some program uses the chip.
*Bach:* cannot know that somebody plugged something in, and it does not wake the chip every few seconds to find out. It looks at every card when somebody opens the page of the monitors in the settings window, which is what people do when a monitor stays dark.

**10. A second graphics library in the same process is a second thing that can crash or hang.** Hyprland [ended inside the graphics library](https://forum.hypr.land/t/hyprland-crash-on-egpu-disconnect-with-monitor-plugged-in/134) when a card in a box outside was unplugged. Users of GNOME [saw the desktop stand still](https://forums.developer.nvidia.com/t/eglswapbuffers-deadlock-in-libegl-nvidia-so-595-58-03-lost-wakeup-due-to-toctou-on-internal-flag/366254) inside NVIDIA's library while the card had nothing to do.
*Bach:* cannot rule out the crash, and a thread does not help against it. The processor's way loads no second graphics library at all. A process of its own for the second card is weighed under "Alternatives considered". A hang stops only the copying, because that gets a thread of its own.

**11. The picture that the firmware left is a card too.** Until the real driver is there, the kernel offers that picture as a simple graphics device (`simpledrm`). NVIDIA [says](https://download.nvidia.com/XFree86/Linux-x86_64/610.43.02/README/wayland-issues.html) that its driver and this one can stand side by side for the same monitor, and that the result can be a black or flickering screen.
*Bach:* uses such a device only while no other card has a monitor. As soon as one has, Bach lets go of it and does not wait for the kernel to take it away.

## Proposed design

### Which cards are open

- **The drawing card** is open all the time, as today. Its screens light first.
- **Another card is open only while a monitor hangs on it.** Bach opens it and looks for itself when the kernel says that a monitor is connected there, when it does not know, or when it sends word of a change. When Bach finds nothing, it closes the card again. So on a laptop without an outer monitor Bach never keeps the strong chip awake.
- **The same answer wakes no card twice.** Some sockets never say more than "unknown", and some drivers send word of a change whenever they are opened. So word that comes during a look leads to one more look, and not to a third. After that Bach opens the card again only when `/sys` says something else than before, or when a person asks. Left out: a monitor that is plugged in during the second look, into a socket that always says "unknown". It lights when somebody opens the page of the monitors.
- **Bach also looks at every card once** after the computer slept, when somebody opens the page of the monitors in the settings window, and at `bachctl output retry`.
- **Waking comes before opening.** The seat hands a card to the main loop only, and that call waits while a chip wakes up. So the thread of the card wakes the chip first, for example by opening its render node, which needs no seat. Only then does the main loop ask the seat. This call and the one that gives the card back are the only ones in which the main loop could still wait for a second card. ADR 0753 measures them.
- At most 4 cards are open. One that Bach cannot use stays dark, and `bachctl status` says why.
- **With `--safe-mode` Bach uses one card only,** the first one in the list below that has a monitor. It draws and shows. The others stay closed, whatever is plugged in. That is the way out when a second card does harm.

Left out: when a monitor is connected and the screens were switched off, the chip may stay awake. AMD's driver does not let it sleep then in any desktop.

### Who draws

One card draws every screen. Bach goes through this list from the top and takes the first card that can draw with its graphics hardware:

1. the card that the setting names,
2. the card on which a built-in panel is connected (some laptops have a socket for the panel on both chips, and only one of them is in use),
3. the cards with a monitor, and among them first the one that the computer's firmware started with,
4. the others, in a fixed order.

When none can, or with `--draw cpu`, the processor draws every screen, as today.

- **The choice is made when Bach starts, and again only when the drawing card is lost.** A card that appears later shows pictures. It takes the drawing over only when no card draws, because none could until then.
- **A card with a monitor comes before one without.** Many desktop computers have a graphics chip in the processor on which no monitor hangs. It must not draw for the card in the slot.
- **The panel counts also when the lid is closed.** When a laptop starts at a desk with its lid closed, the card of the monitors could draw, and every copy would be saved. But the choice holds until the next login. On the way home that chip would stay awake and empty the battery, and a hang of its driver would stop everything. Whoever always works at the desk sets the card.
- The drivers of two cards load side by side. If there is no built-in panel yet and the card that the firmware used has no driver yet, Bach waits for it at most 2 seconds. Otherwise chance would decide which chip draws until the next login.
- **The setting** is one line in `config.kdl`, `drawing-card "0000:01:00.0"`, with the address that `bachctl status` shows. Without it, or with `auto`, the list above counts. It counts from the next start of Bach, because apps hold pictures that only the card of today can read. A card that is not there or cannot draw is skipped, and `bachctl status` says so. Safe mode ignores the line.

Who sets it? Somebody who plays games on a monitor of the NVIDIA chip, or whose monitor there is not smooth. Then that chip draws everything. The laptop uses more power, and when that chip's driver hangs, the whole desktop stands still and not only its monitors.

### The choice can be swapped

Which way is the best is not known before it is measured. So it must be cheap to try another one.

- **Who draws is asked for each screen, and nothing outside the drawing may count on one answer for all of them.** Drawing and showing are work that is done for a screen, and not two kinds of cards. This is a rule, and ADR 0752 adds it to the invariants. Bach is close to it: since ADR 0111 the card can draw one screen and the processor the next. Four places still count on one drawing card: the formats that apps are offered, the test whether an app's picture can be read, the kept pictures of windows that close or change their size, and the word to an app that its picture is free again (ADR 0708). They get the cards that draw as a list, which has one entry for now. Waiting until several cards have read a picture is left for way B.
- **One function answers.** It is a pure one in `bach-model`. It knows the cards, what they can do, what hangs on them and what the person has set. For each screen it says which card draws it, whether the showing card may copy the picture or the processor carries it, and whether Bach draws one picture ahead. For now every screen gets the same drawing card. To choose in another way is to write another such function.
- **Each answer can be forced when Bach starts:** the first one with the setting, the others with options of `bach --tty` beside `--draw`. They come with the step that brings the choice, and they are for trials, so that the same laptop can be measured both ways. `bachctl status` says what is forced.
- **The tests keep the rule true.** The simulation also runs with a function that lets each card draw its own screens, although nothing real can do that yet. What secretly counts on one drawing card in `bach-model` fails there. The four places in `bach-core` are not reached by it, so the review has to watch them until a second card can draw.
- **It is no plug-in system.** Bach has one such function. A second one is there only while the two are compared.

What the rule cannot do is make way B cheap, see "Alternatives considered". A second place to draw, with the pictures of the windows on both cards, stays the largest piece of that work. But nothing else has to change for it.

### One desktop from several cards

- **Each card gets its own hardware model** (`Model` in `bach-model`): what was seen on its sockets, its reset, its one change at a time, its retries and pauses, and its own generation number, as ADR 0011 rule 7 says. There are several of them now.
- **Everything above it stays one:** which monitor is which, the places, the arrangement, profiles, the main screen, mirrors. So a mirror can copy a monitor of another card, and a profile holds the monitors of both.
- **The desktop is made from what each card last saw.** Today `Driver` takes one look as the whole truth and drops every monitor that is not in it. From now on a new look replaces only what that card saw before. Bach never waits until all cards have answered.
- **A socket is known by its card and its number.** Two cards can both have a socket 42. Today the number alone is the key.
- **Every order and every answer carries the generation of its card.** It goes up whenever the card is taken anew: after it was pulled out, after a change of consoles and after a sleep. So an order from before shows nothing, and an answer from before changes nothing. The drawing has a generation too. It goes up when another card draws or when the drawing is set up anew, and each finished picture carries it. So a late "this picture is free" from before frees nothing.
- While a monitor switches, its card takes no other request (ADR 0115, 0116). The other cards go on.
- **A name such as `port:HDMI-A-1` in the settings needs a longer form.** It is for the few monitors that do not say who they are. The kernel counts the sockets of all cards together, in the order in which their drivers load, so the same socket can be `HDMI-A-2` after the next start. ADR 0059 rule 6 left a longer form for this day. It names the card by its address, and the socket by its place among the sockets of its kind on that card.

### A thread for each showing card

Everything that Bach asks the kernel about a showing card is done by one thread: waking it, looking at its sockets, switching screens on and off, handing frames over. It also does the processor's copying. The main loop sends it short orders and hears short answers. It never waits for one.

- **The model already gives commands and takes what happened as events.** Today `Driver` calls the card and hands the model the answer in the same breath. For a showing card it hands the command to the thread, and the answer comes later. This is the largest change of step 2.
- **One change at a time.** The model gives up on a command after one second today, and tries again. But a second reset must not start while the first one is still inside the driver. So a showing card gets no new command before the last one is answered.
- **A thread that does not answer is left alone.** After 10 seconds Bach takes its card as gone: its monitors leave the desktop, and their windows go to other screens. Bach never waits for the end of such a thread, and it starts no second one for that card while the first still hangs. When the thread answers after all, the card is taken anew, as if it had been plugged in again. A chip that is still waking up has no monitor on the desktop yet, so it may take as long as it needs.
- **When the card copies, its graphics library gets a thread of its own,** from step 3 on. This copying thread alone loads the library and copies. It also makes the buffers, keeps them and frees them, because all of that goes through the library. The card's thread knows them only by the kernel's number, so it calls nothing but the kernel, and the black picture waits for no cleaning up. When the library hangs by itself (fact 10), the card's thread still answers: it goes on with the processor's copy, and it can show black when the session locks. A copying thread that hangs is left alone and not replaced. No monitor waits for the library either: the processor carries until the copying thread has its buffers and its test picture is right.
- **A Bach with a thread that hangs inside the kernel goes on, but it may not be able to end.** The kernel keeps a program until its last thread has come back, and some waits inside a driver cannot be broken off. That goes for both threads of a card. greetd, the service behind Bach's login screen, waits without a limit for the end of a session. So after a logout the login screen may not come back, and then only a restart of the computer helps. At the login it is milder: greetd waits some seconds for the login screen to end and then starts the desktop without it.
- **The lock and the seat are no orders.** Whether the session is locked, and whether Bach holds the screens, are two facts that each thread can see at any time. It looks at them before it hands anything to the kernel, and again after each call that may have waited. So they reach a thread that is busy with something else. At the same moments it compares the clocks, as Bach does today before each frame, because a computer can sleep without a word to anybody (ADR 0394). After such a sleep it shows nothing before the main loop has spoken.
- **Nothing can pile up.** There is room for one frame for each screen and for one change for each card, and several wishes to look again become one. Neither side waits for room on the other side.
- **A change of consoles waits for no thread.** The sleep of the computer waits by the rules of ADR 0394, now for all cards together, and at most 4.5 seconds. The main loop goes on meanwhile.
- The drawing card and its own screens stay on the main loop, as today. Its trouble stops the desktop as it does now.

### How a picture gets to another card

Each screen on a showing card has one **finished picture**, which the drawing card keeps up to date. A frame goes like this:

1. The drawing card draws the part that changed into the finished picture (ADR 0411), exactly as it draws for its own screens. The pointer, blurs, the turn and the scale are in it. When the processor is to carry the picture, the card also hands that part out into main memory, where the whole picture of the screen is kept. Bach can already do that without waiting, for screenshots and recorders (ADR 0351).
2. The main loop hears when that is done. It is woken by the card's own sign for it. Where a driver has no such sign, as Mesa's software renderer in a VM, Bach goes on looking every millisecond, as today.
3. The thread of the showing card gets the order to show the picture. It brings its next buffer up to date, in one of two ways:
   - **The processor carries.** The thread writes what the buffer lacks from main memory into it. It is a plain buffer of the showing card, the kind that Bach fills when it draws with the processor.
   - **The card copies.** On the word of the copying thread, the showing card reads what the buffer lacks from the finished picture and writes it into its own memory.
4. When the copy is done, the card's thread hands the buffer to the kernel and tells the main loop that the finished picture is free again. That a copy by the card is done, it hears from the copying thread.
5. When the kernel says that the buffer is on the screen, the next frame of that screen may begin.

For each buffer the thread remembers, as one rectangle, what changed since it was filled. That is more than the newest change, because the buffers take turns. So a frame that was left out loses nothing.

**No card ever waits for another.** It would be a little faster to hand the showing card a sign of the drawing card to wait for, as GNOME does for a showing NVIDIA card. But then work that hangs on one card would also hang on the other. Bach's loop stands between them instead: it gives the order only when the drawing is done. That costs one more wake-up for each frame.

**Both ends of a copy are left alone until it is done.** No picture is written while a card may still read it, and no buffer is used again while a card may still write into it. When a copy by the card is not done after one second, Bach lets go of both, gives the screen new ones and begins with a whole picture. From then on the processor carries. It makes no difference whether the card hangs or its library, because the processor's way needs neither. The card copies again only when it was taken anew and the copying thread has come back. Before that there is no second try. Each copy has a number, and after that one second it counts for nothing: a late answer shows no picture and only frees what belonged to that copy.

**Apps notice nothing.** A screen whose picture the processor carries is still drawn by a card. Today Bach stops offering the card's pictures to all apps as soon as any screen is filled by the processor (ADR 0245). That rule must look at who draws, not at how the picture gets across. Otherwise a second monitor would slow down every app.

**What it costs.** A whole picture of a 4K monitor is 33 MB, of a 1440p monitor 15 MB, of a 1080p monitor 8 MB. It crosses the connection between the cards once. A chip with little to do slows this connection down to save power ("may be reduced when the GPU is not in use", [NVIDIA](https://docs.nvidia.com/deploy/nvidia-smi/index.html.md)). At the slowest speed that is at most 4 GB a second over 16 lanes and 2 GB a second over 8. A whole 4K picture then takes 8 or 16 ms, and a refresh at 60 Hz lasts 17 ms. That is why only the changed part is copied. A screen on which nothing moves costs next to nothing, as today (ADR 0410).

### The lock

A screen that keeps its last picture keeps showing your mail. So the lock must reach every card by itself.

- **When the session locks, each thread shows black as soon as its card takes a request,** from a picture that it made when the screen was lit. For that it needs neither the drawing card nor a graphics library, only the kernel. At a lock one refusal is enough: when the kernel does not take the black picture, Bach switches the screen off at once, and ADR 0107 rules only the tries to light it again. Only while a monitor switches does its card take nothing else, for at most 5 seconds (ADR 0115). The picture of the lock follows in the usual way.
- **Each picture carries the number of the lock under which it was drawn,** as today (ADR 0173). A thread throws away what was drawn before the lock. A screen that is lit while the session is locked starts with black.
- **The lock program hears `locked` only when no screen of any card can still show the desktop.** Each card must pass the test that Bach's one card has to pass today (ADR 0173 rule 4): Bach holds it, no reset of it is waiting, and for each of its screens it has said that the black picture or the lock is shown, or that the screen is dark. That goes also for screens that are just being lit, switched or brought back, because a picture of the desktop may already be on its way to them.
- **One case is left: the kernel does not answer the card's thread,** because the driver hangs there, or it refuses everything. Then no program can take the picture off that card's monitors, whatever desktop runs and whichever card drew it. Bach does not say `locked` then. Keyboard and mouse go to the lock all the same, and `bachctl status` and the log name the monitor. For the lock such a monitor counts until its card answers, or until the kernel says that it is unplugged, also when it has left the desktop.
- **That case is easier to miss than today.** With one card such a hang stops the whole desktop, and nobody overlooks that. With two, the rest goes on and locks. Somebody may walk away while the monitor beside the laptop still shows their mail. So the lock screen itself says it when a monitor is not covered after 5 seconds: "One monitor may still show your windows. Switch it off." It hears that from Bach as a new word of its contract. A lock program that does not know the word passes over it, as that contract asks for.
- **The right password opens the session also then,** because Bach's guard checks it and does not wait for `locked`. That holds for Bach's own lock and for every other program that leaves the password to the guard. One that checks it itself may wait: `swaylock`, started by hand, opens nothing before it heard `locked`. Then `bachctl lock take` on another console brings the lock of the settings, or Bach's own.
- **When it is the drawing card that hangs,** the whole desktop stands still, as today. Nobody can use the session then, and it cannot be locked either.
- **A sleep that nobody announced** stays as ADR 0394 left it. The old picture can show for a moment at the wake-up, now on the screens of every card.

### Late pictures

- ADR 0294 leaves effects out when frames are late. For a screen on a showing card it looks at when the drawing was done, not at when the picture was shown. What happens after the drawing is not the fault of a shadow.
- Bach counts the refreshes that showed no new picture, for each screen (ADR 0300). For a showing card it also notes the time of each stage: last picture shown, word of it heard, drawing done, copy done. `bachctl status` shows how long each takes on average. So a report from a stranger's laptop says where the time goes.
- **If too many refreshes are missed,** Bach draws one picture ahead on those screens. That is a small change: the next frame begins when the last one is copied, and not only when it is shown. It needs one more buffer on the showing card. Pictures there are then up to one refresh older, 17 ms at 60 Hz. This is built only if the measurement asks for it.

### When something goes wrong

The rules that Bach has for its one card (ADR 0041, 0101, 0107, 0111) hold for each card alone.

- **A showing card is pulled out:** its monitors are gone, as if their cables had been pulled. Windows go where the main screen says (RFC 0057). Nothing else changes.
- **The driver of a showing card restarts:** the processor carries until the card is taken anew. Its screens stay lit, because they show memory that the kernel holds.
- **The driver of the drawing card restarts:** Bach sets its drawing up anew, as today. The screens of the other cards keep their last picture meanwhile, or black when the session is locked.
- **The drawing card is pulled out:** the next card in the list draws, or else the processor. The thread of that card gives it back first, so that it never has two owners. A card whose thread hangs is skipped. Then the card is taken anew, as at a start, and its monitors go dark for a moment. Every other showing card begins again with a whole picture.
- **For the apps** the rules hold that Bach has today when one card takes the place of another (ADR 0041, 0708). Apps that drew with the lost card have lost their own drawing. Whether they recover is up to them.
- **The lost card comes back:** it shows its screens again. It draws again only at the next start of Bach, or when no card draws, so that nothing moves twice.

### What apps are told

Nothing new. Apps hear of the drawing card alone, as today (`zwp_linux_dmabuf_v1`, `wp_linux_drm_syncobj_manager_v1`). So only one card ever reads what an app made, and a window looks the same and costs the same on every screen. A recorder gets each screen from the drawing card, whichever card shows it (ADR 0351, 0352).

### What people and programs see

- `bachctl status` has a line for each card: its address and name, whether it draws, how many screens it shows, and how the pictures get there. An example:

  ```text
  graphics card: 0000:00:02.0, Intel; draws every screen, shows 1
  graphics card: 0000:01:00.0, NVIDIA; shows 2, the processor carries their pictures
  ```

- The state of `bach-control 1` gets a list `cards`, and each monitor says which one it hangs on. The settings window gets a request that makes Bach look at every card. All of this is added to what is there, so the version stays 1 (RFC 0056).
- `bachctl doctor` says when a monitor is connected to a card that Bach cannot drive, and why.
- The login screen lights the monitors of every card too, because it runs on the same code (ADR 0596). It reads no person's settings, so there the list decides which card draws.

### Virtual and remote screens

Virtual screens, and sessions that are used from another computer, are planned after this. They have no part in these steps. Still, they decide between some of the ways, so this is what they need:

- **A virtual screen is not a card.** It has no socket, no reset and no refresh of its own, so it gets no hardware model. It joins the desktop beside the screens of the cards. That the desktop is put together from several sources is what step 1 brings for it.
- **Who draws it is clear with one drawing card.** If each card drew its own screens, somebody would have to decide that for each virtual screen, and a window that moves between a real and a virtual one could change cards. The function that chooses is asked for a virtual screen as for any other.
- **Drawing and showing become two lives.** Today one object holds a card's sockets and its drawing, and both end together. A session without any monitor needs only the drawing, and it has to go on while another session has the monitors. So from step 2 on the two are kept apart. That the drawing may one day use the card without the seat, by its render node, is left for then.
- **The finished picture is the thing to hand on.** A showing card takes it today. A video encoder for a remote session wants the same: the picture, and word of when it is done. The encoder of the drawing card can read it without crossing to another card.
- **Each finished picture has one taker.** It is the card that shows the screen, or the encoder of a virtual one. A recorder gets a picture of its own, as today. So a slow network can never hold up a monitor, and Bach needs no rules for many readers of one picture.
- **A session in the background** takes the real monitors when somebody sits down and gives them back later. With two cards it takes and gives back both. One that cannot be taken must not hold up the other. And the lock has to cover the remote picture as well.
- Both plans change the same file, `adapter/driver.rs`, so they are not built at the same time.

## State ownership

| State | Owner | Who may change it |
|---|---|---|
| Which cards there are and which are open | `bach-core`, one list of at most 4 | The kernel's notices, the seat |
| What hangs on a card, its reset, its changes and retries | One `Model` in `bach-model` for each card, on the main loop | Answers of that card, with its generation number |
| Which monitor is which, places, arrangement, profiles, main screen | One for the whole desktop, above the cards | As today |
| Which card draws a screen, and how its picture may get to the monitor | One function in `bach-model` | It is asked at the start, when a screen lights, and when a card that draws is lost |
| The finished picture of a screen, and the one in main memory | The drawing side, on the main loop | Written by the drawing card, and only while nobody reads it |
| A showing card's screens, its plain buffers, its black picture | The thread of that card | Only that thread |
| Its graphics library and the buffers made with it, from step 3 on | The copying thread of that card | Only that thread. The card's thread knows the buffers by the kernel's number |
| Whether a card really copies, or the processor carries | The thread of that card | The test picture when it is taken, and the first failed copy |
| Whether the session is locked, and whether Bach holds the screens | The main loop. Each thread can see it at any time | The lock, the seat |
| Whether `locked` was said | The main loop | Each card's word that it is covered |

## Limits

- At most 4 open cards. A further one is left alone, and Bach says so.
- One finished picture and one black picture for each screen on a showing card.
- One thread for each showing card, and from step 3 on one copying thread beside it. A card whose thread hangs counts as open until that thread ends, also when the card is gone.
- One frame under way for each screen, and one change for each card.
- The wait for a late driver at the start: at most 2 seconds.
- A copy that is not done after one second counts as a fault of that card (ADR 0111 rule 7).
- An order that is not answered for 10 seconds makes the card count as gone. Only waking a chip and opening it may take longer.

## Failure scenarios and recovery

| What happens | What Bach does | What the person sees |
|---|---|---|
| The second card cannot copy | The processor carries | The monitor works. `bachctl status` says how |
| The second card cannot even take a plain buffer | Its monitors are not used | They stay dark. `bachctl status` and the doctor say why |
| A monitor is plugged into a sleeping chip, and the kernel tells | The thread wakes the chip, and Bach looks and lights it | The monitor lights a moment later. Nothing else stands still |
| The same, and the kernel does not notice | Nothing, until somebody opens the page of the monitors in the settings window | The monitor stays dark until then, as in other desktops |
| A monitor on the second card stops finishing its frames | That screen is switched off and lit again, less and less often (ADR 0101) | Only that monitor blinks |
| The second card's thread gets no answer, because the driver hangs inside the kernel | After 10 seconds the card counts as gone | That monitor stands still, and its windows move to the others. After a logout the login screen may not come back before a restart of the computer |
| The second card's driver restarts, its copying thread hangs, or a copy by the card is never done | The processor carries from then on | A short stop on that monitor |
| The drawing card's driver restarts | The drawing is set up anew (ADR 0111) | All screens stand still for a moment |
| The drawing card's driver restarts twice in a minute | The processor draws every screen, as today | Everything is slower, and windows of some apps stay empty until they start again |
| The drawing card's driver or its graphics library hangs inside a call | Nothing can be done from within Bach | The desktop stands still, as today, and cannot be locked |
| The drawing card is pulled out | The thread of the next card gives it back, and that card draws | The other monitors go dark for a moment. Apps of the lost card may end |
| The same, and the thread of the next card hangs | That card is skipped. The one after it draws, or the processor | The monitors of the card that hangs stand still |
| The card named in the setting is missing | The list goes on | The line in `bachctl status` |
| The session is locked while the drawing card is in trouble | Each showing card shows black by itself | Black, then the lock |
| The session is locked while the second card's thread gets no answer | Bach does not say `locked`, names the monitor, and Bach's lock screen says it | That monitor may go on showing its last picture |
| The session is locked while only its copying thread hangs | The card's thread shows black | Black, then the lock |
| The computer goes to sleep while the second card does not answer | The sleep waits at most 4.5 seconds, as today (ADR 0394) | `bachctl status` says that a monitor may have shown the open session |
| The session is away at another console | Every card is left alone, each comes back by itself | As today |
| The computer sleeps and wakes | Each card is reset for itself, and every picture is made anew. No card waits for another | The built-in panel does not wait for the second chip |

## Security considerations

- **The lock** is the one place where this design could lose something that holds today. See "The lock". The tests for it, T15 to T18, must pass before step 2 is released, and again before step 3 is.
- A finished picture holds what is on a screen. Only Bach holds it. Programs that Bach starts inherit no such handle (ADR 0191).
- What an app hands over is read only by the drawing card's driver. The second driver sees nothing but Bach's own finished pictures. So it adds nothing that a hostile app could attack.
- The black box counts cards as "card 1" and "card 2" and holds no names of them.
- Whether the thread reads the drawing card's memory directly, which needs new `unsafe` code, or gets a copy of the part, is decided in ADR 0753.

## Affected invariants

- **New:** who draws is asked for each screen, and nothing outside the drawing counts on one answer for all of them. See "The choice can be swapped".
- **ADR 0011 rule 7:** "By default each screen is drawn by the GPU it is plugged into" becomes "One card draws every screen, and the others show a copy in memory of their own". The reason given there was that losing one card should not darken the screens of another. That still holds for every card but the drawing one. When that one goes, the others go dark for a moment and are then drawn by another card. The rest of the rule stays.
- **ADR 0041:** Bach drives every card of its seat on which a monitor hangs. What it says about a card that comes or goes holds for each.
- **ADR 0111:** its last open point, drawing across two cards, is settled here.
- **ADR 0245:** app pictures are offered as long as a card draws, however the pictures get to the other cards.
- **ADR 0294 rules 1 and 5:** see "Late pictures".
- **INV-02, INV-03, INV-05:** each card has one model and one generation number, and an answer changes only its own card.
- **INV-06:** an error of a second card never ends the drawing of the first.
- **INV-12:** each card has its own gate beside the shared one.
- **INV-13:** the lock covers the screens of all cards.

## Alternatives considered

Three questions decide the design. They can be answered one by one.

### Question 1: who draws a screen?

| | New code (guess) | Game on the strong chip, monitor on that chip | Windows and Bach's own animations, monitor on the second card | Load of the small chip | Virtual and remote screens |
|---|---|---|---|---|---|
| **A. One card draws all** (chosen) | Least | Its picture crosses twice, or never when the strong chip draws | One copy of what changes on the screen | It draws every screen | One clear answer |
| **B. Each card draws its own** | Much more | Never | One copy of what changes in each window. Animations need none | It draws only its own | Each needs a card |
| **C. Chosen for each screen and frame** | Most | Never | The better of A and B, if Bach chooses well | In between | As B |
| **D. The processor draws the second card's screens** | Least | Not shown there | Slow, and windows drawn by a card are missing | It draws only its own | No help |
| **E. The strong chip draws all as soon as a monitor hangs on it** | As A, and a change while Bach runs | Never | None for that monitor, one for the built-in panel | None | As A |

**B. Each card draws its own screens.** This is the strongest other way. ADR 0011 had it as its rule, and KDE is changing to it. Much speaks for it:

- A game that draws with the strong chip reaches the monitor there without a detour.
- The work is shared. With A the small chip draws every dot of every monitor. Two 4K monitors with much movement can be too much for it.
- Once a card has the pictures of the windows, sliding them, the overview and the pointer need no copy at all.
- When one card is lost, the other goes on drawing what it has. With A the drawing has to move first, which takes a moment.

What speaks against it, for Bach and now:

- **Most windows lie on the wrong card.** Apps draw with one card, and nearly all take the one that Bach names. Their pictures lie there in a layout that the other card cannot read. So each window, menu and video on the other monitor needs a copy of its own, with a life of its own, and an app may draw again only when every card has finished reading. One finished picture becomes dozens.
- **All looks have to work on every card:** rounded corners, blurs, kept pictures of windows that close, recordings. KWin's developer describes [how much had to change for that](https://zamundaaa.github.io/wayland/2026/12/18/fixing-multi-gpu-2.html) in KDE.
- **The gain for games, the loudest reason, is not to be had yet.** The app's picture must arrive in a form that the strong chip reads at full speed, and Bach must still be able to draw it with the other card, for a recording or when the window moves. Telling apps about both cards at once takes the sixth version of `linux-dmabuf`. Mesa has it since November 2026 (26.3), NVIDIA's driver and Xwayland do not have it in a release yet. Bach speaks the fifth.

So B is not refused. It can come later and screen by screen, chosen once when a screen lights. What this RFC builds would stay: the models, the threads, the lock, the chips that sleep, and a thread that does not ask where its finished picture comes from. What would be missing is a second place to draw, and the windows' pictures on the second card. One drawing card stays in any case, as the way to fall back on.

**C. Chosen for each screen and frame,** as COSMIC does. In theory it is the best of both. But the choice changes whenever a menu opens or a window crosses the edge, and each change costs new copies. It needs the code of both A and B.

**D. The processor draws the second card's screens.** Bach has that code: a screen for which the card's buffers fail is drawn that way. But the processor cannot read what apps drew with a card, so Chrome or kitty would be missing there, and Bach would have to stop offering such pictures to every app (ADR 0245). Carrying the finished picture over costs about the same and shows everything.

**E. The strong chip takes over when a monitor is plugged in,** as macOS did. That is the smoothest for outer monitors. On Linux apps do not follow such a change: they hold pictures that the other chip cannot read, and most of them would show nothing until they draw again or start again. Choosing the strong chip at the start, with the setting, is the part of it that works.

**When a driver hangs inside the kernel.** Only the card that a monitor is plugged into can change the picture there, whoever drew it. So with each of these ways such a monitor keeps its last picture, also at a lock. What differs is how much stops besides. When the card that draws everything hangs, everything stops. That is the weakest point of A. It speaks for the card of the built-in panel: a hang of the second chip then costs only the monitors on it.

**Nothing in Bach.** Some laptops have a switch in the firmware for "discrete graphics only", and on some one of the USB-C sockets hangs on the processor's chip. Both are good advice for somebody in trouble, and no answer for everybody else.

**One Bach for each card.** Then no window could go from one monitor to the other.

### Question 2: how does the picture get across?

| | Works with | What speaks against it |
|---|---|---|
| **The processor carries** (step 2, and to fall back on) | Every drawing card, and every showing card that takes plain buffers | At 4K and 60 Hz with everything moving, the processor reads 2 GB a second and writes as much |
| **The showing card copies** (step 3) | Every drawing card except NVIDIA's own driver, and every showing card with a usable driver | Facts 1 and 10 |
| The showing card shows the memory of the drawing card | Intel's built-in chip, and AMD's with another AMD chip | Fact 4. And when the drawing card goes, the picture goes with it |
| The drawing card writes into memory of the showing card | Cards whose memory is main memory, such as DisplayLink | Cards with memory of their own. AMD's driver moves a picture out of it when another card takes part, and cannot show it from there |

**Why the processor comes first.** It is the least code, loads no second graphics library, works with every pair of cards, and can be tested in a VM. It also keeps two questions apart: first whether Bach can live with two cards at all, then how fast the picture crosses. The copy runs in the thread of the showing card, so even a whole 4K picture holds up nothing else. Step 3 then has to prove that it is worth its code.

**Where the drawing card draws to.** The simplest is to draw straight into the plain picture that the other card reads. But a card draws more slowly into a plain picture than into one in its own layout. The other way is to draw as for its own screens and to copy the changed part out at the end. Step 3 tries the first and measures the second.

### Question 3: where does the work run?

- **In a thread for each showing card** (chosen). A driver that waits stops its own monitor and nothing else. GNOME, KDE and COSMIC also talk to the display hardware in threads. When the card copies, its graphics library gets a thread beside it. One thread for both would be less code, but then a hang in the library would keep the lock away from the monitor.
- **On Bach's main loop.** Less code at first, and it works as long as no call waits. But fact 2 says that calls do wait, for reasons that are part of normal use: a chip that wakes, a monitor that is switched on. Measuring a thousand quick calls does not show that the next one is quick. And the processor's copy of a 4K picture, about 10 ms (guess), would hold the other screens in every frame.
- **In a process for each showing card.** It alone protects Bach from a crash in the second graphics library (fact 10), and with it Bach could still end while a driver hangs inside the kernel. Android works like this: [the part that talks to the display hardware](https://source.android.com/docs/core/graphics/implement-hwc) is a process of its own. It needs a protocol, a start, an end, and rules for both sides, and it cannot cover a monitor whose driver hangs inside the kernel either. Too much for a first version. The threads hear orders and give answers, so they could move into a process later.

### Ready-made code

Smithay has a module for several cards (`renderer::multigpu`), which niri and COSMIC use. It wraps the renderer in a type of its own. Bach makes its own drawing context so that it survives a restart of the driver (ADR 0111), keeps its own store of pictures and has shaders of its own, and all of that would have to go through the wrapper. The module also lets one card wait for the other, and where that is not possible it holds the whole program until the picture is done. The copy that Bach needs is one picture drawn onto another, which Smithay's plain renderer can do.

## Test definitions

- T1. **Two cards in the simulation.** The fake backend gets a second card with the same socket numbers as the first. Every scenario of hotplug, sleep and console switch runs with the monitors spread over both.
- T2. **Random runs with two cards:** plug, unplug, lose, bring back and stall either one at any time. After each step the invariants hold for each card. No fault of one card resets the other or takes its answers, except that the next card is taken anew when the drawing card is lost.
- T3. One card never answers a look while monitors on the other are plugged and moved.
- T4. An answer from the old life of a card, after the card came back with the same numbers, changes nothing. An order that was not yet handed to the kernel when somebody changed the console shows nothing after the return, and a late answer to one that was confirms nothing. The same with a sleep, also with one that nobody announced.
- T5. Two monitors of the same make, one on each card, then one card gone: the other keeps its place. The same monitors after a start with the drivers loaded in the other order.
- T6. A mirror, a profile and the main screen over two cards, and the workspaces of a lost card go to the main screen.
- T7. **Who draws:** the list, a card with a monitor before one without, a panel under a closed lid, a setting for a card that is missing or cannot draw, no card that can draw, a card that appears in the first 2 seconds and one that appears later, the loss and the return of the drawing card, safe mode with the only monitor on the second card. **The drawing card is lost while the thread of the next one is inside a call:** no card ever has two owners, and a thread that hangs is skipped.
- T8. **Which cards are open:** a card without a monitor is closed and gets no request for a minute, also after a plug and an unplug, with a socket that always says "unknown", and with a driver that sends word of a change whenever it is opened. A monitor that is plugged in during the first look is found. One that nobody told of lights after the settings window asked. `simpledrm` gives way to a card with a monitor and not to one without.
- T9. **A thread that hangs** in each of its orders: the other card's screens miss no refresh, after 10 seconds the card counts as gone, except while it wakes up, and there is never a second thread for it, nor a second order while it hangs. A change of consoles does not wait for it, and a sleep at most 4.5 seconds.
- T10. **The finished picture, dot by dot,** on Mesa's software renderer: a screen drawn directly and the same one through the processor's way and through the card's way, with three buffers that take turns, changes in a different corner each time, and a frame that is left out. Also with a turned and a scaled screen and a row length that is no multiple of 256.
- T11. A copy that fails, one that never ends, a copying thread that hangs, also when the card is then taken anew, and a test picture that comes out black: the processor carries, Bach says so once, the other screens miss nothing.
- T12. Neither end of a copy is used while the copy is not done, nor ever again after it timed out: not the finished picture, and not the buffer that it went to. An answer that comes after the second, in the same life of the card, shows nothing. An answer about a picture of the old drawing card frees none of the new one.
- T13. A screen that the processor carries takes nothing from the apps: their card pictures go on being offered.
- T14. With one card: the same requests in the same order as before this RFC.
- T15. **Lock while the drawing card is restarting or gone:** each showing card shows black, and only then `locked` is sent.
- T16. **A copy from before the lock that is finished after it** is never shown.
- T17. **Lock while a screen is just being lit, switched or brought back,** with a picture of the desktop already handed to the kernel. And a screen that is first lit after the lock. In neither case is the desktop seen after `locked`.
- T18. **Lock while a showing card does not answer:** `locked` is not sent, keys go to the lock, the monitor is named, and the lock screen says it after 5 seconds. When the card answers while the session is still locked, it shows black and `locked` is sent. When the right password comes first, the session opens, and a late answer confirms neither that lock nor the next one. When the kernel refuses the black picture, the screen is switched off, and `locked` is sent once the card says that it is dark. When that fails too, it is not sent and the monitor is named. When only the copying thread hangs (step 3), the monitor shows black and `locked` is sent.
- T19. **In the VM,** two imaginary cards (VKMS can make several): both light, a window moves from one to the other, one card is switched off and on, and a recording and a lock work on both.
- T20. Planted bugs: the socket number used without its card, a look at one card that drops the monitors of the other, a stalled card that holds the other, the copy without the changed rectangle of an older buffer, the black picture left out at a lock, the drawing card of one screen taken for all in `bach-model`.
- T21. **Who draws is asked for each screen:** T1 to T3 and T6 also run with a choice in which each card draws its own screens.

What no test without hardware can show is checked by hand on a laptop with an Intel and an NVIDIA chip: see the next part.

## Acceptance criteria

On a laptop whose outer monitors hang on the second chip, with the driver's version written down:

- **All monitors light** at the login, after plugging and unplugging, after sleep and after a change of consoles.
- **Smooth enough:** while a picture moves steadily over a monitor of up to 60 Hz on the second chip for 60 seconds, at least 95 of 100 refreshes show a new picture, and no picture stands for longer than 100 ms. The trial writes down when each picture was shown, because Bach's own count leaves long gaps out. The same is measured for faster monitors and written down. Less there is a known limit that the documentation names, and no reason to hold the release.
- **That is the bar for the release and not the goal.** The goal is that nobody can tell on which card a monitor hangs: no more missed refreshes than when that card draws the monitor itself. So the trial also writes down the most refreshes missed in a row, and the times between two new pictures that 50, 95 and 99 of 100 stay below. The same laptop is measured once more with the other card drawing.
- **Compared:** the same laptop, monitor and driver with GNOME or niri, so that we know what is Bach's doing and what is the driver's.
- **The built-in panel does not suffer:** it misses no more refreshes than with the outer monitors unplugged, also while the second chip wakes up.
- **The lock covers all monitors** within a second, when none of them is just being switched.
- **The chip sleeps:** a minute after the last monitor on it is unplugged, while it draws nothing and no app uses it, the kernel calls it `suspended`. It stays so while the person works on the built-in panel.
- On a computer with one card, `scripts/compare.py` shows no difference from before.

## Implementation plan

Each step leaves Bach better than before. All of it together is perhaps 3,000 to 4,000 lines without tests, which is a guess. Each step is more than one pull request.

1. **ADR 0751: one hardware model for each card.** `Driver` holds several models, a socket is named by its card and its number, and the desktop is made from what each card last saw. The fake backend gets a second card. Nothing that a person notices.
2. **All monitors light.** This is the first release.
   - **ADR 0752: which cards are open, and which one draws.** The list, the function that chooses and its rule, `simpledrm`, safe mode, the chip that sleeps. The setting and the longer name of a socket come last in this step, because nothing waits for them.
   - **ADR 0753: a thread for each showing card, and the processor carries.** The orders and answers, the lock and its warning, the thread that hangs, the times of each stage in `bachctl status`.
3. **ADR 0754: the showing card copies.** The copying thread, the shared picture, the test picture, the fall back to step 2, and an option that forces either way. It is merged only if it takes clearly less of the processor or misses fewer refreshes than step 2 on a real laptop with a 4K monitor.

**Then the numbers decide.** If monitors up to 60 Hz stay below 95 of 100, or clearly behind what they reach when their own card draws, Bach draws one picture ahead (ADR 0755). If the small chip is too slow for all the monitors, the screen's own card has to draw (way B).

**What is tried beside step 1:** GNOME and niri on the laptop on which Bach will be measured, with its monitors and its driver. That says early whether fact 1 concerns this laptop at all.

## What comes after

None of this is decided. Each point says what it would give, what it costs and what has to be known first. I would take the first two next: they save work on every computer, also on one with a single card, and they need no second place to draw.

1. **The pointer as a layer of its own.** Every card can lay a small picture over the screen by itself. Then moving the mouse needs no drawing and no copy at all. On a second card that is worth more than on the first. To be known first: how recordings and turned screens get their pointer.
2. **Full-screen games and films straight to the monitor** (direct scanout). It saves the drawing of a whole picture for each frame, on one card already. It gives the most to games and needs care with the lock, with notifications and with the pointer, which the card has to show then.
3. **Telling apps about both cards** (`linux-dmabuf`, [version 6](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/268)). An app can then put its picture where the monitor can show it. With a graphics card in a box outside, a KWin developer saw a game go [from 27 to 50 pictures a second](https://zamundaaa.github.io/wayland/2026/07/31/fixing-multi-gpu.html), together with point 2. For laptops the developer guesses 5 to 10 %. To be known first: whether NVIDIA's driver and Xwayland take part.
4. **Letting the screen's own card draw** (way B), chosen once when the screen lights. It could also take away the weakness that one drawing card leaves, that every monitor stands still when it hangs. For that the drawing has to leave the main loop as well. To be known first: what KDE's change brings. Its beta is out in January.
5. **A faster way when the NVIDIA chip draws.** Either a copy with Vulkan, as KDE does, or a window surface of NVIDIA's library with a plain layout, [as GNOME does](https://gitlab.gnome.org/GNOME/mutter/-/merge_requests/4284). The first brings a second graphics interface into Bach. The second needs more `unsafe` code, and GNOME users have [reported a standstill](https://forums.developer.nvidia.com/t/eglswapbuffers-deadlock-in-libegl-nvidia-so-595-58-03-lost-wakeup-due-to-toctou-on-internal-flag/366254) inside that library's call. To be known first: how well the processor's way does on a built-in panel.
6. **Choosing the drawing card without a new login.** Useful for somebody who works with the lid closed at a desk and without a monitor on the way. To be known first: how many apps survive it.
7. **Choosing the card for an app,** in the launcher or with a window rule, instead of by hand with `prime-run`.
8. **Leaving a card alone,** for people who hand their second card to a virtual machine.
9. **A process of its own for each showing card,** if reports show crashes in the second graphics library, or drivers that hang inside the kernel.
10. **A promise for cards in a box outside and for DisplayLink docks.** It needs somebody with the hardware.
11. **Virtual screens, then remote sessions,** as described above.

## Open questions

None is left that has to be settled before the work begins. These five were open while the plan was discussed:

1. **Is one drawing card right, although KDE is leaving that way?** Yes, as the first step. The reasons stand under question 1, and the choice can be swapped later.
2. **Is step 2 released before step 3?** Yes. A monitor that works and costs some processor time is better than a dark one, and it shows early what goes wrong on real hardware.
3. **Does the setting take words such as `nvidia` too?** No, only the address. A word can mean two cards. One form is enough, and `bachctl status` shows it ready to copy.
4. **Are 95 of 100 refreshes and 100 ms the right bar?** For the release, yes. Everybody sees it when half of the refreshes are missed. Three in a second can be seen too, when a window is dragged, so the goal after the release is higher. See "Acceptance criteria".
5. **Does the lock screen say it in words when a monitor cannot be covered?** Yes. It costs a text in each language and a word in the contract with the lock program, and it is the only help there is.

Two things are left to the steps, because they need code: whether the thread reads the drawing card's memory directly or gets a copy of the part (ADR 0753), and where the drawing card draws to when the other card copies (ADR 0754).
