# 0084: A monitor that mirrors takes no spot and shows the copied picture

Status: Accepted

## Context

The settings file can ask a monitor to mirror another (ADR 0082), and the model can say who shows whose picture and where a copied picture sits on a screen (ADR 0083). Nothing used either: a monitor with a `mirror` line was an ordinary screen, and Bach said so when it started.

This record makes the real screens do it. The model left three things to `bach-core`:

- which monitors count as "there" when the model is asked;
- what a mirror is on the desktop;
- what Bach draws on a mirror and what it says about it.

While the monitor it copies is away, a mirror is an ordinary screen until that monitor is back, as ADR 0083 says.

## Decision

1. **A monitor can be copied when it has a spot on the desktop.** That is every screen Bach has lit whose place is still open: one that is connected, and one that is held through a short unplugging (ADR 0028). A monitor that is connected and was never lit has no picture to copy.

2. **A monitor can mirror when it is connected and its block asks.** Both lists go to the model (`mirror::shows`), which answers who copies whom (ADR 0083).

3. **A mirror takes no spot on the desktop.** It is not arranged, and it is not part of the set of monitors Bach remembers (ADR 0050). The other screens stand as if it were not there. While it is an ordinary screen it has a spot like any other, and that is another set.

4. **A monitor that is held keeps being copied.** Unplug the laptop's dock for a moment and the projector goes on showing the copy, at the size the copied screen had. When the grace period is over and the place is closed, the projector becomes an ordinary screen and takes a spot. When the monitor comes back, the projector mirrors again and gives its spot up.

5. **Who mirrors is worked out again** after every look at the hardware, after every screen that is lit, and when a place is closed. The last one is new: until now nothing had to change at that moment but the arrangement.

6. **The card knows what a screen copies before it lights it**, so the first picture on a mirror is already the copy. That holds when the monitor to copy is on the desktop by then. If the mirror happens to be lit first, it is an ordinary screen for that moment and leaves the desktop when the other is lit.

7. **What Bach draws on a mirror.** Until applications are drawn, a screen shows the number of its place and a frame counter (ADR 0030). A mirror shows the number of the place it copies, in a picture of the copied screen's size on the desktop, fitted into the mirror (ADR 0083 rule 7). The bars are black. The frame counter in the copy is the mirror's own, because each screen draws at its own pace. A mirror that is turned turns the fitted picture like any other (ADR 0081).

8. **What Bach says.** The line that names a place (ADR 0080 rule 6) reads for a mirror `place 2 is the monitor "EPS-PROJECTOR-0042": mirrors place 1, turned right`. It is printed when a screen starts to mirror, and the ordinary line is printed when it stops. The black box gets a `look` record `place 2 mirrors 1 turn Right`, by place numbers and never by a name (ADR 0058). The last line names the mirrors after the spots: `1 at 0,0 1920x1200, 2 mirrors 1 turned right`. It names a mirror only while the place it copies has a spot.

9. **The line "this Bach does not mirror yet" goes away**, as ADR 0082 rule 10 said it would.

10. **Nothing new is asked of the kernel.** Both screens are lit as before, each with its own best mode (ADR 0050 rule 9); Bach draws the copy itself.

11. **Not in this record:** `bachctl status` does not say who mirrors (it comes with the display commands); applications are told nothing; switching mirroring while Bach runs; a laptop lid.

## Consequences

- `bach-core`: `Wish` carries the name to mirror, and `settings::not_mirrored_yet` is gone. The driver's `shown` gathers what every lit screen is called, puts the screens that do not ask to mirror on the desktop, asks the model (`copies`), takes the mirrors off the desktop, and tells the card with the new call `Display::mirrored` which socket copies which place at which size, only when that changed. `Look` says what a place shows. `counter::within` and `counter::ground` find where the picture goes; `backend::paint` clears to black and draws the picture's ground only when there are bars, so an ordinary screen is drawn exactly as before.
- A screen's size on the desktop is worked out in one place now, and a place that closes makes the driver look at what is shown again (rule 5).
- With rule 6 a mirror that is lit before the monitor it copies sits on the desktop for a moment. Nothing is remembered from that moment: a set is remembered only after it stood still for the grace period (ADR 0051).
- A mirror of a held monitor shows the copy of a screen nobody sees. That is rule 4's price for not rearranging the desktop on every short unplugging.
- Tests in `bach-core`: a mirror takes no spot and the card is told what it copies, before it lights it; the copied size is the size on the desktop; a mirror alone is ordinary until the other comes; it goes on through a hold and is ordinary once the place is closed; a monitor that is back in time is copied as before, with nothing said twice; a mirror that leaves and returns never touches the desktop; a mirror is not remembered with the set; a late name; two monitors with one name; a ring; the black box; the last line; where the picture and its ground go for each turn, and that every piece stays on the ground.
- The VM test gets a sixth run with a settings file: the second screen mirrors the first and is turned right. Bach starts with only the second screen, which must be an ordinary screen; then the first is plugged in. Both must be lit, Bach's last line must be `2 at 0,0 1024x768, 1 mirrors 2 turned right`, Bach must have said both states in order, and the black box must hold both and no name.
- Four planted VM bugs (`vm/planted-bugs.toml`): a mirror keeps its spot; the wish to mirror is lost on the way from the settings; a mirror is said to copy itself; the black box says so. Three older planted bugs point at lines that moved.
- The VM test cannot see a picture. That the copy is fitted and the bars are black rests on the tests of `counter` and of the model.

## In plain words

Mirroring works now.

```kdl
output "EPS-PROJECTOR-0042" {
    mirror "BOE-0A1B"
}
```

- With this block the projector shows what the laptop's screen shows. It is not part of the desktop: the mouse cannot go "onto the projector", and the other screens stand as if it were not there.
- The copy is shown whole, as large as it fits, with black bars where the shapes differ.
- Today a screen only shows its number. So you will see the laptop's number on the projector too.
- When the laptop's screen is not there, the projector is an ordinary screen with its own number. When it comes back, the projector mirrors again.
- When Bach starts and whenever this changes, it prints a line such as `place 2 is the monitor "EPS-PROJECTOR-0042": mirrors place 1, not turned`.
