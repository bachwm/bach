# 0141: A lit screen steps down so that a new one fits

Status: Accepted

## Context

When the display has no room for a monitor at any of its modes, the monitor stays dark (ADR 0054 rule 4). The screens that are lit are never touched (ADR 0054 rule 6). So a dock that carries one 4K monitor at 60 pictures a second keeps a second monitor dark for good, although both would work if the first one ran at 30.

ADR 0011 rule 4 asks for more: a layout that keeps every screen lit is better than one that lights fewer, and the others may change once so that the new one fits. ADR 0054 left that for a later step, because it needs a question about more than one screen. Since ADR 0140 a lit screen can change its mode in place, so the step can be built.

This record decides the rule, in the pure model, and the question the model asks the display. It does not build the question in `bach-core`; that is the next PR (ADR 0142). Until then the real display answers "cannot tell", and nothing changes on real screens.

The kernel answers a test for the card as a whole. A DisplayPort hub with no room left fails the test of the new state, whichever screen in it asks for too much. So the question has to name every screen that would change, and Bach has to decide which screens it is willing to change.

## Decision

1. **The new monitor tries by itself first.** It walks down its own ladder as before (ADR 0054). While any of its modes fits beside the others as they are, no lit screen is touched.

2. **A new question to the display: would this fit?** `Command::Test` names two screens: the new one, on a free CRTC at one mode, and one lit screen at a lower mode than it runs. The display answers with the same three outcomes: done means both would work together, refused means they would not, failed means it cannot tell. The question changes nothing on any screen, whatever the answer.

3. **The search starts when the new monitor's last rung is refused**, and only then. No question is asked for a monitor that is put aside (ADR 0102), and no search starts while another runs. There is one search at a time; another dark monitor gets its turn at its next walk down the ladder.

4. **The search waits until the lit screens are calm.** After a look that saw something new, lit screens that stepped down earlier ask for their better modes again (ADR 0054 rule 5). A screen that is still asking, whose link is broken, or that is being set up again is not calm. A screen whose link was mended is calm only once a look at the hardware has seen the mended link (ADR 0037). While any screen that holds a CRTC is not calm, no question is asked. That holds in the middle of a search too: when a screen stops being calm after the first question, no further question is asked, and the search starts again with its first question once every screen is calm.

5. **One lit screen at a time, the one connected last first, one rung at a time.** For each lit screen in turn, starting with the one whose monitor was found last, Bach asks: would the new monitor fit at its last rung if this screen ran one rung lower? Then two rungs lower, down to the screen's last rung. Then the next screen. The new monitor's last rung is its smallest picture at its slowest rate. Two lit screens are never lowered together. So a search is as long as the lit screens' ladders together, at most.

6. **The first yes ends the search.** That screen changes to that rung in place (ADR 0140), once. Then the new monitor starts from the top of its own ladder, at once, and gets the best mode that fits now. Until it had its try, no other screen may ask for a better mode, so nobody takes the room that was made for it.

7. **Afterwards every other screen asks for its better modes again.** That includes the screen that gave way. It gets back whatever fits beside the new one. These are questions only, so a screen that cannot do better does not blink. The same happens when the new monitor could not be lit after all (rule 9), so the room goes back.

8. **No yes: the new monitor stays dark, and is not asked about again until something changes.** Something changes when a look sees something new, when a screen goes dark or moves to a lower mode and after a reset of the display. A screen that moves to a better mode frees nothing and does not count. The monitor still walks its own ladder every rescan interval (ADR 0054 rule 4). A search that could not finish (the display could not tell, an answer never came, something changed in the middle) is not a no; it starts again at the monitor's next walk.

9. **A lit screen blinks at most once for a monitor that then fails.**
   - The display said yes but refuses the lit screen's change: the screen stays as it is, the search ends, the new monitor waits one rescan interval.
   - Room was made but every mode of the new monitor is refused again: the room goes back (rule 7) and the monitor counts as asked about (rule 8).
   - Room was made but lighting the new monitor fails: the lit screen stays lowered while the monitor is tried again with backoff. When the monitor is put aside, the room goes back, and no search starts for it while it is put aside.

