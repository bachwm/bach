# 0054: A screen the display refuses steps down by itself

Status: Accepted, partly superseded by 0141 (rule 6: one lit screen now steps down so that a new monitor fits)

## Context

The output model lights every monitor at the first mode of its list, the one the monitor prefers (ADR 0008 rule 1). When the display says no, the model knows one answer: the command failed, wait, and try the same mode again (ADR 0008 rule 7). That is right for a glitch. It is wrong when the hardware can never do what was asked. A dock that carries two 4K monitors over one cable has no room for both at 60 pictures a second, however often Bach asks. Today such a monitor stays dark for good, although it would work at 30 pictures a second or at a smaller picture.

ADR 0011 rule 4 already decided what Bach does then. Every change is tried with a test first, which the kernel answers without touching a screen (a "test-only commit"). When a layout does not fit, Bach steps down: lower colour depth, then lower refresh rate, then lower resolution, and only then a screen stays dark. A screen that is dark because of that is a fallback, never saved as off, and Bach tries to light it again when the hardware changes. Lit screens are left alone whenever the hardware allows.

This record builds the part of that rule that one screen can do by itself, in the pure model. It does not build the test in `bach-core`; that is the next PR, and until then the real display never gives the new answer, so nothing changes on real screens.

How others do it: wlroots lets a compositor test an output's state before it applies it, and sway uses that to search for a configuration that passes, trying a monitor's other modes one after the other. The kernel does something similar one level lower for a DisplayPort link that fails to train: it drops the modes the link can no longer carry and asks user space to pick another.

## Decision

1. **A third answer: refused.** A command to light a screen, or to change the mode of a lit one, now has three outcomes: done, failed, refused. Refused means the display tested the change, the hardware said it does not fit, and nothing on any screen changed. So the output holds exactly what it held before: nothing, or its old mode. A display that cannot test, or that is not sure nothing changed, answers failed as before (ADR 0008 rule 4). A refused reset or switch-off has no meaning and counts as failed.

2. **Each screen has a ladder.** It is made from the monitor's own list of modes.
   - The top rung is the first mode of the list. That is the mode Bach wants for this monitor. Today it is the monitor's preferred mode; when the settings file can ask for a mode (a later step of M3), the wanted mode takes that place.
   - No rung is a bigger picture than the top, in width or in height, and no rung with the top's picture is faster than the top. A mode like that is not a step down.
   - The rungs go from the biggest picture to the smallest, and for one picture from the fastest refresh rate to the slowest. So the refresh rate goes down before the picture gets smaller, as ADR 0011 rule 4 says: 4K at 60, 4K at 30, 1440p at 60, 1080p at 60.
   - A smaller picture may be faster than the top. A television that prefers 4K at 30 goes to 1080p at 60 next, not to 1080p at 30.
   - A mode listed twice is one rung. No other mode is left out, however long the list is. The model cannot know which mode needs the least of the display: a small picture at 120 pictures a second can need more room than a larger one at 30. So a mode in the middle of a long list may be the only one that fits, and a ladder that skipped it would keep the screen dark for good. A walk down the ladder is as long as the monitor's own list at most.

3. **A refusal moves the screen one rung down, at once.** A refusal is a definite answer, not a glitch, so there is no waiting between rungs and it does not count as a failure (ADR 0008 rule 7). The next rung is asked for in the next pass. A refusal counts only if no look saw something new since the question was sent. If one did, the answer is about the hardware as it was: the monitor's list may be another, or there may be room now that was not there. Such an answer changes nothing, and the screen asks again for what it wants now. The next refusal counts again. A look that saw nothing new takes nothing away from an answer that is on its way.

4. **A screen with no rung left stays dark, and starts from the top again after one rescan interval** (5 seconds). It stays an output the model wants lit, and nothing about it is remembered as "off". Meanwhile it waits like any screen that waits to be tried again: a screen that can be lit now goes first (ADR 0008 rule 7).

5. **A screen that stepped down goes back up only when something changed.** That is when a look at the hardware sees anything it did not see the last time (a monitor came or went, a link broke or was mended, a list of modes changed), when another screen on the card goes dark, when another lit screen changes its mode, and after every reset of the display (ADR 0008 rule 6). This is ADR 0011 rule 4's "whenever the hardware changes". The screen then starts from the top of its ladder again. Every rung above the one it shows is only a question to the display, so a screen that still does not fit better does not blink. When a better mode fits, the screen changes to it once.

   While nothing of that kind happens, a screen that stepped down is left alone: no question is asked again by the clock, and a look that sees what the last one saw asks nothing. A test is cheap but not free, and it runs on the main loop. So a storm of notices about nothing costs nothing, and a change costs each such screen at most one walk down its ladder.

