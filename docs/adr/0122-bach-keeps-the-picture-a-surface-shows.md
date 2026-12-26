# 0122: Bach keeps the picture a surface shows

Status: Accepted. Rule 8 (subsurfaces stay off) ended with 0123, and rule 5's split of the files is replaced by 0123's rule 8. Rule 2 (when a buffer is released) is replaced by 0123's rule 6: a buffer is released when no surface shows it and it waits for none, decided when the whole request is done; and a buffer that was attached and never committed is not released when its surface goes. Rule 6 (which part changed is not kept) is superseded by 0301.

## Context

A surface is a rectangle an app draws; a window is made of one or more. The app hands Bach a picture for it in a buffer (a piece of memory both can see): it attaches the buffer and commits. Wayland's rule is that Bach then uses the buffer until it tells the app `release`, and the app must not draw into it before that.

Since ADR 0040 Bach released every buffer at the commit and kept nothing, because nothing of an app was drawn. The next steps draw windows. To draw a window Bach needs its picture at the moment it draws, which is not the moment of the commit: when a screen comes back after all were gone, when another window moves off it, at every frame of a screen.

## Options considered

- **Copy the picture at each commit and release the buffer at once.** A commit then costs as much as the picture is big: a 4K picture is 33 MB. A commit is 8 bytes on the wire, about 500 fit in one read of an app, so one app could make Bach copy gigabytes inside one turn of its loop. The copies would also be Bach's own memory, and would need an allowance of their own.
- **Use Smithay's bookkeeping** (`on_commit_buffer_handler`). It keeps the buffer for each surface by itself: a buffer that two surfaces show is released when the first of them shows something else, while the other still shows it. That tells the app it may draw into a picture that is on the screen. It also keeps state for a renderer (textures, the size and the changed parts of each picture), which Bach has no use for before it draws, and whose bounds would have to be checked first.
- **Keep the buffer until the app gives another, with a small bookkeeping of Bach's own.** A commit costs the same whatever the size of the picture, the memory stays the app's, and the rules are the plain ones of the protocol. Chosen.

## Decision

1. **A surface shows the buffer of its last commit that brought one.** It shows it until a commit brings another buffer or takes the picture away (an attach of nothing), or until the surface is destroyed. A commit that brings no buffer changes nothing.
2. **Bach tells the app `release` when no surface shows the buffer any more, once.** A buffer that two surfaces show is released when the second lets it go. A buffer committed again to the surface that shows it is not released.
3. **A buffer the app destroys while it is shown stays the picture.** The protocol allows that, as long as the app leaves the memory alone. Bach keeps that memory until the surface shows something else, which keeps the file of the buffer's pool open. No `release` is sent for it; there is nothing left to send it to.
4. **A buffer the app destroys between its attach and the commit gives the surface no picture.** The protocol leaves this case open and says many compositors do the same.
5. **A surface can now keep two files open that the app's own count no longer holds:** the buffer it shows and the buffer that waits for a commit, when the app destroyed both and their pools. ADR 0120 set one file aside for each surface. Now it is two: of the files left after the 512 that are set aside, a third is the number of surfaces all apps may hold (at most 4,096), and what is left after two files for each surface is for pools and buffers (at most 16,384). Bach has its full limits from 25,088 files on (before: 20,992); a systemd system allows 524,288, so nothing changes there. With 1,024 files all apps together may hold 170 surfaces and 172 pools and buffers (before: 256 and 256), and one app 42 surfaces.
6. **Which part of a picture changed is still not kept.** Nothing draws yet. What drawing needs is decided with the step that draws: the changed part, and how to read an app's memory safely when the app makes its file smaller while Bach reads.
7. **The bookkeeping is its own small piece** (`crates/bach-core/src/wayland/shown.rs`), with no Wayland types in it, so it is tested by itself. Its tests on the wire are in `wayland/pictures.rs`.
8. **Subsurfaces stay switched off in this step.** A subsurface is a surface that is part of another, and by default its commit waits until its parent commits. Smithay keeps every such waiting commit in a queue with no limit, and each one can hold a buffer and so a file. That needs a limit of Bach's own first, in the next PR, with its own ADR.

## Consequences

- An app that has one buffer and waits for its `release` before it draws again now waits until it gives another buffer. That is the protocol's rule, and apps draw with two buffers or more for this reason. The test app (`cargo xtask wayland-probe`, ADR 0042) commits the same buffer for every frame and does not wait for a `release`, so the VM test's app goes on as before.
- Bach holds no copy of any picture. The pictures cost Bach one open file and one mapping for each pool, as before, and now for longer.
- When an app is gone, its surfaces are destroyed, and with them what they showed. Nothing is kept of an app that left.
- On a system that allows few open files, fewer surfaces fit than before (rule 5). The remark at the start says the numbers, as before.
- ADR 0040 said "at a commit the buffer is released at once". That sentence no longer holds; its status line says so. ADR 0120's rules 2 and 3 gave each surface one file; rule 5 here replaces that part.
- Tests:
  - `shown.rs`: each rule of 1 and 2 by itself, and 20,000 random steps with two starting numbers against the plain rule "a buffer is free when the last surface that showed it shows something else".
  - `pictures.rs`, over a real connection: a picture stays until another comes and is then released once; a commit with no buffer keeps it; the same buffer again is not released; a shared buffer is released when the last surface lets go; a destroyed surface releases its picture; a destroyed buffer stays the picture and its file stays open until the surface shows nothing, and then the file is closed; a buffer destroyed before its commit leaves no picture; an app that leaves takes its pictures with it and its neighbour's stays.
  - `lifecycle.rs`: the test of the files held for surfaces now makes every surface show one destroyed buffer and wait on another, two files each, and checks that all of it fits the room. Every test that ends with "nothing is left" now also checks that no picture is kept.
  - Seven breaks made by hand (release at the commit as before, never release, release a shared buffer early, keep the picture of a destroyed surface, show a buffer destroyed before its commit, keep a picture that was taken away, one file for each surface) each fail a test. Two lines that no test needed were removed.
- Not checked: no real app has run against this, and nothing here was run in the VM; the CI machine's VM test runs the test app against it.

## In plain words

An app draws a picture and hands it to Bach. Until now Bach handed it straight back, because Bach drew no windows. Soon it will, so from now on Bach keeps the picture each surface shows, and tells the app "you can have this one back" only when the app has given a newer one.

For example, a terminal gives picture A, then you type a letter and it gives picture B. Bach now keeps A until B arrives, and then says that A is free. If the terminal closes, both go.

Bach does not copy the pictures. It keeps using the app's own memory, so a big window costs Bach nothing extra. The price is that each surface can keep up to two files open in Bach, where it was one. On a normal system that changes nothing. On a system that allows only 1,024 open files, all apps together now get 170 surfaces instead of 256.

Subsurfaces (a surface inside a window, such as a video inside a browser) are not switched on yet. The library queues their pictures without any limit, and that needs a limit first.
