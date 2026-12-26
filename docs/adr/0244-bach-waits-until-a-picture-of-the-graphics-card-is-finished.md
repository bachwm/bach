# 0244: Bach waits until a picture of the graphics card is finished

Status: Accepted

## Context

Until now an app can give Bach a picture in one way only: it draws into shared memory, and Bach copies it. An app that draws with the graphics card (a browser, a video player, a game, kitty) has to copy its picture out of the card first, and Bach copies it in again. The apps of daily use should run well in Bach, and this is the next step of that list.

Wayland has a protocol for the direct way, `linux-dmabuf`. The app draws into memory of the graphics card and hands Bach a file for it. Nothing is copied. Two things about it are new for Bach.

- **The app hands over the picture before the card has drawn it.** The app sends its drawing commands to the card, and then tells Bach at once that the picture is ready. The card may need a few more milliseconds, or much longer when the drawing is heavy or the app has a mistake. If Bach draws with such a picture at once, the kernel makes Bach's own drawing wait for the app's. A screen's frame is then late because of one app. After one second Bach takes this for a broken driver and goes back to drawing with the CPU for good (ADR 0111).
- **Each picture holds up to four open files, and the app may destroy its side of it while Bach still shows it.** ADR 0120 and 0123 count what an app makes Bach hold, and this must be counted too.

Smithay, the library Bach is built on, has the protocol and a way to let a commit wait. Read in its source at the revision Bach builds with:

- Its list of the apps that listen for changed formats keeps an entry for every app that left without saying goodbye.
- It goes on with a picture of no width after it has told the app that this is an error, and adds an offset and a row length that an app chose without a check, which stops a debug build.
- Its offer is tied to the formats of the day it was made. When a graphics card goes and another comes (ADR 0041), a new offer is needed, and an app that still uses the old one is cut off if the old one is taken away.
- Commits that wait are kept in its queue for each app. ADR 0123 decided that this queue stays empty, because everything that waited until then could be joined by Bach itself. A window's commit cannot be joined: it carries sizes, answers and places that only Smithay reads.

This ADR is the first of two parts. It covers how Bach takes such pictures and when it shows them. Bach offers them to nobody yet: `bach-core` calls the new door only when the second part, which draws them, is there.

## Options considered

- **Draw with a picture as soon as the app hands it over.** That is what Bach would do with no further work, and what several compositors did for years. One slow app then delays every screen. Rejected.
- **Wait for each picture just before Bach draws a frame, and leave out what is not finished.** The window would vanish for that frame, or Bach would have to keep the older picture beside it and mix old sizes with new pictures. Rejected.
- **Let the commit wait until its pictures are finished, and keep showing what was there.** Everything a commit brings changes together, the app hears "shown" at the right moment, and no other app is held up. Smithay's queue does this in the right order. Chosen.
- **Smithay's own code for the protocol, with checks around it**, or **Bach's own code for the protocol's four objects.** The four points above each need something around Smithay's code, and two of them cannot be reached from outside. Bach's own is about 400 lines, and uses Smithay's type for the picture and its table of formats. Chosen.

## Decision

1. **`Server::takes_card_pictures(offer)` says which pictures Bach takes**: the graphics card and the list of formats and layouts it can read. From then on the protocol is offered in version 5. `Server::no_new_card_pictures()` ends that: an app that starts now does not see the protocol, and an app that already uses it hears nothing and goes on with the list it has. An offer that ends stays usable for 10 seconds, like an output that went away (ADR 0134), so that an app that was just about to use it is not thrown out.
2. **An app is told again when the list changes.** Apps that listen get the new card and formats at once. An offer of no format at all is refused before anybody hears of it, because the protocol has no way to say it. A long list is told in several events of at most 2,000 pairs of format and layout each: one event with more than 2,042 would be longer than a Wayland message may be, and cost every app that listens its connection.
3. **A description of a picture is checked before anything is done with it** (`wayland/dma.rs`). Wrong ones cost the app its connection, as the protocol says: a description used twice, a plane that is missing, one too many, given twice or outside its file, a format that was not offered, no width or height. A layout that was never offered is a mistake since version 4 of the protocol, for any of the planes. For a picture whose rows lie one after the other, Bach knows how many planes its format has and how long a row must be, and checks both; a format whose rows Bach does not know is left out of the offer in that layout. The layouts of the cards' makers are left to the driver. A picture Bach cannot use but that is no mistake is refused politely when the app asked first, and ends the connection when it did not ask: a picture that is flipped or interlaced, a side longer than 65,536 pixels, and in the older versions a layout that was not offered. A layout that was offered earlier and is not any more is still taken, because the app may not have heard yet. An offer may have 4,096 pairs of format and layout, and a longer one is refused: an older app is told each pair in an event of its own, and that many still fit into its connection at once. Bach remembers 16,384 pairs from all its offers. When a new offer goes beyond that, it forgets all but the new one and the one before it, because an app may still be on its way with a picture of that one. The size of a file is asked in the way that never waits for the disk or another program.
4. **A commit with a picture that is not finished waits, and so does every later commit of the same surfaces** (`wayland/unfinished.rs`). Bach asks each file of each new picture in the commit, of the window and of the parts that are shown with it, whether the drawing is finished. If one is not, the whole commit stays in Smithay's queue. The window keeps showing what it showed. When the last file says that it is finished, the commit is applied, then those behind it, in order. Other windows, also of the same app, are not held up. There is no time limit: a picture that never gets finished holds only the windows that wait for it. When a part of a window is destroyed, the window waits for its picture no more.
5. **One file wakes Bach for apps and for finished pictures.** The file that `Server::poll_fd` hands out is now an `epoll` file of Bach's own that watches the connections and every unfinished picture. The programs that run a server (Bach itself, the WLCS plug-in, the tests) need no change. A file that cannot be watched is asked again at every turn and every frame.
6. **A commit that waited is treated like any other once it is applied**: the keyboard, the outputs and the scale follow in the same turn, and it ends a window manager's wait for a new size only when the app had accepted that size before this commit.
7. **What waits is known to Bach.** For each commit it hands to Smithay, Bach notes the picture, the frame requests and the scale, turn and regions, until that commit is applied (`Queue` in `wayland/waiting.rs`). That is needed for four rules of ADR 0123 that relied on an empty queue:
   - a picture that waits in the queue is not released, also when another commit stops showing it;
   - when a surface is destroyed, the pictures that waited are released and the frame requests answered;
   - a part whose window commits again keeps the scale it committed last, not the one that is on the screen;
   - a picture the app destroys after it committed it is still shown. For a part this counts from the part's own commit, not from that of its window, and also for pictures in shared memory, which were left out before. A picture that is destroyed before its own commit shows nothing, also when it takes the place of one that waited.
