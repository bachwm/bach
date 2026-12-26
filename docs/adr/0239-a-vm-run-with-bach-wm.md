# 0239: A VM run with bach-wm under Bach

Status: Accepted

## Context

The W1 plan (Dec 21, 2026) ends with a VM run of the real window manager: bach-wm under Bach's `--tty` on an imaginary screen, checking that killing it leaves every window where it was. Until now only the test window manager (`cargo xtask wayland-wm`, ADR 0201) ran in the VM test; bach-wm was tested against Bach's server inside a test process (ADR 0230), where no starter, no restart and no kill take part.

## Decision

1. `cargo xtask vm-test` builds `bach-wm` beside `bach-core` and `bachctl`.
2. The `--managed` VM, after its two runs with the test window manager, starts Bach once more with two windows of the test app and then saves a settings file whose `window-manager` line names `bach-wm`. Bach must put it in control within 12 seconds, and it must tile the two windows side by side in its default layout, 496 by 744 and 495 by 744 on the 1024 by 768 screen with i3's gaps and border.
3. bach-wm is then killed: Bach must start it again, both apps must stay answered, and a second later each window must have been told its size last and the same bach-wm must still be in control. The same holds after `bachctl wm restart`. The two tiles differ by one unit, so a restarted bach-wm that swapped the windows would be caught.

## Consequences

- The VM test now runs the real window manager under the real starter, restart and note (ADR 0237, 0238) on every PR's VM test.
- The test cannot press keys, so it does not change the layout before a restart; the model's tests and its random test cover that.

## In plain words

The automatic test in the virtual machine now runs bach-wm itself, not only the small test window manager. It opens two windows, lets bach-wm tile them, kills bach-wm, and checks that the windows keep exactly their sizes when Bach brings bach-wm back, and again after a restart by hand.
