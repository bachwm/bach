# 0336: A window fills the size it was asked, also when its picture comes later

Status: Accepted; 0337 (rule 8) adds what a window is while none of its named part lies on its picture

## Context

This happened in daily use: an app fills a workspace, another window is moved beside it and then moved away again, and the first app stays at half the width with an empty half next to it. Windows also sometimes glided and sometimes jumped.

Both were found with real apps on two imaginary screens. The terminal `foot`, asked to grow from 946 to 1906 units, sometimes answers in two commits. The first takes the size (`ack_configure`) and names the part of its surface that is the window (`set_window_geometry`, 1906 wide), but still shows the old picture, 946 wide. The second brings the new picture. It does this when the keyboard moves to it in the same moment, which is just what happens when the window beside it leaves.

Bach went wrong twice at the first commit:

- ADR 0126 rule 3 cut the named part to the picture once, at that commit, and kept the result whatever followed. So the window was 946 wide for good, though the app drew 1906.
- Bach took the commit as the app's answer. So the round was shown before the app had drawn, and the real picture then counted as a size that the app took by itself, which jumps (ADR 0330 rule 5).

xdg-shell is with the old rule: the part is cut to the surface when it is set, and "will not be recalculated" until the app sets one again. By that text `foot` would have to name its part once more, and it does not. It works elsewhere because others do not follow the text here: wlroots, on which sway is built, keeps the part as the app named it and cuts it to the surface each time the size is asked for.

## Options considered

- **Cut the part once, as xdg-shell and ADR 0126 say.** This is what fails.
- **Cut it at every commit, as wlroots does.** Then a window also changes its size when an app gives a smaller picture, or another scale, and names nothing, which is just what the protocol rules out.
- **Believe the part without cutting it.** Then the window would be 1906 wide while its picture is 946, and Bach would draw a border around nothing.
- **Cut it again only as long as no picture has held it whole.** Chosen. It departs from the text only where the text gives the app a window that it did not ask for.

## Decision

1. **The part an app names is settled once a picture holds it whole.** Until then the window is as much of the part as lies on the picture shown, worked out anew at each commit. From then on it stays, whatever pictures follow, until the app names a part again. What an app names counts with the commit it came with, also when that commit waits behind an older picture, and naming the same part again starts anew. This replaces the end of ADR 0126 rule 3, and `docs/interfaces.md` says where it departs from xdg-shell.
2. **An app has answered a size when it brings a new picture, or when its window has the size it took.** The size it took is the one of the request that it acknowledged, which can be older than the newest one. A commit that only takes a size, while the window still has another one, is no answer yet. The round goes on waiting for it, for at most the 200 milliseconds of ADR 0192 rule 6, and the picture that follows glides as the round says.

## Consequences

- An app that is asked for a size, takes it, and neither draws nor has that size now makes its round wait for the whole 200 milliseconds. Before, that round was shown at once.
- An app that shrinks can name the smaller part of its old picture first. Its window then has the size it took, so that is an answer.
- An app that names a part no picture of its ever holds has a window that follows its pictures.
- Tests: the two commits of `foot` when it grows, shrinks, and gets narrower but higher, with the size of the window at the end, the moment the round may be shown and the frames of the glide; an app that takes an older size than the newest; an app that already has the size it is asked and draws nothing; and a part that no picture holds at first, then one does, and then one does not again; the same part named twice; and a part named while an older picture is still being drawn by the graphics card.

## In plain words

Some apps answer "yes, I will be wider" a moment before they draw themselves wider. Bach measured the window at the "yes", when it was still narrow, and never measured again. That is why your window kept half the screen. Now Bach measures again until the app has drawn itself as wide as it said. It also waits for the drawing, not only for the "yes", so such a window glides to its new size like every other.
