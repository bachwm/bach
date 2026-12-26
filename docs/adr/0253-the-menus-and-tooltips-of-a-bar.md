# 0253: The menus and tooltips of a bar

Status: Accepted

## Context

Apps can open bars (ADR 0252), but the menus and tooltips of a bar were dismissed at once. A bar makes them in two steps: it makes an xdg-shell popup that stands on nothing, and hands it to its layer surface with `get_popup`. Until now a popup in Bach always belonged to a window (ADR 0125), and a menu that holds the keyboard to the window with the keyboard (ADR 0165). This is the third of the four parts that ADR 0250 names.

## Options considered

- **A bar's menu makes the bar take the keyboard first**, as a click on a panel that wants keys does. Most bars say that they never want the keyboard, and their menus still need the arrow keys and Escape. Rejected.
- **A popup belongs to a window or to a panel, and the menu alone gets the keyboard.** Chosen.

## Decision

1. **A popup belongs to a window or to a panel** (`Owner`). One that stands on another popup belongs to the same one. The rules of ADR 0125 hold for both: it goes when what it belongs to moves or goes.
2. **A popup of a panel is drawn over everything on the screen of the panel, and on no other screen.** A menu that a window hides is of no use, and a bar lies on one screen only. It is told that screen's output while some of it is on it, as ADR 0134 rule 5 says.
3. **It may use the whole screen**, not only what the bars leave free: it hangs from a bar, and may lie over another one.
4. **A popup that is made on nothing waits.** Bach only keeps the newest place its app asked for, with that request's token, until a panel takes it with `get_popup`; the first answer then carries both, as ADR 0127 rule 4 says. That happens once: a popup that Bach has ended, or that lost its picture or its surface, is ended when it is handed over again. If its app commits a popup before a panel took it, the app has broken the protocol and loses its connection. A popup that already stands on something stays where it is when a panel asks for it.
5. **A menu of a panel can hold the keyboard and the pointer** by the rules of ADR 0165 and 0166, so only right after a press that the bar heard. The window that had the keyboard does not have to be the bar's: the menu takes the keys, and they go back when it closes.
6. **While another panel has the keyboard, a panel gets no menu.** The launcher the person types into may open menus of its own.
7. **A panel's menu closes when another window gets the keyboard or another panel takes it**, besides the reasons of ADR 0165: whoever types is elsewhere then. It stays when the last window goes, and when windows come and go behind a launcher that has the keyboard: nobody else has it then.
8. **A click that only closes a menu does nothing else.** A launcher that had the keyboard by a click before its menu opened (ADR 0250 rule 7) has it again, although the click landed beside it. A click in a menu of a panel counts as a click on the panel.
9. **The window with the keyboard stays the active one while a bar's menu is open**, with the focused colour of its border. The menu is short-lived, and a border that changes for each menu would only flicker.
10. **Super+Shift+Q and Super+Shift+Right do nothing while a panel's menu is open**, in safe mode, as while a panel has the keyboard (ADR 0252 rule 10).
11. **A popup of a panel holds the screens on only while some of it is on its own screen** (ADR 0170 rule 1): beside it nothing of it is drawn.
12. **A surface has one window or one popup at a time.** An app that makes a second one on it while the first is there gets the error `already_constructed` and loses its connection, as xdg-shell says. A popup whose surface is gone is ended at once: it could never draw, and would only take clicks. When a window or popup goes and its surface stays, the picture goes too, also one that the graphics card still draws: the next window or popup on that surface shows nothing until it brings its own. Bach checks in the same step whether the app can have the buffer back, and says `release` once no surface shows it and no commit that waits holds it, as ADR 0123 and 0244 say.

Rule 4 replaces what ADR 0127 rule 2 says about a popup with no parent. The rest adds to ADR 0125 rules 1 and 3, to ADR 0165 rules 1, 2, 5 and 7, and to ADR 0250 rule 5.

## Consequences

- `bach-model`: `Popup::owner` replaces `Popup::window`, `Drawn::confined` says that a part is drawn and heard only on its own screen, and `Input::typing` says which window, if any, hears the keys. `bach-core`: `Server::pops_up` opens a popup for a window and for a panel.
- Tests: 10 in `panels/tests.rs` for the rules, whose random test now also opens popups and menus on panels, those in `wayland/popped.rs` with real Wayland messages, 2 in `wayland/dmas.rs` with a picture that the graphics card still draws, and for rule 12 also some in `wayland/toplevels.rs` and `wayland/waiting.rs`. 9 bugs planted on purpose are added to `crates/bach-test/planted-bugs.toml`, and 13 of the old ones follow the code they name; each is caught.
- Tried by hand on Bach's server with a screen at scale 1.5 and `bach-wm`: the tooltip of waybar, and the menu and submenu of a small GTK bar, opened, chosen from and closed with a click elsewhere. That is no test in the repository.
- With a window manager in control the windows still lie under a bar. That is the fourth part.

## In plain words

The menus and tooltips of a bar work.

For example, you point at the memory number in waybar: a small box says how much is used, and you can go on typing in your terminal. You click a menu of the bar: it opens over your windows, the arrow keys and Escape go to it, and a click anywhere else closes it. After that your terminal has the keyboard again, without another click.
