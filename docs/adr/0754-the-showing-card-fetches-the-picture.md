# 0754: The card that shows fetches the finished picture itself

Status: Accepted. Step 3 of RFC 0059. Replaces point 5 of ADR 0753 where both cards can do it.

## Context

On a laptop whose Intel chip draws and whose NVIDIA chip shows a 4K monitor, one picture takes 15.0 ms to draw and read out and 3.2 ms to take into main memory, 18.2 ms in all, and then 11.7 ms to carry. Carrying goes on beside the next picture (ADR 0755), but drawing and taking in do not, and together they are longer than a refresh. The monitor reached 48 pictures a second.

A test program on that laptop drew the same picture into a buffer whose rows lie one after another, which both chips can read. That took Intel 12.8 ms, with nothing to read out. The NVIDIA chip then fetched it in 3.5 to 5.0 ms, 9.6 at most.

Bach itself was slower when it drew straight into such a buffer: 19.7 ms on that Intel chip, because every window that is laid over another reads and writes the slow layout again. Fetching took 4.7 ms. The monitor reached 50 pictures a second.

## Decision

1. **The drawing card draws in its own layout and copies the finished picture once into a buffer that the other card can read.** Only the part that this buffer lacks is copied. There are two such buffers for each screen: one is fetched while the next is filled.
2. **The thread of the showing card draws that picture into the buffers of its own screen,** only the part that changed since the last picture. It waits until its card has finished before it hands the buffer to the kernel, and throws the picture away when the session was locked meanwhile. The drawing card does not write into such a buffer again, because the other may still read it; it takes a new one. So a card whose drawing hangs never stands between the lock and the black picture.
3. **The black picture of the lock needs no drawing.** It is a plain buffer that the processor filled when the screen was lit.
4. **The processor carries as before** when the processor draws, when either card cannot use such a buffer, when the showing card would only draw in software, or without atomic requests to the kernel. When a buffer cannot be made, filled or fetched, that card goes back to this way until Bach opens it again, and the log says so.
5. ADR 0755 stays. What was "take in" is almost nothing here, and "carry over" is the time of the fetching.

## Consequences

- The processor no longer touches the picture.
- On that laptop a 4K picture now takes 11.6 ms to draw and copy and 5.3 ms to fetch, and the monitor reaches 60 pictures a second.
- The showing card works for each picture. On that laptop it drew 26 to 33 W while fetching without a pause, instead of 20.
- Each screen of the other card costs one more picture of memory on the drawing card.
- The imaginary cards of the VM test cannot fetch from each other, so it covers the way through the processor. The rules of the lock are the same for both ways and have tests with a made-up card.

## In plain words

Until now the processor carried each finished picture from one graphics chip to the other. Now the second chip reaches over and takes it by itself. That is quicker, and the processor is free for other work. Where the two chips do not understand each other, the processor carries on as before.
