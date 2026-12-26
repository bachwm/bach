# 0100: A screen is unplugged during the VM's announced sleep

Status: Accepted

## Context

M4's test T4.02 asks that a dock unplugged during a sleep leaves the right screens lit after the wake-up. The simulation has tested it since M1 (`waking_up_after_the_dock_was_unplugged_during_sleep`), against the fake. The VM test sleeps for real twice (ADR 0021, 0022), but no screen changes around either sleep, so a real kernel's plug change in that window was never shown to Bach.

The guest cannot act while the VM is frozen: its code stops with the kernel. The latest moment it can change a plug is after Bach has let the sleep go ahead and before the guest asks the kernel to sleep. From Bach's side that is already the sleep: its screens are off, the model's gate is closed, and nothing may be lit until the wake-up notice. A real dock can also go in that window, and Bach hears the change only as a hotplug uevent.

## Decision

The second VM of ADR 0022 starts with two screens instead of one, and loses one on the way into the sleep. This replaces "the second lights one screen" of ADR 0022; the rest of ADR 0022 stands.

1. Bach starts where the stand-in logind answers and lights both screens.
2. The stand-in announces the sleep. Once Bach lets it go ahead, every screen must be off, as before.
3. The guest unplugs the second screen and waits, up to 8 seconds, until Bach's black box shows that Bach heard the kernel's change on the card it drives. Then it waits one second more and checks that Bach still lit nothing. A plug change while asleep is something to look at after the wake-up, never a reason to light. Without the wait for the change, a slow udev could deliver it after the wake-up notice, and the check would pass without testing anything.
4. The VM sleeps and the stand-in announces the wake-up. Only the screen that stayed must be lit.
5. Bach's last line must say that it lit screens three times since the start: two at the start and one after the wake-up.

## Consequences

- The roadmap's M4 test table gets a column that says where each test is tested, as M2's has. T4.02 names this run.
- A planted VM bug takes a plug change while asleep for the wake-up. Bach then lights the remaining screen before the sleep, and the VM test fails at check 3.
- Bach's black box gets a record of its own, kind `udev`, each time the card it drives reports that its monitors changed. A plain `Hotplug` event in the black box would not do: Bach also raises one by itself when it reads a nameless monitor again (ADR 0038).
- The first VM's unannounced sleep stays as it is. Its unplug would come before Bach knows of a sleep at all, which is an ordinary hotplug.

## In plain words

Say your laptop sleeps on its dock, and you carry it away before it wakes. When it wakes, only the laptop screen is there, and Bach must light just that one.

The test VM now does this for real. It starts with two screens. Bach is told the machine is about to sleep and switches both off. Then the test pulls one screen and checks that Bach did not wake anything up because of it. The VM sleeps, wakes, and the test checks that only the screen that is still there is lit.
