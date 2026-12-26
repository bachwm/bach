# 0026: Bach asks the kernel before it believes the display is back

Status: Accepted

## Context

The seat tells Bach two things about the display: "it is taken away" and "it is yours again". Bach believed both as they came (ADR 0018).

They do not always come in the order they were sent. libseat, the library that reads the seat's notices for Bach, puts every notice it reads at the front of its list and then hands the list out from the front. One notice at a time, that changes nothing. Two notices read in one go come out newest first. This is so in seatd 0.8.0, which Ubuntu 24.04 ships and the test VM uses, and also in 0.9.1 and in the project's main branch (read on 2026-12-17).

The seat sends "yours again" only after Bach has confirmed the last "taken away". So the only pair that can be read in one go is "yours again", then "taken away": the session came back and left again before Bach read anything. Bach got it backwards: "taken away", then "yours again". It then believed it owned a display that it had just lost.

What follows from that:

- Bach starts its display work afresh. The kernel refuses with "permission denied". No "taken away" notice follows that could explain it, so one second later it is counted as a display error (ADR 0018).
- If the session stays away, Bach keeps trying and failing for as long as it stays away, and tries to read the keyboards again.

The planted-bugs job of ADR 0024 hit the first case in three of its runs of the VM test in one day on the CI machine: the first run of the VM test ends with four quick console switches, and now and then two notices of those were read together. The run ended with "display errors: 1". A first explanation (a stop that cut the second of doubt short) was wrong and its change was withdrawn; the test waits a second and a half before it stops Bach.

Until ADR 0023 this did not show in the VM, because a Bach run by root took the display back by itself. For a normal user's Bach the fault has always been there.

## Decision

- **"Yours again" is believed only when the kernel agrees.** When that notice arrives, Bach first asks the kernel whether it owns the display. Only on a yes does it do what it did before: wake the keyboards, start the display work afresh.
- **The question changes nothing on the display.** Bach sends an empty change marked "test only" (an atomic commit with nothing in it). The kernel checks ownership before it looks at anything else. A program that does not own the display gets "permission denied".
- **Only "permission denied" is a no.** Every other answer, also another failure, counts as a yes, and Bach goes on as before. So a driver that cannot answer this question behaves as it did.
- **On a no, Bach changes nothing yet and asks the kernel again for a short while.** It writes a remark, not an error. On its regular tick it asks again, at most every tenth of a second, for at most two seconds: about twenty questions. The first yes counts like the notice itself. This is for a seat that sends the notice a moment before it gives ownership: logind does (see below), and nothing tells Bach when ownership follows.
- **A "taken away" notice or a stop ends the asking at once.** After the two seconds Bach writes a second remark and waits for the seat's next notice.
- **"Taken away" is always believed**, as before. A second one in a row changes nothing.
- **The rule is the driver's** (`Driver::resumed` says whether it believed the notice; `Display::owned` asks the kernel), like the other rules of ADR 0018.
- **The VM test forces the case.** After a switch away, the guest freezes Bach, switches back, waits until the kernel shows that the display has an owner, switches away, waits until it has none, and lets Bach run. Bach then reads both notices in one go. The guest waits until every thread of Bach has really halted before it switches. The run has to end with no display error and with Bach's remark.
- **A planted bug undoes the question** (ADR 0024). Without the question, that step ended with five display errors in a run in the cloud container.

## Consequences

- Whatever order the notices come in, Bach is active only while the kernel says so at the moment of the notice, and stops at every "taken away".
- A late "yours again" that arrives while Bach really owns the display is believed, and Bach starts afresh once more than needed. The screen is set up one extra time. That is harmless.
- seatd gives ownership first and sends the notice after. logind, in systemd's main branch (read on 2026-12-17, `seat_triggered_uevents_done` in `src/login/logind-seat.c`), announces the session as active first and gives the devices back in the next line. libseat reports "yours again" at that announcement and hears nothing more when ownership follows. So with logind Bach can ask a moment too early. The asking again covers that: the gap is one step inside logind, and Bach asks for two seconds.
- If ownership came later than two seconds after the notice, with no new notice, Bach would stay dark until the next switch away and back. Without ownership Bach could not light anything anyway (ADR 0023).
- A stale "yours again" for a session that stays away costs about twenty small kernel calls, then nothing.
- One more small kernel call each time the session comes back.
- The VM cannot show the logind case on purpose: its seat is seatd, which never sends the notice early. The driver's tests carry it. logind as the seat is first run on real hardware (ADR 0016).
- The planted bug shows only as long as libseat hands the pair out backwards. If a later libseat hands it out in order, an unfixed Bach hears "yours again", then "taken away" in one go and does nothing wrong in between; the planted bug's run then fails only for the missing remark, which is not the complaint the list asks for, so the job reports it as "failed another way" and the bug has to be looked at again. The fixed Bach writes its remark in both orders, so the VM test itself keeps passing.
- Six more tests on the driver: a notice the kernel denies starts nothing; ownership that follows a moment later is taken up without a new notice; the asking ends after two seconds, and at a "taken away" or a stop; a denied notice changes nothing while Bach uses the display; a second "taken away" changes nothing.

## In plain words

Say you press Ctrl+Alt+F2, then Ctrl+Alt+F1 and Ctrl+Alt+F2 again very quickly. The system writes Bach two notes: "the screen is yours again", then "the screen is taken away". Bach is busy and picks up both notes together.

The library that hands Bach the notes gives the newest one first. So Bach read: "taken away", then "yours again", and started using a screen that now belongs to the other console. The system said "no", and Bach wrote down a display error. If you stayed on the other console, it kept trying.

Now, when Bach reads "the screen is yours again", it asks the system: "is it really mine?" If the answer is no, Bach does nothing, asks a few more times over the next two seconds in case the system was just a moment late, and then waits for the next note.
