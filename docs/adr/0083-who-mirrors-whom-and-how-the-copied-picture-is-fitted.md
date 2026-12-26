# 0083: Who mirrors whom, and how the copied picture is fitted

Status: Accepted

## Context

The settings file can say that a monitor mirrors another (ADR 0082). The file knows names only. Which of the monitors that are connected right now shows whose picture is a question about the monitors, and it has cases the file cannot settle:

- the monitor that is named is not there;
- two connected monitors carry the name (ADR 0059 rule 7);
- a list of wishes that the file would have refused reaches the code anyway, for instance from a later way to ask for mirroring while Bach runs.

How a mirrored picture looks is decided (ADR 0050 rule 9): each screen keeps its own best mode, and the shared picture is scaled to fit, with black bars where the shapes differ. What "to fit" means in whole pixels was open.

While the monitor it copies is away, a mirror could go dark or become an ordinary screen. This record takes the ordinary screen. Going dark would change rule 3 and nothing else.

Both questions are pure: names and place numbers in, an answer out. So they belong to `bach-model`, where every case can be tested without a screen.

## Decision

1. **Who shows what is worked out afresh from who is there** (`mirror::shows`). It takes a list: for each monitor its place (ADR 0028), what it is called (ADR 0059) and the name its block asks it to mirror, if any. It answers for each, in the same order, `Own` (its own picture) or `Copy` with the place whose picture it shows. Nothing is kept between two questions, so the answer cannot go stale.

2. **A monitor mirrors when it asks and the monitor it names is in the list and does not ask itself.** Names are compared byte for byte, as everywhere (ADR 0056 rule 2).

3. **Otherwise it shows its own picture.** A projector that is told to mirror the laptop's screen is an ordinary screen while that screen is not there, and a mirror again from the moment it is back.

4. **Of several monitors with the name, the lowest place is copied.** A place number is what a person sees in the middle of each screen, and it does not change while the monitor stays (ADR 0028). The order of the list plays no part.

5. **A monitor that asks to mirror is never copied**, also while it shows its own picture because the one it names is away. So the picture a mirror shows is always somebody's own, in one step, and there is no ring. The file already refuses to ask for a mirror of a mirror (ADR 0082 rule 8); the model does not rely on that.

6. **Who is in the list is the caller's matter.** `bach-core` decides it in the next PR, with its record: which monitors count as there (one that is held through a short unplugging among them).

7. **The copied picture is shown whole, in its shape, as large as fits, in the middle** (`mirror::fitted`). It takes the size of the picture and the size of the screen and gives the rectangle of the picture on the screen.
   - One side of the picture is as long as the screen's. The other is worked out from the picture's shape and goes to the nearest whole pixel, a half going up, and is never 0.
   - What is left over is split into two bars of the same size. When it is an odd number of pixels, the bar on the right or at the bottom is the one pixel wider.
   - A picture of the screen's shape fills it, whatever the two sizes are.
   - Examples: 1920 by 1200 onto 1920 by 1080 is 1728 by 1080 with a bar of 96 pixels left and right. 1024 by 768 onto a screen on its side, 768 by 1024, is 768 by 576 with a bar of 224 pixels above and below.
   - A picture or a screen with a side of 0 has no answer.

8. **Which sizes go in.** The picture's size is the copied screen's size on the desktop (ADR 0057). The screen's size is the mirror's mode as a person in front sees it: width and height swapped for a monitor on its side. The mirror's own scale plays no part, and the file gives it none (ADR 0082 rule 6).

9. **The output model does not change** (as in ADR 0057 rule 9). Mirroring changes nothing the kernel is asked for: every screen keeps its own mode, and Bach draws the copy itself.

## Consequences

- `bach-model`: the module `mirror` with `Asked`, `Shows`, `shows`, `Fitted` and `fitted`. Nothing uses it yet. The next PR makes `bach-core` ask it, keeps a mirror off the desktop and draws the fitted picture.
- A mirror and the monitor it copies need not have the same shape or size, and the monitor that is copied is never changed for the mirror's sake. A projector with a low resolution shows a small copy of a large desktop; that is the price of rule 7 and of every screen keeping its best mode.
- With rule 5 a wish that names a mirror does nothing: that monitor shows its own picture. A person who wrote such a file was told when it was read.
- `shows` compares every monitor with every other. The list is the connected monitors, a handful.
- Tests in `bach-model`: a mirror and the monitor it copies in either order of the list; several mirrors of one monitor; two monitors with one name that both mirror; the named monitor missing, or there under a name that differs in case or by a space; the lowest place among several, whatever the order; a mirror of a mirror, a ring, a monitor that names itself; every list of three monitors with three names is tried, and in each nobody copies a copy and everyone is answered once. For the fit: the examples above and others; the nearest pixel and the odd bar; the largest sizes a number can hold; sides of 0; and every picture up to 24 by 24 on every screen up to 24 by 24 is inside the screen, touches two opposite edges, sits in the middle, keeps its shape to half a pixel, and is the same for a picture three times as large.
- Eight planted bugs (`crates/bach-test/planted-bugs.toml`): the highest place is copied; a monitor that asks to mirror is copied; the lowest place that shows its own picture is copied whatever it is called; only the lowest place is asked whether it has the name; the picture is stretched over the screen; it is fitted by the wrong side; both bars are on one side; a side is cut down and not rounded. Each is caught.

## In plain words

Bach can now work out two things about mirroring. Nothing on a screen changes yet.

- **Who shows whose picture.** A monitor shows another's picture when its block says so and that other monitor is there. If it is not there, the monitor is an ordinary screen until it comes. If two monitors have the name, the one with the lower number is copied.
- **Where the copy sits on the screen.** The whole picture is shown as large as it fits, in the middle, without stretching it. Say the laptop's picture is 1920 by 1200 and the projector has 1920 by 1080: the copy is 1728 by 1080, with a black bar of 96 pixels on the left and on the right.

The next PR makes the real screens do it.