10. **A search ends when what it stood on changes.**
    - At every turn the model looks at its open search. The monitor must still be there and not put aside. While questions are asked, and until the lit screen has changed, that screen must still be calm.
    - A look that sees something new ends the search, whatever it saw and however far the search got: other modes on a monitor, another CRTC a connector may use, a monitor more or less. An answer that is still on its way is then not used: a yes lowers nothing, and a no does not count. The screens the search already asked about are asked again by the next one, so a lower mode a screen got in the meantime is not missed.
    - After a VT switch, a sleep, a new card or a reset of the display the first look is such a look, so no search outlives them.
    - A screen that goes dark or changes its mode for another reason ends the search, and so does a monitor that is lit anew: the room is not what it was when the questions were asked. That holds for a search that only waits too: when the screen it waits for is switched off to be set up again, the search ends, so that a moment with no lit screen is never taken for "every screen was asked".
    - A search that ends this way is not a no (rule 8). The other screens start from the top of their ladders, so room that was made goes back when nobody uses it, and the monitor looks again when its ladder runs out the next time.

11. **Nothing of this is remembered.** A screen that gave way is not saved as wanting the lower mode. After a reset, a wake-up or a new look that sees something new, every screen starts from the top of its ladder, and the search runs again if it is still needed.

## Consequences

- This supersedes ADR 0054 rule 6. ADR 0054's other rules stand.
- `bach-model`: `Drive`, `Command::Test`; the model keeps one open search (who wants room, who is asked, at which rung, how far it got) and for every output whether every lit screen was asked for it in vain.
- `bach-core` answers every `Command::Test` with "cannot tell" until ADR 0142. So on real screens nothing is different yet: a monitor that does not fit stays dark, and one question is asked per walk down its ladder.
- The fake display answers the question from its own room: it counts the lit screen at the lower mode and the new one beside everything else that is lit. It can also be told to say yes to questions and still refuse to light one monitor, which no honest display does, to test rule 9.
- The rig's end state is stricter. A dark monitor with a free CRTC is now also a fault when it would fit, at its smallest mode, if one lit screen ran any lower mode of its own. The rig finds that with the fake's room and its own order of modes, without the model's search. A monitor that is put aside is left out.
- The rig also checks every question: it is about a dark monitor at its smallest mode on a CRTC nobody holds, it lowers a screen that is lit to a mode that is lower than the one it runs, and the same question is not asked twice within one rescan interval unless something changed.
- Both random tests run with the new rule. 35 scenarios in `crates/bach-test/tests/room/mod.rs`, and 33 planted bugs for the rules above.
- The check of ADR 0108 gets no new rule. An open search holds nothing of the display, and rule 10 is the model's own look at it at every turn. A question in flight is a change in flight like any other, so the rules about the gate and about an output that is gone cover it.
- Known limits, on purpose:
  - The screen that gives way gives the least that lets the new monitor's smallest mode in. The pair that results is not the "best" pair by any measure. Someone who wants another split writes `mode` into the settings file (ADR 0085).
  - A layout that needs two screens lowered at once stays one screen short.
  - The order is by connection, not by which screen the user looks at. The settings file has no way to say "never lower this one" yet.
- Not decided here: what `bachctl status` says about a screen that gave way or a monitor that found no room (with ADR 0142).

## In plain words

A dock has room for only so much. Today, if your 4K monitor runs at 60 pictures a second and takes all of it, a second monitor you plug in stays dark.

Now Bach looks for room:

- First the new monitor tries every mode it has, as before. If one fits, nothing else changes.
- If none fits, Bach asks the graphics card a question that changes nothing: "would the new one fit if this lit screen ran one step lower?"
- It asks about one lit screen at a time, the one you connected last first, one step lower each time.
- At the first yes, that screen changes once, and the new monitor is lit with the best mode that fits.
- If the answer is always no, nothing changes and the new monitor stays dark.

Example: a 4K monitor at 60 and a dock that is full. You plug in a 1080p monitor. The 4K monitor drops to 30 pictures a second, once, and the new monitor lights.

When you unplug the new monitor again, the 4K monitor goes back to 60 by itself.

This PR is the thinking part only. Real screens behave as before until the next PR, which asks the kernel the question for real.
