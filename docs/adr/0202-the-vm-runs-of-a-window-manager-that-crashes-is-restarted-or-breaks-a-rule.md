# 0202: The VM runs of a window manager that crashes, is restarted or breaks a rule

Status: Accepted

## Context

ADR 0201 brought the test window manager and the first VM run with a window manager, T7.01. The roadmap's next runs ask what happens when the window manager goes wrong: T7.02 (it crashes: the apps survive), T7.03 (it is restarted: it is told the whole state again) and T7.04 (it sends a request that breaks a rule: Bach applies nothing of that round, lets it go and gives safe mode the windows). ADR 0201's `--break-after` asked one window for a size of 0 by 0 and left the others with their side-by-side sizes, so a broken round looked the same as the round before it, and a Bach that applied part of it could not be told apart from one that applied nothing.

## Decision

1. **The three runs follow T7.01 in the same Bach of the `--managed` VM**, one after another, so that each starts from the state the one before left: two app windows side by side under a window manager in control.
2. **T7.02, a crash.** The test kills the window manager with `kill -KILL`, using the process number that `bachctl wm` shows. Within 12 seconds `bachctl wm` must show another window manager in control, with another process number, and both apps must stay answered.
3. **T7.03, a restart by hand.** `bachctl wm restart` must answer that the running window manager is ended and a new one started; within 12 seconds another process must be in control, and both apps must stay answered. Each of the three window managers that took control must say, at its first render round, that it was told both windows at the size they drew, 1 by 1, and the one screen. Before, only the first one's report was read. A new flag, `--report FILE`, makes the test window manager also add its report to that file, which the test reads while Bach runs: it waits for each window manager's report before it kills or replaces it, so that a busy VM cannot end one before it said what it was told.
4. **T7.04, a broken rule, until Bach gives up.** The settings file is saved with `--break-after 0`, and once `bachctl wm` shows that flag for the next start, since Bach reads a saved file a moment later, `bachctl wm restart` starts it. From now on, in a manage round after N rounds, `--break-after N` asks every window for the whole first screen and then the first window for 0 by 0, so that a round applied in part would change what the apps are told. Bach must let each such window manager go, start it again after the pauses of ADR 0198, and give up after the fifth; `bachctl wm` must say so within 20 seconds, and not before 7 seconds, the sum of the pauses of 1, 2 and 4 seconds after the second, third and fourth failures (the first is started again at once). After the last restart by hand, the black box must hold exactly five window managers let go for a broken rule and the three pauses in that order. Both apps must stay answered, and the size each was last asked must still be half the screen, from before the broken rounds.
5. **The checks of ADR 0201's review that were left for this step are made here.** `bachctl wm` counts as in control only when it answers within the 12 seconds, and both apps must still be told the whole screen as their room once the window manager is in control, since only their size is its to give.
6. **The black box** must also hold the restart asked with `bachctl wm restart`, a window manager let go for breaking a rule, and the giving up after 5 failures; still never the program's path or `wayland-wm`.
7. **Three planted VM bugs** must each make the run fail: a window manager whose connection closes is taken for one that stopped and is not started again; a window manager started anew is not told the sizes the windows drew; a request for an empty size is ignored, so the window manager is never let go and the rest of its round is applied.

## Consequences

- `xtask/src/guest/managed.rs` holds T7.01 to T7.04 in one Bach of 60 seconds; the `--managed` VM takes about 20 seconds longer.
- `xtask/src/wm.rs`: the broken round asks for the whole screen before the empty size. ADR 0201 stays as accepted; this record replaces its description of `--break-after`.
- The starter checks the signals blocked in its own thread (`/proc/thread-self/status`) and no longer in the process's first thread. They are the same in the starter, which has one thread, but in the tests of `bach-core` the first thread is the test harness's, and it blocks every signal for a moment each time it starts a test's thread, so the check failed now and then.
- The runs of a screen or a window that changes during a round and of a window manager that stops answering (T7.05 to T7.07) come in the next pull request, and T7.08 after it.

## In plain words

The VM test now makes the test window manager go wrong in three ways, one after another, while two app windows stay open. It is killed, and Bach must start a new one. It is restarted by hand, and the new one must be told every window and the screen again. Then it breaks a rule of the protocol in its first round, every time it starts, and Bach must ignore that round, let it go, try again a few times with growing pauses, and then give up and stay in safe mode. The apps must keep working through all of it, and keep the sizes they had.
