# 0753: A thread for each card that only shows, and the processor carries the picture

Status: Accepted. Second part of step 2 of RFC 0059. Where both cards can do it, 0754 replaces point 5 (the showing card fetches the picture itself).

## Context

ADR 0752 says which graphics card draws. The monitors of the other cards stayed dark. RFC 0059 lights them: the drawing card draws for them too, and something has to bring the finished picture into the memory of the card that shows it.

A call into a driver can take seconds, above all when its chip sleeps or its cable was pulled. On the main loop such a call would stop the monitors of the drawing card, the keyboard and the lock as well.

## Decision

1. **A showing card belongs to a thread of its own, `bach-card`.** It makes the calls that change or fill a screen: reset, light, switch off, copy, hand over. Looking for monitors keeps the thread it has on every card. The main loop sends short orders into a queue with a limit, never waits for an answer and never waits for room.
2. **Waking comes first.** The thread opens the card's render node, which needs no seat and wakes the chip. Only then does the main loop ask the seat for the card. That call, and the one that gives the card back, stay on the main loop.
3. **A card is open only while a monitor hangs on it.** Bach reads that in `/sys`, at the start, at each word from the kernel, and once a second while such a card is open. Reading it wakes no chip. But `/sys` only repeats what the last look found, and some drivers send word of a plug without looking. So Bach opens a card and looks itself
   - once, when `/sys` says "unknown" for a socket,
   - at word of a change,
   - after a sleep, and at `bachctl output retry`.

   When it finds nothing it closes the card. Some drivers send word whenever they are opened. So after each look that found nothing, the next one waits twice as long, from 2 seconds to 10 minutes. This replaces the rule of RFC 0059 that Bach looks twice and then only when `/sys` changes, because with a driver that does not look, `/sys` would never change.

   At most four cards are open. Safe mode uses one. A device that only holds the picture of the firmware (`simpledrm`) is not used beside a real card.
4. **The model's orders may be answered later.** A card gets no new order before it answered the last one. After 10 seconds of silence its monitors count as gone and their windows move. No second thread is started for it. When it answers after all, it is taken anew. Answers to orders from before count for nothing. Before a sleep a silent card never counts as dark.
5. **The processor carries the picture.** The drawing card draws into a picture that it keeps for that screen. Only the part that changed is handed out into main memory, in the way that screenshots already use (ADR 0351). The thread copies that part into a plain buffer of the showing card and hands it to the kernel. The thread does not read the drawing card's memory itself, because that would need new `unsafe` code.
6. **Who draws and who carries are two questions.** A screen whose picture is carried counts as drawn by the card. So apps keep handing over the card's pictures (ADR 0245), and animations and blurs stay.
7. **The lock and the seat are facts, not orders.** Each thread can see the number of the lock, and whether Bach holds the screens, at any time. It looks before it copies a picture, again just before the hand-over, and after each call that may have waited.
   - A picture from before the lock is never handed over after it.
   - At a lock the thread shows black by itself, without waiting for the main loop. A screen that refuses black is switched off.
   - The session counts as locked towards the lock program only when every card has said that all its screens are covered.
8. **When a showing card is lost, the rest goes on.** When the drawing card is lost, the next one in the order of ADR 0752 that can be opened takes over. If that is one that only showed until then, it is given back first and taken anew. A card that does not answer is passed over, also when it falls silent while it is given back.
9. **When Bach ends, each thread switches its screens off,** and Bach waits at most 2 seconds for them.
10. **Nothing may count on exactly one picture being under way.** Whether Bach should draw one ahead is left to measurements on real cards.
11. **The lock screen says when a monitor is not covered.** When a card has not said for 5 seconds that its monitors are covered, Bach tells the lock program `uncovered 1`, a new word of `guarded 1`, and `uncovered 0` once they are. Our lock screen shows it in red: "A monitor may still show your windows. Switch it off." Otherwise the password field stands on one monitor only. With the warning it stands on all of them, since that one may be the monitor that shows nothing new. Programs that do not know the word pass over it. A `plain` program hears nothing. While another console is shown, nothing new is told.
12. **The showing cards turn black before another console comes.** The text console writes to one card only, so the last picture of the session would stay on the monitors of the others, also when the session locks later. When Ctrl+Alt and an F key ask for another console, Bach first has those cards turn black, as at a lock, and asks the seat once they confirmed it or after 200 ms. When the seat then does not switch, they show the session again. The key of the console that shows Bach does nothing any more: ADR 0074 had Bach wait 5 seconds for a switch that never comes, and the monitors would be black for as long. When the session is locked they show the lock already.

## Consequences

- All monitors of a computer with several cards light, in one desktop.
- Bach closes the second card when its last monitor is unplugged, so that the chip can sleep.
- A 4K picture is 33 MB. Carrying all of it takes the processor several milliseconds, so a full-screen video on such a monitor can be less smooth than on the drawing card. Most frames change much less. ADR 0754 lets the showing card copy, if that is measured to be better.
- A thread that hangs inside the kernel can keep Bach from ending after a logout. Then the login screen may not come back before a restart.
- Left out, each because it is rare or because it waits for measurements:
  - A monitor on a chip that sleeps and says nothing lights only after `bachctl output retry` or when something else wakes the chip. The settings window does not look by itself yet.
  - A card that could not be used is tried again only when the kernel says something new about it.
  - A carried screen gets another mode by going dark first.
  - A carried screen that is late does not count when Bach decides to leave out effects (ADR 0294).
  - The thread does not look for a sleep that nobody announced. The main loop does, before each frame that it sends.
  - Bach does not wait for a drawing card whose driver loads late.
  - A change of consoles that starts outside Bach (`chvt`, `loginctl`) leaves the last picture on the monitors of a showing card. The seat tells Bach only when it takes the cards away. Locking first avoids it.
  - Sockets of two cards with the same name in the settings (`port:`) are not told apart.
- **Tests.** The thread's rules with a made-up card, the lock above all: `backend/showing.rs`. Late answers, silence and cards that come back: `adapter/driver/tests/cards.rs` and `backend/beside.rs`. The whole of it on two imaginary cards: the part `--cards` of the VM test.

## In plain words

On a laptop with two graphics chips, the sockets at the back often belong to the strong chip and the built-in screen to the other. Until now Bach lit only the monitors of one chip. Now it lights them all. One chip draws everything, and the processor carries the finished pictures over to the other one, which only shows them.

A chip can take seconds to wake up or to answer. So a helper inside Bach talks to the second chip, and the rest of the desktop never waits for it. The helper also knows by itself when the session is locked. It then turns its monitors black at once, even when the rest of Bach is busy.
