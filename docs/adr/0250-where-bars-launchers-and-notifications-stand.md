# 0250: Where bars, launchers and notifications stand

Status: Accepted; since 0610 the main screen takes the place of the first lit one in rule 2; 0254 lets the window manager name the screen of rule 2

## Context

A bar such as waybar, a launcher such as fuzzel, a notification from mako and a wallpaper from swaybg are not windows. They ask for a place at the edge of a screen or in its middle, on a layer under or over the windows, through the protocol `wlr-layer-shell`, which every one of them speaks. Bach does not offer it, so none of them runs. It comes right after the workspaces of W2, ahead of the rest of M8.

It comes in four parts: these rules as pure logic, the protocol in `bach-core`, the menus and tooltips of a bar, and the free area told to the window manager. This is the first. Nothing in Bach opens such a surface yet, so nothing changes for anyone who runs it.

Bach calls all of them panels.

## Decision

1. **The rules live in `crates/bach-model/src/panels.rs`, inside `Windows`,** because a bar changes where windows may stand and a launcher takes their keyboard. A panel says how big it wants to be, which edges it is held by, its distance from them, its layer, the room it takes, and whether it wants to be typed into. There are at most 256.
2. **A panel stands on one screen.** One that names a screen stays with it, and waits undrawn while that screen is not lit. One that names none opens on the screen of the window or panel with the keyboard, else on the pointer's, else on the first lit one, and moves to a lit screen when its own goes.
3. **Where it stands** is worked out as wlroots does, because panels are written against that: held by one edge it stands there, held by both or by none it stands in the middle, and a size of 0 means from edge to edge, less the margins. Panels that take room are placed first, from the overlay layer down, each in what the ones before it left. One in a corner, or held by two edges across from each other, has no edge to take room from, so what it asks for counts as nothing, as the protocol says; the others stand in what is left then, or on the whole screen if they ignore the bars, as a wallpaper does.
4. **A bar takes room only while it is drawn,** its size plus its margin, from the edge it is held by or the one it names. **Bars leave at least half of a screen's width and half of its height:** one that would leave less takes none, and then lies over the windows. So no broken bar leaves the person without room for a window.
5. **The order from the bottom to the top** is: background, bottom, the windows with their popups, top, overlay. A window that covers its whole screen also covers the panels of the top layer there, so a video in fullscreen hides the bar and not a notification in the overlay. What counts is where the window lies, not what it calls itself. The other screens keep their bars.
6. **A launcher that wants the keyboard for itself has it while it is drawn** and some of it is on its screen, when it is in the top or overlay layer; the highest one wins, and in one layer the last that opened. It is then drawn above every window, so that nobody types into something they cannot see. In a layer under the windows such a panel is like one that wants to be clicked.
7. **A panel that wants to be clicked** gets the keyboard by a click, or keeps it when it had it for itself and lets go of that. It loses it to a click anywhere else that can be typed into or on the empty desktop, and to a window that gets the keyboard meanwhile, because it opened, was brought up, was chosen by the window manager or drew its first picture where the window manager had put it. A click on a bar that wants no keys changes nothing.
8. **No window is active while a panel has the keyboard,** and the menus of windows close. The window that gets the keyboard back is remembered as before.
9. **A panel hears the pointer only where it says it listens,** and only on its own screen. Elsewhere the part below hears it. This is how a screen-wide overlay lets clicks through.
10. **Safe mode keeps its windows clear of the bars.** Where ADR 0124 says the screen, it now means the area the bars leave free: a window that a new bar would cover goes to the middle of what is left, and one that no longer fits is asked to be smaller. A menu is kept clear of the bars too, unless its window covers the whole screen. A window that a window manager placed is moved by nobody; what the window manager is told comes with the fourth part.
11. **`Windows::broken` checks the panels too,** by placing them anew and comparing.

This replaces the word screen in ADR 0124 rules 5 to 9 and in ADR 0125 rule 3, and adds to ADR 0160 rules 5 and 8 and to ADR 0195 rule 1.

## Consequences

- `Part` has a third kind, `Panel`, so everything that names parts knows them: `Windows::drawn` puts them in their order, `Input` hands them the pointer and the keyboard. `Windows::active` says which window is active.
- 34 tests with one case or more for each rule, and a random test of 300 runs of 100 steps in which panels, windows, screens, a window manager, the pointer and clicks change in any order; after each step the order, the free area and the keyboard are checked against the rules written out a second time. 31 bugs planted on purpose are added to `crates/bach-test/planted-bugs.toml`, each caught, and 13 of the old ones follow the code they name.
- With no panel, the windows stand, are drawn and hear as before: the tests of ADR 0124, 0125 and 0160 pass unchanged.
- A panel whose app draws another size than it was told stands by its top left corner, as in wlroots.

## In plain words

These are the rules for bars, launchers, notifications and wallpapers, tested without any app yet.

For example, a bar 30 high at the top of a 1000 by 800 screen leaves 1000 by 770 for windows. You open a launcher: it appears in the middle, over your windows, and what you type goes to it. You close it, and the window you were in has the keyboard again. You watch a video in fullscreen: the bar is gone under it, and it is back when you leave fullscreen. A bar that by some mistake asks for the whole screen gets no room at all, so your windows stay usable.
