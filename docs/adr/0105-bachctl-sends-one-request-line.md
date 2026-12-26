# 0105: `bachctl` sends one request line

Status: Accepted

## Context

ADR 0047 made the `bachctl` socket answer the moment a client connects: Bach writes the status and closes, and reads nothing. That cannot carry a command. ADR 0047 says commands come with M4 and get a request line then; `bachctl output retry` (ADR 0102 rule 4) is the first, the screen power command and the run-time settings of M3 follow.

A request cannot be read at the moment of connecting: the client's line may arrive a moment after Bach has accepted the connection. So Bach has to hold a connection for a short time, which ADR 0047 avoided. The rule that Bach never waits for a client has to survive that.

## Decision

1. **A client sends one line, then reads the answer to the end.** The line is plain bytes ended by a newline, at most 256 bytes without it. What follows the newline is not read. The first request is `status`; its answer is the status text of ADR 0047, unchanged.
2. **Bach never waits for the line.** An accepted connection is non-blocking. Bach reads from it when its loop turns: at once after accepting, and then every 16 ms, when the timer that already drives the frames turns the loop, for as long as any client has not been answered yet. A read that finds nothing costs one call. The socket and the timer only ask for the questions to be looked at; Bach looks once, at the end of the loop turn, however many of them asked.
3. **A client gets one second.** A connection that Bach has not answered one second after it was accepted is closed with no answer, and its request is not carried out, even when the whole line has arrived by then: a command is obeyed within its second or not at all. So is one that closes first, and one whose line is longer than 256 bytes.
4. **At most 8 clients are held at a time.** When a ninth comes, the one held longest is closed with no answer. One loop turn still accepts at most 4 clients and answers at most 4, the ones held longest first; the others wait for the next turn. Only clients of the same user are held (ADR 0047).
5. **A request Bach does not know** is answered with `bach-core does not know this request` and the line `end of answer`, so a `bachctl` of another version says that plainly instead of showing nothing.
6. **`bachctl status` sends `status`.** `bachctl` and `bach-core` come from the same build; the format stays unstable as ADR 0047 says.

## Consequences

- ADR 0047's "connect, read to the end; nothing is read from the client" is replaced by this; everything else in it stands.
- A program that connects and sends nothing now gets nothing, after one second.
- Bach closes a connection only after it has read the client's line, so the answer is not lost to a reset of the connection.
- Tests of the socket: a request split over two writes is answered once it is whole; a silent client is held until its second is over and then let go with nothing; a line that is too long gets nothing; an unknown request is told so; the ninth client pushes the oldest out; one turn accepts at most 4 and answers at most 4, whether the clients are new or had waited; a line that is finished after its second is not obeyed; a client held back past its second gets nothing. `bachctl` is tested to send `status` and to name a version mismatch.
- The VM test connects a client that waits 0.3 seconds before it asks, and it must be answered; a planted VM bug (Bach never looks again at a client that had not asked yet) checks that.
- A later command adds one variant to `control::Request` and one answer.

## In plain words

Until now `bachctl` could only listen: it connected, and Bach told it the status. To tell Bach to do something, such as "try that monitor again", `bachctl` has to say what it wants. So from now on it sends one short line first, and Bach answers that.

Bach still never waits for anyone. If the line is not there yet, Bach goes on with its work and looks again 16 ms later. A program that connects and says nothing is dropped after one second, and at most 8 such programs are kept at a time, so nothing can pile up.

For you nothing changes yet: `bachctl status` works as before. The next step adds the first real command on top of this.
