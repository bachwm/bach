# 0206: The window manager knows each monitor and keeps a screen through a blip

Status: Accepted, amended by 0247 (what `given_name` says when two monitors have one name)

## Context

M7 step 7 gives the window manager what `bach-wm` needs for monitors that come and go (ADR 0190, the "screens, more" part). `bach-wm` keeps workspaces on monitors, sends them home when a monitor returns, and ties them to a monitor by the name `config.kdl` gives it (`docs/bach-wm-roadmap.md`, W2). Until now a screen object of `bach-wm-v1` said only where the screen sits and how big it is, and was removed the moment its monitor went away, so a cable that wobbled for a second looked like a monitor that left and a new one that came.

Bach already holds the place of a monitor that leaves for its grace period, 6 seconds unless the settings say otherwise (ADR 0028, 0072), and knows each monitor's own name (ADR 0059) and the name the settings give it (ADR 0147).

## Decision

1. **A screen says which monitor it is.** Its first event is `identity`, with the monitor's own name as `config.kdl` writes it (ADR 0059), then `given_name`, with the name the settings give it or an empty one, then its position and size. A screen Bach knows no monitor for, such as the nested window, gets neither.
2. **A new name is told** at the start of the next manage round: `given_name` when a saved settings file changes it, and `identity` again, followed by `given_name`, when Bach learns the monitor's own name late, such as an EDID read after the screen lit (ADR 0029). A round begins for it if none is open, and no second round follows when the round that tells it was already due for a move. Bach keeps the names of at most 16 monitors for the window manager, as many as the rounds hold screens, those of lit screens first, so held places never crowd out a lit screen's name.
3. **A screen whose monitor leaves is held, not removed.** While Bach holds the place, the screen object stays and is told `held` once; its position and size stand and nothing is drawn there. Bach's desktop keeps the held place's spot empty, so the other screens do not move (ADR 0051); the rounds tell the window manager only the spots of places that are not held. With `--tty`, a spot whose screen is not lit, such as a monitor that came back but whose screen could not be lit yet, counts as held too, so `lit` is told only once the screen really shows a picture. The rounds keep up to 32 spots, so that 16 held ones never hide a lit one, and tell at most 16 lit screens. If the monitor comes back in time, the object is told `lit`, with its position and size when they changed. When Bach stops holding the place, the object is removed.
4. **Held is told with the screens.** The places Bach holds are given to the rounds together with the lit screens, so a change of either is told at the start of the next manage round, never during one (ADR 0192). A place held before the window manager took control gets no object.
5. **Planted bugs in the model** (a change of the held places never told; a held place that keeps its spot told as lit) and **one in the VM test** (Bach tells the window manager no held place) must each be caught.

## Consequences

- `bach-model`: `Rounds::held`, `Rounds::settle`, `News::held`. `bach-core`: the four events in `protocol/bach-wm-v1.xml`; `Server::monitors` and `Server::screens_settled`, which `--tty` calls each turn after it gives the screens; the driver's `held` and `named_places`. Wire tests in `wayland/wm_screens.rs`.
- The test window manager says what each screen was told (`wayland-wm: screen NAME new|held|lit|removed`). In the `--managed` VM run with a round open nearly all the time (ADR 0203), the second screen is unplugged and plugged back within the grace period: it must be held and lit again, and when unplugged for good, held and then removed.
- The window manager's windows on a held screen stay where it put them, off every lit screen, until it moves them or the screen is removed.
- The area that bars leave free, also listed in ADR 0190, moves to M8 with layer shell, which bars use; until then it is always the whole screen. The roadmap says so.

## In plain words

The window manager now learns which monitor each screen is, by the same name `config.kdl` uses, and the name the settings give it. When a monitor's cable wobbles, the window manager is told the screen is held for a few seconds instead of gone, and then that it is back, so `bach-wm` will not move its workspaces away and back. Only a monitor that stays away past the grace period is removed.