8. **The limits:**
   - An app may hold 512 pictures of the card and 128 descriptions. Each counts as four files. A picture counts until Bach has let go of its files, also when the app destroyed it before. Before Bach lets an app go for too many, it gives back what is gone by then.
   - An app may have 1,024 commits waiting (before: 256, where one was already a fault of Bach's). A window with sixty parts takes 61 for each frame, and three frames ahead are usual. The app that goes over is let go and told that its commits wait for unfinished pictures. When none of its pictures is unfinished, it is told as before that this is a fault of Bach's.
   - Every commit that waits takes the room of one file of those all apps share, since it can hold a picture whose app destroyed it.
   - The frame requests that wait for one surface, over all its commits, in Smithay's queue and joined by Bach, stay at 64.
   - Listening for formats counts with the viewports, of which an app may now have 768 (before: 512).
   - A process with room for 1,024 files gives each app 8 pictures of the card, 8 descriptions and 32 waiting commits.

ADR 0123's rule 9 changes with this: Smithay's queue is empty after every request only for an app that has no unfinished picture. The rest of ADR 0123 stands.

## Consequences

- A heavy page or game slows only itself down. Its window shows the last finished picture, and the pointer, the other windows and the frame rate go on.
- A window that brings its first picture unfinished appears when that is finished.
- A surface that was destroyed while the object that made it a part (`wl_subsurface`) still lives keeps what waited in it, files included, until the app destroys that object. ADR 0123 found the same for the state of such a surface. It is counted.
- Whether a picture is finished is what the kernel says about its file. Drivers of the Mesa project tell the kernel. NVIDIA's own driver does not, so its pictures count as finished at once. The newer protocol for that, `linux-drm-syncobj`, is left for later.
- An app that draws into a picture again while Bach shows it breaks the protocol, and can still make Bach's drawing wait. The second part deals with that where Bach draws.
- Tests: `unfinished.rs` and `waiting.rs` for the two pure pieces. `dmas.rs` over a real connection, with a pipe in the place of the card's memory, which is finished when the test writes into it: the offer, its end and its change; every wrong description; a window that waits while others go on; order of commits; a window and its parts together; the scale of a part; pictures destroyed and surfaces destroyed while they wait; each limit; and 240 random apps that draw, finish, destroy and ask at random, after which nothing may be left and every frame request must have been answered once. `held.rs` for the new counts.
- Not checked: no picture of a real graphics card yet, since nothing offers it. The second part brings the check in the VM and with real apps.

## In plain words

Today an app that draws with the graphics card has to copy its picture out for Bach, and Bach copies it back in. There is a direct way: the app hands Bach the memory of the card itself. This is the first half of supporting it.

The catch is that an app says "here is my picture" before the card has finished drawing it. If Bach used it at once, Bach's own drawing would have to wait for the app, and one slow app could make the whole screen stutter. So Bach asks the kernel whether the picture is finished. If it is not, the window keeps its last picture, and the new one appears the moment the card is done. Everything else on the screen goes on.

Bach also counts these pictures, because each one holds files open, and lets an app go that piles up too many.

Nothing changes for apps yet. The next step draws these pictures and offers them on the real screens.
