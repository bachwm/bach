# 0165: A menu holds the keyboard and the pointer

Status: Accepted; since 0253 a panel can have menus too

## Context

A menu, the list of a drop-down box or a right-click menu, is an xdg-shell popup that asks for a grab (`xdg_popup.grab`): while it is open, it takes the keyboard, so that the arrow keys and Escape reach it, and a click anywhere outside the app closes it. A submenu is a popup with a grab on the menu it opened from, and it takes the keyboard after it. The protocol wants the grab asked for right after a press or a key of the user, before the popup shows, and for a popup on a window or on the topmost popup that holds a grab; Bach may refuse a grab, and the popup is then dismissed at once.

ADR 0125 rule 9 and ADR 0160 rule 11 left this for M6's step 4. Until now `bach-core` dismisses every popup that asks for a grab. This ADR writes the rules into `bach-model`'s `Input`, where the rest of the input rules are, so that they are tested by the thousand; ADR 0166 carries them out in `bach-core`.

## Decision

1. **`Input` holds a chain of menus**, the popups that hold a grab, at most 16, bottom first. A menu is held (`Input::menu`) only when its popup is open, belongs to the window that has the keyboard, and stands on that window while no menu is held or on the last menu held. Any other grab is refused, and the caller dismisses the popup.
2. **The keyboard goes to the last menu held** (`Input::keyed`), and to the window with the keyboard when no menu is held. The window keeps the keyboard in the window rules' sense (ADR 0160 rule 8): the menus are its own.
3. **While menus are held, only their window and its popups hear the pointer**: the topmost of them under the pointer, counted from its corner. Over anything else the pointer is over no part, as over the empty desktop. This also holds while a button is down: a menu that opens on a press, while its button is held, hears the pointer and then the release. The last release of a button that an app heard pressed is always passed on (`Released::buttons`), also when the pointer is then over no part, so that nothing is left holding a button that is up.
4. **A press that lands on no part while menus are held dismisses every menu,** the last first, and is heard by nobody, as any press on no part. The window under the pointer hears the next press.
5. **A menu that closes ends the chain at its place**: the menus above it went with it (ADR 0125 rule 6), and the one below takes the keyboard again. When another window takes the keyboard, because it opened on top or its window went, every menu still held is dismissed, the last first.
6. **The menus to dismiss are kept for the caller** (`Input::dismissed`), which takes them after each call and tells their apps. At most 64 wait; the oldest are dropped beyond that.
7. **`Input::broken` also checks the chain**: each menu is open, belongs to the window with the keyboard, and stands on the one before it, the first on the window.

## Consequences

- `crates/bach-model/src/input.rs` gains `menu`, `menus`, `keyed`, `dismissed` and the fault `Menu`.
- Tests in `crates/bach-model/src/input/tests.rs`: a menu and its submenus taking the keyboard, each grab that is refused, the pointer kept to the menus' window and a click elsewhere dismissing them, a menu opened while its button is down hearing the release, and the release of that button passed on also off the menus' window, a submenu closing and a window on top dismissing the menus, and the bound. The random test also opens popups on popups, closes popups and asks for grabs, and checks the chain, the keyboard and the pointer after every step with a checker of its own. Ten planted bugs, all caught.
- Nothing in `bach-core` changes yet: popups that ask for a grab are still dismissed until ADR 0166.

## In plain words

When you open a menu in an app, the menu now gets your keys, so the arrow keys and Escape work in it, and a click anywhere outside the app closes it, along with every submenu. While a menu is open, other apps do not see the mouse. This PR writes those rules and tests them; the next one makes Bach follow them.
