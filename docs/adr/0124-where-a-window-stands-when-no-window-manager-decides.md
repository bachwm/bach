# 0124: Where a window stands when no window manager decides

Status: Accepted; since 0250 the screen in rules 5 to 9 is the area that bars leave free

## Context

ADR 0014 says that Bach's built-in safe mode places the windows whenever no window manager is in control, and that it is the window policy of M5 and M6. Its rule 5 names what safe mode does: a new window opens centred on a lit screen at the size it asks for, existing windows keep their positions, windows on a screen that is gone move to a lit one, and windows opened with no screen wait and are placed when one lights.

Bach has no windows yet. The next step of M5 lets apps ask for them (xdg-shell). Before that, the rules themselves are written down here and built as pure logic, with no Wayland and no hardware in them, so that they can be tested by the thousand and with bugs planted on purpose (ADR 0017). This is the same split as the output model: `bach-model` decides, `bach-core` carries out.

Two things about how an app's window gets its size shape the rules:

- Bach cannot set a window's size. It can only ask the app for a size, and the app answers with a new picture when it likes, at the size it likes. Until then the window has the size of its last picture.
- An app that is asked for no size picks its own. That is "the size it asks for".

## Decision

1. **The rules live in `crates/bach-model/src/windows.rs`,** as one value, `Windows`. It is told what happens (a window opens, shows a picture of some size, names its smallest and largest size, gets a parent, is raised, closes; the lit screens change) and answers with where every window stands and which apps are to be asked for a size. It holds at most 4,096 windows and 16 screens, and refuses what goes over.
2. **A window is drawn only once it has a picture.** Before that it has no place and is asked for nothing. A window whose picture is taken away starts anew: it loses its place, what it was asked, its parent and the smallest and largest size it named, as the window protocol says.
3. **A new window opens in the middle of a screen, at the size of its first picture.** The screen is the one where the other windows are, and the first lit screen when there are none. The first lit screen is the one with the lowest place number, the number Bach draws on it (ADR 0030).
4. **A window keeps its spot on its screen.** The spot is kept as a distance from the screen's corner, so a window moves with its screen when the screens are arranged anew, and stays when other screens come and go.
5. **No window is left where it cannot be reached.** Looked at across and down by themselves: a window that is wider than its screen stands at the screen's left edge; a window that fits but hangs over an edge, because it grew or its screen shrank, is put in the middle again. A window that lies within its screen is never moved.
6. **A window that is bigger than its screen is asked to fit.** Bach asks the app for the screen's size in the direction that goes over. The app's own smallest size wins over the screen: a window that cannot be that small stays bigger and stands at the corner. An ask never goes over the app's own largest size.
7. **Bach goes on asking what it asked.** Once a window was asked for a size, that stays the size Bach asks, also when the app's picture fits later. Otherwise an app that obeys would be told "any size" again, go back to its big size, and be asked again, with no end. The size asked changes only when it, or the app's picture, goes over the screen, or when the app's own bounds no longer allow it. An app is told only when the size asked changed, so an app that does not obey is asked once and not again.
8. **A window whose screen went moves to a lit screen,** into its middle, and is asked to fit there. The screen is the one where windows still stand, and the first lit screen when there is none.
9. **With no lit screen, windows wait.** They keep their order and the spot they had on their screen. Bach asks them nothing and moves nothing while they wait, whatever their pictures do; a window that changed its size meanwhile is fitted when a screen is there again. When their screen lights again, each window stands where it stood. When another screen lights first, they move to its middle as in rule 8. A window that shows its first picture while no screen is lit has no spot yet: it is asked to fit the screen the windows stood on when the last screen went (the first lit screen then, if there were no windows), or 1,280 by 720 if Bach never had a screen, and when a screen lights it takes the middle of the screen the other windows stand on, or of the first lit screen.
10. **The windows have one order, from the bottom to the top.** A window that shows its first picture goes to the top. A window always stands above its parent (a dialog above the window it belongs to): a window that gets a parent that stands above it is lifted to just above that parent; a window that is raised takes the windows that hang on it along, in their order. A parent that would make a circle is refused, and so is a window named as its own parent. Any other parent that has no picture counts as no parent, as the window protocol says. When a window closes or its picture is taken away, its children get its own parent.
11. **`Windows::broken` tells whether the state keeps these rules,** as the output model's does (ADR 0108).
12. **Left for the next steps:** popups (the next PR), fullscreen and maximized windows (decided with xdg-shell in step 4), which window has the keyboard (M6), and everything a window manager will decide (M7).

## Consequences

- Under these rules all windows stand on one screen. Nothing in M5 moves a window to another screen: no mouse, no keys, no window manager. With two monitors the second stays empty until M6 or M7 bring a way to move a window there. Each window still carries its own screen, because that will not stay so.
- A window on a screen that is unplugged for a moment is not moved, as long as the caller tells these rules about a screen only when its grace period is over (ADR 0011, 0028). Feeding the lit screens in is step 4's and the later hookup's work; under `bach-core --tty` windows count as having no screen until then.
- The cost of each event is a few walks over the windows, at most 4,096; a line of parents is followed in one walk from the top down, because a window always stands above its parent.
- CLAUDE.md is not changed in this PR. Step 3's part of it is added once, with the popups.
- Tests, all in `crates/bach-model/src/windows/tests.rs`:
  - Twenty-four cases, one or more for each rule: the middle of the screen, the corner and the ask for a window that is too big, the same ask never twice, the app's smallest and largest size, a window that grows over the edge, a screen that moves, grows and shrinks, a screen that goes, no screen ever, every screen gone and the windows' own screen or another one back, a window that changes its picture while it waits, a window first shown in the dark when the screen comes back bigger and when the others' screen comes back, a picture taken away, parents and raising, a parent with no picture, a line of 4,096 parents and a circle in it, closing, everything that is refused, the 4,096th window, the largest numbers a size and a position can have, and screens told twice, with no size, or more than 16.
  - A random test: 600 runs of 120 steps of windows opening, showing pictures of sizes around the screens' sizes, changing bounds, getting parents, being raised and closing, while up to three screens come, go, move and change size. After every step every window is checked against the rules as plain sentences, written apart from the code: within its screen or at its corner, no window waiting while a screen is lit, every ask within the screen and the app's bounds, an ask told exactly when it changed, a window that still fits not moved, windows the step did not touch unchanged.
  - 53 bugs planted on purpose are added to `crates/bach-test/planted-bugs.toml`; each fails a test. Two more that I tried changed nothing that can be seen, and the code they pointed at was made simpler.
- Not checked: no app has met these rules; whether real toolkits obey an ask for a smaller size is seen in step 4.

## In plain words

When no window manager runs, Bach itself must decide where windows go. These are its rules, written as pure logic that is tested with no screen and no app.

For example, you start a terminal on a 1920 by 1080 monitor. Its window appears in the middle, at the size the terminal chose. You start a second app: it appears in the middle too, on top. You unplug the monitor: both windows wait, the apps keep running. You plug the monitor in again: both stand where they stood. Had you plugged in a small 1024 by 768 projector instead, both would appear in its middle, and a window that is too big for it would be asked to become smaller and stand at the top left corner until it does.

Bach never puts a window where you could not reach it, and it never moves a window that is fine where it is.

What is missing on purpose: nothing here lets you move a window to a second monitor. That needs the mouse and keys of M6. Popups (menus) come in the next small step.