6. **Lit screens are never lowered to make room for a new one.** This record only lets a screen lower itself. The new screen takes what the others leave, down to staying dark. ADR 0011 rule 4 asks for more: a layout that keeps every screen lit is better than one that lights fewer, and the others may change once, in the same change that lights the new screen. That needs one test for the whole card and is a later PR of this step.

## Consequences

- `bach-model`: `Outcome::Refused`; `ladder(modes)`; every output keeps its ladder and how many rungs it stepped down; the model keeps whether a look saw something new since its last command.
- `bach-core` is unchanged. Its display answers done or failed, so on real screens nothing is different until the next PR makes the test and tells a refusal from a failure.
- The fake display in `bach-test` can be short of room: every lit mode costs width times height times refresh rate, and a mode that does not fit beside the others is refused and changes nothing. While a change the fake has accepted is not finished yet, its CRTC holds the greater of what it shows and what it was asked for, so two screens cannot both be let in across a command that is held back, and a screen on its way down gives no room away early. The fake checks by itself that what is really lit fits. That is the way a shared cable behaves. The room is ground truth of the fake, not a rule of the model (ADR 0008 rule 9).
- The rig no longer expects the first mode on every screen. It expects the best mode that fits beside the others as they are, and it finds that mode its own way, by taking the largest of all modes that fit, without the model's ladder. With unlimited room that is the first mode, as before. A dark screen with a free CRTC is a fault only if one of its modes would fit.
- The rig also checks that a mode which was just refused is not asked for again in the same breath, unless something changed in between: a look that saw something else than the look before it, a screen that went dark or changed, a reset. The rig compares the looks itself. A look that saw nothing new leaves the check as it was.
- A second random test runs 1,000 sequences on a card that is short of room, with every kind of fault. After every step it checks what the first one checks; at the end everything must settle at the best modes that fit, and again after a VT switch. It leaves out the first test's two checks that only hold with unlimited room: as many screens lit as there are CRTCs for, and the state around screens that are broken on purpose, where a broken screen takes and frees room by the moment. It found the case behind the last sentence of rule 3.
- Scenario tests: the next mode without waiting; refresh rate before picture; nothing fits, dark, again from the top after the interval, lit once there is room; a new screen steps down and the lit one is not touched; back up when another goes dark, when another changes its mode, when a look sees something new, after a VT switch; left alone while nothing changes; a new list starts from its top; a broken link whose mode no longer fits; a refusal whose answer is lost; a refusal that crosses a new list; a refusal that crosses a look with something new while its mode stays the wanted one, and the refusal after it; a look with nothing new that crosses a refusal, before it and after it; a list of 17 modes of which only one in the middle fits; a screen whose lighting is still under way keeps its room from another, and one whose change to a lower mode is still under way keeps the room it has; a refused reset and a refused switch-off count as failed (rule 1), which no display sends and the scenarios hand in themselves.
- `crates/bach-test/planted-bugs.toml` gains 20 bugs for these rules. Four older ones are found on changed lines.
- Not built yet, each in a later PR of this step: the test in `bach-core`; lowering other screens so that a new one fits; colour depth (Bach draws 8 bits per colour only); the setting "keep refresh rate" and a wanted mode from the settings file, which come with the per-monitor settings.
- Not decided here: what Bach tells the user about a screen that runs below its best mode or stays dark. ADR 0011's open question 5 gives that to `bachctl`.

## In plain words

Some hardware cannot do what a monitor asks for. The usual case is a dock: two 4K monitors on one cable, and the cable has room for only one of them at full speed.

Until now Bach asked for the monitor's best mode, got a no, waited, and asked for the same thing again. The monitor stayed dark for good.

Now a no moves the screen one step down. A mode is the size of the picture together with how many pictures a second the monitor shows.

- First the pictures per second go down: 4K at 60, then 4K at 30.
- Then the picture gets smaller: 1440p, then 1080p.
- If nothing fits, the screen stays dark and Bach starts from the top again every 5 seconds.

The screens that are already lit are not touched.

When something changes, for example you unplug the other monitor, the screen that stepped down asks from the top again. It asks without changing the picture, so you see nothing unless a better mode fits. Then it changes once.

This PR is the thinking part only. The real screens behave as before until the next PR, which asks the kernel the question for real.
