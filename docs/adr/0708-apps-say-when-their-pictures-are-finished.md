# 0708: Apps say themselves when their pictures are finished

Status: Accepted. Adds to 0244 and 0245.

## Context

An app that draws with the graphics card hands Bach its picture before the card has drawn it. Bach waits until the picture is finished, and asks the kernel about its file (ADR 0244). NVIDIA's driver does not tell the kernel, so the kernel says "finished" at once. ADR 0244 and 0245 knew that and left it for later.

On a computer with an NVIDIA card (RTX 3090), a video in Chromium jitters and blinks. Without the card (`--disable-gpu`) the same video is clean. A small program that drew for 16 ms showed that the file of its picture said "finished" from the start. The same program on an AMD card was told "not finished" until the drawing was done. So Bach can show pictures on NVIDIA that are half drawn.

Wayland has a protocol for this, `linux-drm-syncobj-v1`. With each picture the app names two points on timelines of the graphics card. The card reaches the first when it has drawn the picture. Bach lets the second be reached when it has read the picture for the last time, so that the app can draw into it again. Chromium 159 uses it without any setting where a compositor offers it. NVIDIA's drawing library, Mesa's Vulkan driver and Xwayland know it as well.

Smithay has code for this protocol. Read in its source at the revision Bach builds with:

- It gives a picture back when a newer commit takes its place in the queue or its surface goes. Bach may still show it then, or draw a window that closes slowly.
- When an app makes its synchronization object for a surface a second time, after it destroyed the first, the checks of the commits no longer run.
- A point can be made only by Smithay itself, with a real card. No test on a machine without a card could reach the code.

## Options considered

- **Wait for the card in Bach's own drawing** (`EGL_ANDROID_native_fence_sync` with a fence taken from the file of the picture). There is no fence in the file with NVIDIA's driver. Rejected.
- **Smithay's code with repairs around it.** The three points above lie inside it. Rejected.
- **Bach's own code for the three objects of the protocol**, as ADR 0244 did for `linux-dmabuf`, with the kernel behind a small interface that the tests can stand in for. Chosen.

## Decision

1. **Bach offers `wp_linux_drm_syncobj_manager_v1`** in version 1 together with pictures of the card (ADR 0245), when the kernel can wake Bach for a point and the card's drawing can hand out a fence. The line that says how many formats Bach takes also says whether apps can tell when a picture is finished. When the offer of pictures ends, this one ends too, and stays usable for 10 seconds for an app that was about to use it.
2. **A commit waits for the point its app named**, in the queue of ADR 0244 and by its rules: the window keeps what it showed, other windows go on, and there is no time limit. The kernel tells Bach through a file (`eventfd`) that the one `epoll` file of Bach watches. Bach never waits for the card itself. A picture with a point is not asked about its file as well.
3. **Bach reaches the second point when nothing of that commit is shown or waits any more**: a newer picture took its place on the screen or in the queue, the surface or its picture is gone, or the window that closed slowly was copied. This happens at the end of the turn of the main loop. The point gets a fence that the card reaches after everything Bach has asked it to draw until then, so Bach does not wait here either. An app that uses one timeline for several pictures knows that a later point stands for the earlier ones, as the protocol says.
4. **`wl_buffer.release` is sent as before.** The protocol leaves open whether it comes for such pictures.
5. **Mistakes cost the app its connection**, as the protocol says: a picture with one point only, points without a picture, points for a picture in shared memory, a second point that does not come after the first on the same timeline, two objects for one surface, a file that is no timeline. An app whose point the kernel refuses to watch while the card is there, because the file is no timeline after all or memory is short, loses its connection too: Bach could only guess when its picture is finished. Two imports of one timeline count as two timelines, because the kernel offers no plain way to compare them. An app that hides the wrong order of its points in this way harms only its own pictures.
6. **When the card is gone,** Bach has no screens (it draws with the CPU only on a card that is there). A picture whose point nobody can ask about waits, and Bach asks as soon as it drives a card again, also when it then draws with the CPU. The points Bach owes are kept, only the latest of each timeline, and reached when a card is back. When the new card knows no such points, the apps that wait for one lose their connection, because nobody could ever tell them. Points of an app that has left are dropped, so that its files do not stay open. A point that a card which is there cannot reach is tried again with the next turns of the main loop, 16 times at most. A turn in which the card gives Bach no fence counts as such a try. After the last one, and at once when the timeline turns out not to be one, the app loses its connection: it would wait for its picture for ever.
7. **Limits (ADR 0120):** an app may hold 1,024 timelines, two for each picture of the card it may hold. Each counts as one file, until Bach has let go of it. The object for a surface counts with the viewports, of which an app may now have 1,024 (before: 768). The file that tells of a point is covered by the one that each waiting commit counts for (ADR 0244).
8. **One `unsafe` call in a file of its own,** `backend/timelines.rs`. Bach puts a fence into a synchronization object of the kernel with `DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE` and the flag `IMPORT_SYNC_FILE`. The library `drm` has that call, but always names object 0, which the kernel refuses. The call is sound because the structure is laid out as in the kernel's `drm.h` (`repr(C)`, 32-bit handle, flags, file and padding, 16 bytes), the number of the call carries that size, the structure lives on the stack for the whole call and is written by the kernel only inside those 16 bytes, both files are borrowed and so stay open, and every value in it is a plain number, for which any bits are valid.

## Consequences

- Chromium and other apps that know the protocol show only finished pictures on NVIDIA. An app that does not know the protocol is as before: on NVIDIA its pictures count as finished at once.
- On AMD and Intel cards apps that know the protocol use it too. The result is the same as before, by another way.
- A window waits on NVIDIA now where it did not. A picture that takes the card long is shown later, and whole.
- An app that names a point and never lets the card reach it holds only its own window.
- Tests: `wayland/pointed.rs` over a real connection with a stand-in for the card: waiting, giving back when replaced, destroyed, given again, as part of a window, and with the card gone; each mistake; the counts; and 120 random apps, after which each picture must have been given back once, never while it was shown, and nothing may be left. `gliding/closing.rs` for the window that closes slowly.
- Two tests in `backend/timelines.rs` need a real card and are run by hand: `BACH_CARD=/dev/dri/renderD129 cargo test -p bach-core --lib timelines -- --ignored`. They passed on December 28, 2026, on an NVIDIA card and an AMD card: a point is told when it is reached and not before, and a point with Bach's fence was reached only when a drawing of about 250 ms was done.
- Chromium 159 was tried on the same day with Bach's server code and the NVIDIA card, without a screen. It named both points for every picture. A video of 60 pictures a second played for 14 seconds: 488 of 693 pictures were not finished when Chromium handed them over, half of those for more than 1 ms, some for 17 ms. Bach waited for each of them, and gave all but the shown one back. This was a program for one day and is not part of Bach.
- Not checked: Bach on the real screens with this. The software renderer of the VM test gives no fence (ADR 0111), so the protocol should not be offered there.

## In plain words

An app such as Chrome hands Bach its picture while the graphics card is still drawing it. Bach has to wait for the card. It asked the kernel, and with NVIDIA's driver the kernel always answered "it is finished". So Bach sometimes showed a picture that was half drawn. In a video that looks like blinking and jitter.

Now the app tells Bach itself how to know that a picture is finished, and Bach waits for exactly that. In return Bach tells the app when it has stopped looking at a picture, so that the app does not paint over it too early.

If an app takes long, only its own window waits. Apps that do not know this new way work as before.
