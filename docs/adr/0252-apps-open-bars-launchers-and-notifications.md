# 0252: Apps open bars, launchers and notifications

Status: Accepted

## Context

ADR 0250 has the rules for bars, launchers, notifications and wallpapers, which Bach calls panels, and nothing used them. This is the second of its four parts: apps can now open panels.

They all do it through `wlr-layer-shell`. Smithay has code for it, already part of the Smithay Bach is built with, so there is no new dependency. That code keeps what an app asks for and checks most of what the protocol forbids. It leaves out one check, and it leaves where a panel stands to the compositor.

## Decision

1. **Bach offers `zwlr_layer_shell_v1`, version 5,** in the nested window and on real screens (`wayland/panels.rs`). An app from a sandbox does not see it (ADR 0172), because a panel can lie over everything and take the keyboard.
2. **`bach-model` decides, `bach-core` carries out.** At each commit Bach hands the rules what the app asks for and the size of its picture, and does what they answer: windows get another room, the keyboard moves, menus close. Before the pointer is aimed, it hands them where each shown surface of a panel stands and listens (ADR 0251), so a button on a surface of its own works in an overlay that listens nowhere else, and one that sticks out of its bar works there too.
3. **A panel is told its size after its first commit, and again only when the size changes.** At most 8 of these wait for the app's answer; the newest follows when the app answered one (as for windows, ADR 0126). With no lit screen it is told nothing until one is lit.
4. **A panel is drawn on its own screen and nowhere else,** also when its picture is bigger than the screen. It is told that one output and that screen's scale, the scale already before its first picture.
5. **A panel that named an output is told `closed` when that output goes,** and Bach forgets it at once. One made for an output that is gone hears it right away. That is what apps know from other compositors: a bar closes there and opens anew when the screen is back. The rules hear about the new screens and the panels that went with the old ones in one step (`Windows::screens_without`), so nothing is asked to make room for a bar that is gone, and no panel is told a size of a screen that is gone. Panels that go together, with one output or with their app, leave in one step too. One that named none moves to another screen (ADR 0250 rule 2).
6. **A surface that has a layer surface cannot get a second one, and one that has a picture cannot become a panel,** also when the picture is committed and not finished yet (ADR 0244). Both are errors in the protocol, and Smithay lets both through.
7. **A panel counts with the app's windows and popups,** at most 1,024 together (ADR 0120). When all apps together hold 256 panels, the app that asks for the next is let go and told why.
8. **While the session is locked no panel is drawn or hears anything.** They are back after the unlock.
9. **A panel that holds the screens on does so while it has a picture and its screen is shown,** also under a window that covers it. So the "stay awake" button of a bar works during a video in fullscreen. For a window it holds only while the window is drawn (ADR 0170), as before.
10. **Super+Shift+Q and Super+Shift+Right do nothing while a panel has the keyboard,** in safe mode. Otherwise the person would close a window that they are not typing in.
11. **A window's border shows its focused colour only while the window is active,** so not while a launcher has the keyboard (adds to ADR 0235).
12. **The name an app gives its panel is not kept.** Nothing uses it yet.

## Consequences

- waybar, fuzzel, wofi, mako and swaybg, as Ubuntu 24.04 packages them, were tried on Bach's server with a screen at scale 1.5, with and without `bach-wm`: all of them draw, typing goes to the launcher and returns to the window after it. That was a trial by hand and is no test in the repository.
- The menus and tooltips of a bar do not open yet: Bach dismisses them at once. That is the third part.
- With a window manager in control the windows still lie under a bar: it is not told the free area yet. That is the fourth part. In safe mode the windows keep clear of the bar already.
- Bach's nested window offers no outputs (ADR 0134), so a bar that opens one panel for each output, such as waybar, shows nothing there. Launchers and notifications work.
- 25 tests in `wayland/paneled.rs`, one in `wayland/dmas.rs` and one in `wayland/wm_borders.rs` with real Wayland messages, one or more for each rule. 4 bugs planted on purpose are added to `crates/bach-test/planted-bugs.toml`, each caught.

## In plain words

You can run a bar, a launcher, a notification program and a wallpaper on Bach.

For example, you start fuzzel: it opens in the middle of the screen, you type `foo`, press Enter, and a terminal starts. The window you were in has the keyboard again. You unplug the monitor with the bar: the bar closes, and waybar opens it again when the monitor is back.

Two things are still missing. The small menus and tooltips of a bar do not open, and `bach-wm` still puts its windows under the bar. Both come next.
