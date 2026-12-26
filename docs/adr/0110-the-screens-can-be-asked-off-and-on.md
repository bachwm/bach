# 0110: The screens can be asked off and on

Status: Accepted, rule 5 superseded by 0169 (any use of a key, a button or the pointer lights the screens, and they go off by themselves when nobody uses them)

## Context

A person wants the monitors dark without ending the session: at night, or when leaving the desk. The roadmap lists display power management, and M4 lists its recovery: a screen that is off must come back, and nothing that happens meanwhile (a monitor unplugged, a VT switch, a sleep) may leave the session in a wrong state.

Bach reads no input yet beyond the keys that switch VT and quit, so it cannot know that nobody is there. So the command comes now, and the idle timer in M6 when input exists.

Bach already makes the display dark in one way that is tested from the model down to the VM: the reset, which switches every CRTC off, before a sleep and whenever it takes the display back.

## Decision

1. **Two commands: `bachctl screens off` and `bachctl screens on`.** They speak for all screens of the session at once. One monitor alone is switched off in the settings file (`screen off`, ADR 0085); there is no command for one monitor here.
2. **Off is the display's reset.** Bach switches every CRTC off, exactly as before a sleep. The monitors lose their signal and go to their own standby. Coming back sets each screen up anew, as after a wake-up, and takes as long as that takes.
3. **The model knows a third standing beside "away" and "asleep": asked off.** It is not a closed gate. The display stays Bach's: it is reset, it is looked at as often as before, monitors that come and go are noticed, `bachctl status` stays true, and a place is kept or given up by the same grace period as with the screens on. Only one thing is different: no screen is lit.
4. **Whatever starts the display over while the screens are off keeps them off.** The way back from another VT, a wake-up, a new graphics card and a fault found in the model each reset the display, as they always do, and then light nothing.
5. **On again: by the command, or by a key.** Until M6 gives Bach input and an idle rule, any key pressed on a keyboard of the seat lights the screens again, so that a person at the machine is never left in front of dark monitors. The key also does what it does otherwise (a VT switch, the quit keys).
6. **Asking twice changes nothing and says so.** `screens off` while they are off and `screens on` while they are on answer in words and touch nothing, so a script that repeats itself cannot make the screens flicker.
7. **A switch-off that fails is tried again** by the reset's own bounded retries (ADR 0013). If the screens are asked on before the switch-off worked, the reset still comes first and the screens are lit after it. Asking the screens off again while that reset is still owed changes nothing about it: the reset keeps the time of its next try and the count of its failures, so that nobody can make Bach try faster by asking on and off in turn.
8. **Nothing is kept across a restart.** Bach starts with its screens on.

## Consequences

- The model gets `Event::Standby` and `Event::Roused`. Its own check (ADR 0108) now also finds a screen that counts as lit, or is being lit, while the screens are asked off.
- The command only asks: its answer comes before Bach touches the display, so it says "the screens are asked off" and "the screens are asked on again", and so does the line Bach prints. `bachctl status` tells what has happened: `screens: asked off, not switched off yet` while the reset is still owed or the session is away or asleep (each monitor is then "being checked" while Bach owns the display, and "not shown while the session is away" while it does not), and `screens: switched off on request` with each monitor as `dark; switched off on request` once the reset worked. This is not "degraded": it is what was asked for. The black box gets a `power` record with who asked.
- Tests: the model's unit tests; nine scenarios (off and on, asked twice, a monitor plugged in or unplugged while off, a VT switch, two kinds of sleep, a new card and a model fault while off, asked off while away, a late answer, asked on before the switch-off worked, asked on and off in turn while a failed switch-off waits for its next try); asking off and on are among the random steps, with two new rules of the rig (no lighting while asked off; once the display is reset, the hardware drives nothing); ten planted bugs. The driver: four tests against the stand-in display.
- VM: in the first run `bachctl screens off` must make every screen dark and the status say so; a screen is unplugged and the session goes to another VT and back, and nothing may be lit; asking again must say "already"; `bachctl screens on` must light what is still plugged in; the card must hold no more blobs than before. Four planted VM bugs.
- Not tested: the key press. The VM has no keyboard, and `tty.rs` has no unit tests. It is three lines; its check is a person pressing a key on a real machine.
- Not known until a person looks: whether real monitors go to standby at once when the signal goes, and how long each needs to come back.
- Open for M5: what apps are told while the screens are off. This ADR changes nothing for them: Bach has no `wl_output` yet. The usual answer of other compositors is that outputs stay and frame callbacks stop, so that no window moves.
- Open for M6: the idle timer, and which input counts as "somebody is there" (rule 5 then goes into that rule).

## In plain words

You can now tell Bach to switch all monitors off, and later to switch them on again: `bachctl screens off` and `bachctl screens on`. The session and the apps keep running; only the monitors go dark, the way they do before the machine sleeps.

While they are off, Bach still notices everything: a monitor you unplug, a new one you plug in, a switch to another console, a sleep. None of that lights anything. When you ask for the screens again, Bach lights the monitors that are there at that moment.

Because Bach cannot read the mouse or ordinary typing yet, there is one simple rule for a person at the machine: press any key and the screens come back. The timer that switches the screens off by itself after some minutes comes in M6.
